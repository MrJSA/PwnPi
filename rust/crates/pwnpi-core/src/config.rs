use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Standard filesystem paths used by PwnPi on the Raspberry Pi.
#[derive(Debug, Clone)]
pub struct PwnPiPaths {
    pub root: PathBuf,
    pub data_dir: PathBuf,
    pub etc_dir: PathBuf,
    pub db_dir: PathBuf,
    pub scripts_dir: PathBuf,
    pub keymaps_dir: PathBuf,
    pub ums_dir: PathBuf,
    pub www_dir: PathBuf,
    pub auth_file: PathBuf,
    pub psk_file: PathBuf,
}

impl Default for PwnPiPaths {
    fn default() -> Self {
        let root = PathBuf::from(
            std::env::var("PWNPI_ROOT").unwrap_or_else(|_| "/usr/local/pwnpi".into()),
        );
        let data_dir = PathBuf::from(
            std::env::var("PWNPI_DATA").unwrap_or_else(|_| "/data".into()),
        );
        let etc_dir = PathBuf::from(
            std::env::var("PWNPI_ETC").unwrap_or_else(|_| "/etc/pwnpi".into()),
        );
        Self {
            db_dir: data_dir.join("db"),
            scripts_dir: data_dir.join("payloads"),
            keymaps_dir: root.join("keymaps"),
            ums_dir: data_dir.join("ums"),
            www_dir: root.join("www"),
            auth_file: etc_dir.join("auth.json"),
            psk_file: etc_dir.join("generated-ap.psk"),
            root,
            data_dir,
            etc_dir,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UsbGadgetSettings {
    pub enabled: bool,
    pub vid: String,
    pub pid: String,
    pub manufacturer: String,
    pub product: String,
    pub serial: String,
    pub use_rndis: bool,
    pub use_cdc_ecm: bool,
    pub use_hid_keyboard: bool,
    pub use_hid_mouse: bool,
    pub use_serial: bool,
    pub use_ums: bool,
    pub rndis_host_addr: String,
    pub rndis_dev_addr: String,
    pub ecm_host_addr: String,
    pub ecm_dev_addr: String,
    pub ums_file: String,
    pub ums_cdrom: bool,
}

impl Default for UsbGadgetSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            vid: "0x1d6b".into(),
            pid: "0x0104".into(),
            manufacturer: "PwnPi".into(),
            product: "PwnPi Composite Gadget".into(),
            serial: "pwnpi0001".into(),
            use_rndis: true,
            use_cdc_ecm: true,
            use_hid_keyboard: true,
            use_hid_mouse: true,
            use_serial: false,
            use_ums: false,
            rndis_host_addr: "42:63:65:12:34:56".into(),
            rndis_dev_addr: "42:63:65:56:34:12".into(),
            ecm_host_addr: "42:63:66:12:34:56".into(),
            ecm_dev_addr: "42:63:66:56:34:12".into(),
            ums_file: String::new(),
            ums_cdrom: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WifiMode {
    Disabled,
    Ap,
    Sta,
    StaFailoverAp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WifiSettings {
    pub mode: WifiMode,
    pub interface: String,
    pub country: String,
    pub ssid: String,
    pub psk: String,
    pub channel: u8,
    pub hidden: bool,
    pub sta_ssid: String,
    pub sta_psk: String,
}

impl Default for WifiSettings {
    fn default() -> Self {
        let country = std::env::var("WIFI_COUNTRY").unwrap_or_else(|_| "DE".into());
        let ssid = std::env::var("SSID").unwrap_or_else(|_| "PwnPi".into());
        Self {
            mode: WifiMode::Ap,
            interface: "wlan0".into(),
            country,
            ssid,
            psk: String::new(),
            channel: 6,
            hidden: false,
            sta_ssid: String::new(),
            sta_psk: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BluetoothSettings {
    pub enabled: bool,
    pub name: String,
    pub pin: String,
    pub discoverable: bool,
    pub pairable: bool,
    pub nap_enabled: bool,
    pub nap_bridge: String,
}

impl Default for BluetoothSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            name: "PwnPi".into(),
            pin: String::new(),
            discoverable: false,
            pairable: false,
            nap_enabled: false,
            nap_bridge: "bteth".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterfaceMode {
    Disabled,
    Manual,
    DhcpClient,
    DhcpServer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DhcpServerSettings {
    pub range_start: String,
    pub range_end: String,
    pub lease_time: String,
    pub gateway: Option<String>,
    pub dns: Option<String>,
}

impl Default for DhcpServerSettings {
    fn default() -> Self {
        Self {
            range_start: "172.16.0.2".into(),
            range_end: "172.16.0.6".into(),
            lease_time: "5m".into(),
            gateway: None,
            dns: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkInterfaceSettings {
    pub name: String,
    pub mode: InterfaceMode,
    pub ip_cidr: String,
    pub dhcp: DhcpServerSettings,
}

impl Default for NetworkInterfaceSettings {
    fn default() -> Self {
        Self {
            name: "usbeth".into(),
            mode: InterfaceMode::DhcpServer,
            ip_cidr: "172.16.0.1/29".into(),
            dhcp: DhcpServerSettings::default(),
        }
    }
}

impl NetworkInterfaceSettings {
    pub fn default_usb() -> Self {
        Self::default()
    }

    pub fn default_wifi() -> Self {
        Self {
            name: "wlan0".into(),
            mode: InterfaceMode::DhcpServer,
            ip_cidr: "172.24.0.1/24".into(),
            dhcp: DhcpServerSettings {
                range_start: "172.24.0.10".into(),
                range_end: "172.24.0.50".into(),
                lease_time: "15m".into(),
                gateway: None,
                dns: None,
            },
        }
    }

    pub fn default_bt() -> Self {
        Self {
            name: "bteth".into(),
            mode: InterfaceMode::DhcpServer,
            ip_cidr: "172.26.0.1/24".into(),
            dhcp: DhcpServerSettings {
                range_start: "172.26.0.2".into(),
                range_end: "172.26.0.20".into(),
                lease_time: "15m".into(),
                gateway: Some("172.26.0.1".into()),
                dns: Some("172.26.0.1".into()),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TriggerEvent {
    ServiceStarted,
    UsbConnected,
    UsbDisconnected,
    DhcpLeaseGranted { interface: String },
    WifiApStarted,
    WifiStaConnected,
    GpioTriggered { pin: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionKind {
    RunDuckyScript { script: String, layout: String },
    RunShellScript { command: String },
    DeployTemplate { name: String },
    RunSequence { id: String },
    LedBlink { count: u32 },
    LogMessage { message: String },
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceStep {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub delay_before_ms: u64,
    pub action: ActionKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionSequence {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub steps: Vec<SequenceStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerAction {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub one_shot: bool,
    pub trigger: TriggerEvent,
    pub action: ActionKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MasterTemplate {
    pub name: String,
    pub usb: UsbGadgetSettings,
    pub wifi: WifiSettings,
    pub bluetooth: BluetoothSettings,
    pub networks: Vec<NetworkInterfaceSettings>,
    pub triggers: Vec<TriggerAction>,
    pub sequences: Vec<ActionSequence>,
}

impl Default for MasterTemplate {
    fn default() -> Self {
        Self {
            name: "startup".into(),
            usb: UsbGadgetSettings::default(),
            wifi: WifiSettings::default(),
            bluetooth: BluetoothSettings::default(),
            networks: vec![
                NetworkInterfaceSettings::default_usb(),
                NetworkInterfaceSettings::default_wifi(),
                NetworkInterfaceSettings::default_bt(),
            ],
            triggers: Vec::new(),
            sequences: Vec::new(),
        }
    }
}
