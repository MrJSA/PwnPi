use anyhow::{Context, Result};
use pwnpi_core::{InterfaceMode, NetworkInterfaceSettings};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::process::{Child, Command, Stdio};
use tracing::info;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DhcpLease {
    pub expires: String,
    pub mac: String,
    pub ip: String,
    pub hostname: String,
    pub interface: String,
}

pub struct NetworkManager {
    configs: HashMap<String, NetworkInterfaceSettings>,
    dnsmasq: HashMap<String, Child>,
}

impl Default for NetworkManager {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkManager {
    pub fn new() -> Self {
        Self {
            configs: HashMap::new(),
            dnsmasq: HashMap::new(),
        }
    }

    pub fn list(&self) -> Vec<NetworkInterfaceSettings> {
        let mut v: Vec<_> = self.configs.values().cloned().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    pub fn stop_dnsmasq(&mut self, iface: &str) {
        if let Some(mut c) = self.dnsmasq.remove(iface) {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn deploy(&mut self, cfg: NetworkInterfaceSettings) -> Result<()> {
        let iface = cfg.name.clone();
        self.stop_dnsmasq(&iface);
        self.configs.insert(iface.clone(), cfg.clone());

        if cfg.mode == InterfaceMode::Disabled {
            let _ = Command::new("ip").args(["link", "set", &iface, "down"]).status();
            return Ok(());
        }

        // Flush previous IPv4 addresses and bring interface up
        let _ = Command::new("ip")
            .args(["addr", "flush", "dev", &iface])
            .status();
        let _ = Command::new("ip")
            .args(["link", "set", &iface, "up"])
            .status();

        match cfg.mode {
            InterfaceMode::Manual | InterfaceMode::DhcpServer => {
                if !cfg.ip_cidr.is_empty() {
                    let _ = Command::new("ip")
                        .args(["addr", "add", &cfg.ip_cidr, "dev", &iface])
                        .status();
                }
                if cfg.mode == InterfaceMode::DhcpServer {
                    self.start_dnsmasq(&cfg)?;
                }
            }
            InterfaceMode::DhcpClient => {
                let _ = Command::new("dhcpcd")
                    .args(["-b", &iface])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            InterfaceMode::Disabled => {}
        }

        info!("deployed network interface {} ({:?} {})", iface, cfg.mode, cfg.ip_cidr);
        Ok(())
    }

    fn start_dnsmasq(&mut self, cfg: &NetworkInterfaceSettings) -> Result<()> {
        let iface = &cfg.name;
        let conf_path = format!("/tmp/pwnpi_dnsmasq_{iface}.conf");
        let lease_path = format!("/tmp/pwnpi_dnsmasq_{iface}.leases");
        let pid_path = format!("/var/run/pwnpi_dnsmasq_{iface}.pid");

        let mut conf = format!(
            "interface={iface}\n\
             bind-interfaces\n\
             dhcp-authoritative\n\
             port=0\n\
             dhcp-range={start},{end},{lease}\n\
             dhcp-leasefile={lease_file}\n",
            iface = iface,
            start = cfg.dhcp.range_start,
            end = cfg.dhcp.range_end,
            lease = cfg.dhcp.lease_time,
            lease_file = lease_path,
        );
        match &cfg.dhcp.gateway {
            Some(gw) if !gw.is_empty() => conf.push_str(&format!("dhcp-option=3,{gw}\n")),
            _ => conf.push_str("dhcp-option=3\n"),
        }
        match &cfg.dhcp.dns {
            Some(dns) if !dns.is_empty() => conf.push_str(&format!("dhcp-option=6,{dns}\n")),
            _ => conf.push_str("dhcp-option=6\n"),
        }

        fs::write(&conf_path, conf).with_context(|| format!("writing {conf_path}"))?;
        let child = Command::new("dnsmasq")
            .args(["-k", "-x", &pid_path, "-C", &conf_path])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("spawning dnsmasq for {iface}"))?;
        self.dnsmasq.insert(iface.clone(), child);
        Ok(())
    }

    pub fn leases(&self) -> Vec<DhcpLease> {
        let mut out = Vec::new();
        for iface in self.configs.keys() {
            let lease_path = format!("/tmp/pwnpi_dnsmasq_{iface}.leases");
            if let Ok(raw) = fs::read_to_string(&lease_path) {
                for line in raw.lines() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 4 {
                        out.push(DhcpLease {
                            expires: parts[0].into(),
                            mac: parts[1].into(),
                            ip: parts[2].into(),
                            hostname: parts[3].into(),
                            interface: iface.clone(),
                        });
                    }
                }
            }
        }
        out
    }
}

impl Drop for NetworkManager {
    fn drop(&mut self) {
        let keys: Vec<String> = self.dnsmasq.keys().cloned().collect();
        for k in keys {
            self.stop_dnsmasq(&k);
        }
    }
}
