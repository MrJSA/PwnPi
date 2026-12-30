use anyhow::{Context, Result};
use pwnpi_core::{generate_readable_secret, WifiMode, WifiSettings};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use tracing::{info, warn};

const COMPROMISED_PSKS: &[&str] = &[
    "mame82-p4wnp1",
    "hackprokp-changeme",
    "p4wnp1",
    "toor",
    "changeme",
    "password",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiStatus {
    pub active_mode: WifiMode,
    pub interface: String,
    pub country: String,
    pub ssid: String,
    pub channel: u8,
    pub hidden: bool,
    pub sta_ssid: String,
    pub hostapd_running: bool,
    pub wpa_running: bool,
}

pub struct WifiManager {
    psk_file: PathBuf,
    settings: WifiSettings,
    hostapd: Option<Child>,
    wpa: Option<Child>,
}

impl WifiManager {
    pub fn new(psk_file: impl AsRef<Path>, settings: WifiSettings) -> Self {
        Self {
            psk_file: psk_file.as_ref().to_path_buf(),
            settings,
            hostapd: None,
            wpa: None,
        }
    }

    pub fn settings(&self) -> &WifiSettings {
        &self.settings
    }

    pub fn status(&mut self) -> WifiStatus {
        let hostapd_running = self
            .hostapd
            .as_mut()
            .map(|c| c.try_wait().ok().flatten().is_none())
            .unwrap_or(false);
        let wpa_running = self
            .wpa
            .as_mut()
            .map(|c| c.try_wait().ok().flatten().is_none())
            .unwrap_or(false);

        WifiStatus {
            active_mode: self.settings.mode,
            interface: self.settings.interface.clone(),
            country: self.settings.country.clone(),
            ssid: self.settings.ssid.clone(),
            channel: self.settings.channel,
            hidden: self.settings.hidden,
            sta_ssid: self.settings.sta_ssid.clone(),
            hostapd_running,
            wpa_running,
        }
    }

    /// Resolve a safe AP PSK: refuses empty/compromised values and persists a
    /// random 20-char per-device key in `/etc/pwnpi/generated-ap.psk`.
    pub fn resolve_ap_psk(&self, requested: &str) -> Result<String> {
        let trimmed = requested.trim();
        let bad = trimmed.len() < 8
            || COMPROMISED_PSKS
                .iter()
                .any(|c| trimmed.eq_ignore_ascii_case(c));
        if !bad {
            return Ok(trimmed.to_string());
        }
        if let Ok(existing) = fs::read_to_string(&self.psk_file) {
            let e = existing.trim();
            if e.len() >= 8 {
                return Ok(e.to_string());
            }
        }
        let generated = generate_readable_secret(20);
        if let Some(parent) = self.psk_file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.psk_file, format!("{generated}\n"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.psk_file, fs::Permissions::from_mode(0o600))?;
        }
        info!("generated per-device WiFi AP PSK at {}", self.psk_file.display());
        Ok(generated)
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.hostapd.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(mut c) = self.wpa.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = Command::new("killall").args(["-q", "hostapd"]).status();
        let _ = Command::new("killall").args(["-q", "wpa_supplicant"]).status();
    }

    pub fn deploy(&mut self, settings: WifiSettings) -> Result<WifiStatus> {
        self.stop();
        self.settings = settings.clone();

        let _ = Command::new("rfkill").args(["unblock", "wifi"]).status();
        if !settings.country.is_empty() {
            let _ = Command::new("iw")
                .args(["reg", "set", &settings.country])
                .status();
        }

        match settings.mode {
            WifiMode::Disabled => {
                info!("WiFi disabled");
            }
            WifiMode::Ap => {
                self.start_ap(&settings)?;
            }
            WifiMode::Sta => {
                self.start_sta(&settings)?;
            }
            WifiMode::StaFailoverAp => {
                if let Err(e) = self.start_sta(&settings) {
                    warn!("STA mode failed ({e}); falling back to AP mode");
                    self.start_ap(&settings)?;
                }
            }
        }

        Ok(self.status())
    }

    fn start_ap(&mut self, s: &WifiSettings) -> Result<()> {
        let psk = self.resolve_ap_psk(&s.psk)?;
        let country = if s.country.len() == 2 {
            s.country.to_uppercase()
        } else {
            "US".into()
        };
        let channel = if (1..=13).contains(&s.channel) {
            s.channel
        } else {
            6
        };
        let conf_path = format!("/tmp/pwnpi_hostapd_{}.conf", s.interface);
        let conf = format!(
            "interface={iface}\n\
             driver=nl80211\n\
             ssid={ssid}\n\
             country_code={cc}\n\
             ieee80211d=1\n\
             hw_mode=g\n\
             channel={ch}\n\
             wmm_enabled=1\n\
             auth_algs=1\n\
             ignore_broadcast_ssid={hidden}\n\
             wpa=2\n\
             wpa_passphrase={psk}\n\
             wpa_key_mgmt=WPA-PSK\n\
             rsn_pairwise=CCMP\n",
            iface = s.interface,
            ssid = s.ssid,
            cc = country,
            ch = channel,
            hidden = if s.hidden { 1 } else { 0 },
            psk = psk,
        );
        fs::write(&conf_path, conf).with_context(|| format!("writing {conf_path}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&conf_path, fs::Permissions::from_mode(0o600));
        }

        let child = Command::new("hostapd")
            .arg(&conf_path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("spawning hostapd")?;
        self.hostapd = Some(child);
        info!("started hostapd AP '{}' on {} (country={})", s.ssid, s.interface, country);
        Ok(())
    }

    fn start_sta(&mut self, s: &WifiSettings) -> Result<()> {
        let conf_path = format!("/tmp/pwnpi_wpa_{}.conf", s.interface);
        let country = if s.country.len() == 2 {
            s.country.to_uppercase()
        } else {
            "US".into()
        };
        let conf = format!(
            "ctrl_interface=/var/run/wpa_supplicant\n\
             country={cc}\n\
             network={{\n\
                 ssid=\"{ssid}\"\n\
                 psk=\"{psk}\"\n\
             }}\n",
            cc = country,
            ssid = s.sta_ssid.replace('"', ""),
            psk = s.sta_psk.replace('"', ""),
        );
        fs::write(&conf_path, conf).with_context(|| format!("writing {conf_path}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&conf_path, fs::Permissions::from_mode(0o600));
        }

        let child = Command::new("wpa_supplicant")
            .args(["-i", &s.interface, "-c", &conf_path])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("spawning wpa_supplicant")?;
        self.wpa = Some(child);
        info!("started wpa_supplicant STA for '{}' on {}", s.sta_ssid, s.interface);
        Ok(())
    }
}

impl Drop for WifiManager {
    fn drop(&mut self) {
        self.stop();
    }
}
