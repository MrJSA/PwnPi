use anyhow::Result;
use pwnpi_core::BluetoothSettings;
use serde::{Deserialize, Serialize};
use std::process::Command;
use tracing::info;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothStatus {
    pub enabled: bool,
    pub name: String,
    pub discoverable: bool,
    pub pairable: bool,
    pub nap_enabled: bool,
    pub nap_bridge: String,
}

pub struct BluetoothManager {
    settings: BluetoothSettings,
}

impl BluetoothManager {
    pub fn new(settings: BluetoothSettings) -> Self {
        Self { settings }
    }

    pub fn settings(&self) -> &BluetoothSettings {
        &self.settings
    }

    pub fn status(&self) -> BluetoothStatus {
        BluetoothStatus {
            enabled: self.settings.enabled,
            name: self.settings.name.clone(),
            discoverable: self.settings.discoverable,
            pairable: self.settings.pairable,
            nap_enabled: self.settings.nap_enabled,
            nap_bridge: self.settings.nap_bridge.clone(),
        }
    }

    pub fn deploy(&mut self, settings: BluetoothSettings) -> Result<BluetoothStatus> {
        self.settings = settings.clone();
        let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).status();

        if !settings.enabled {
            let _ = Command::new("bluetoothctl").args(["power", "off"]).status();
            info!("Bluetooth powered off");
            return Ok(self.status());
        }

        let _ = Command::new("bluetoothctl").args(["power", "on"]).status();
        let _ = Command::new("bluetoothctl")
            .args(["system-alias", &settings.name])
            .status();
        let _ = Command::new("bluetoothctl")
            .args(["discoverable", if settings.discoverable { "on" } else { "off" }])
            .status();
        let _ = Command::new("bluetoothctl")
            .args(["pairable", if settings.pairable { "on" } else { "off" }])
            .status();

        if settings.nap_enabled {
            let _ = Command::new("ip")
                .args(["link", "add", "name", &settings.nap_bridge, "type", "bridge"])
                .status();
            let _ = Command::new("ip")
                .args(["link", "set", &settings.nap_bridge, "up"])
                .status();
        }

        info!("deployed Bluetooth settings (name='{}', nap={})", settings.name, settings.nap_enabled);
        Ok(self.status())
    }
}
