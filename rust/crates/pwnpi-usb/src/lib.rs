use anyhow::{bail, Context, Result};
use pwnpi_core::UsbGadgetSettings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tracing::{info, warn};

const CONFIGFS_ROOT: &str = "/sys/kernel/config/usb_gadget";
const GADGET_NAME: &str = "pwnpi";
const UDC_CLASS_DIR: &str = "/sys/class/udc";

/// Standard USB HID boot-protocol keyboard report descriptor (8-byte IN, 1-byte LED OUT).
const KEYBOARD_REPORT_DESC: &[u8] = &[
    0x05, 0x01, // Usage Page (Generic Desktop)
    0x09, 0x06, // Usage (Keyboard)
    0xa1, 0x01, // Collection (Application)
    0x05, 0x07, //   Usage Page (Key Codes)
    0x19, 0xe0, //   Usage Minimum (224)
    0x29, 0xe7, //   Usage Maximum (231)
    0x15, 0x00, //   Logical Minimum (0)
    0x25, 0x01, //   Logical Maximum (1)
    0x75, 0x01, //   Report Size (1)
    0x95, 0x08, //   Report Count (8)
    0x81, 0x02, //   Input (Data, Variable, Absolute)
    0x95, 0x01, //   Report Count (1)
    0x75, 0x08, //   Report Size (8)
    0x81, 0x03, //   Input (Constant)
    0x95, 0x05, //   Report Count (5)
    0x75, 0x01, //   Report Size (1)
    0x05, 0x08, //   Usage Page (LEDs)
    0x19, 0x01, //   Usage Minimum (1)
    0x29, 0x05, //   Usage Maximum (5)
    0x91, 0x02, //   Output (Data, Variable, Absolute)
    0x95, 0x01, //   Report Count (1)
    0x75, 0x03, //   Report Size (3)
    0x91, 0x03, //   Output (Constant)
    0x95, 0x06, //   Report Count (6)
    0x75, 0x08, //   Report Size (8)
    0x15, 0x00, //   Logical Minimum (0)
    0x25, 0x65, //   Logical Maximum (101)
    0x05, 0x07, //   Usage Page (Key Codes)
    0x19, 0x00, //   Usage Minimum (0)
    0x29, 0x65, //   Usage Maximum (101)
    0x81, 0x00, //   Input (Data, Array)
    0xc0,       // End Collection
];

/// Standard 3-button relative USB HID mouse report descriptor (4 bytes: buttons, dx, dy, wheel).
const MOUSE_REPORT_DESC: &[u8] = &[
    0x05, 0x01, // Usage Page (Generic Desktop)
    0x09, 0x02, // Usage (Mouse)
    0xa1, 0x01, // Collection (Application)
    0x09, 0x01, //   Usage (Pointer)
    0xa1, 0x00, //   Collection (Physical)
    0x05, 0x09, //     Usage Page (Buttons)
    0x19, 0x01, //     Usage Minimum (1)
    0x29, 0x03, //     Usage Maximum (3)
    0x15, 0x00, //     Logical Minimum (0)
    0x25, 0x01, //     Logical Maximum (1)
    0x95, 0x03, //     Report Count (3)
    0x75, 0x01, //     Report Size (1)
    0x81, 0x02, //     Input (Data, Variable, Absolute)
    0x95, 0x01, //     Report Count (1)
    0x75, 0x05, //     Report Size (5)
    0x81, 0x03, //     Input (Constant)
    0x05, 0x01, //     Usage Page (Generic Desktop)
    0x09, 0x30, //     Usage (X)
    0x09, 0x31, //     Usage (Y)
    0x09, 0x38, //     Usage (Wheel)
    0x15, 0x81, //     Logical Minimum (-127)
    0x25, 0x7f, //     Logical Maximum (127)
    0x75, 0x08, //     Report Size (8)
    0x95, 0x03, //     Report Count (3)
    0x81, 0x06, //     Input (Data, Variable, Relative)
    0xc0,       //   End Collection
    0xc0,       // End Collection
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbStatus {
    pub udc: Option<String>,
    pub state: String,
    pub keyboard_dev: Option<String>,
    pub mouse_dev: Option<String>,
    pub serial_dev: Option<String>,
    pub net_interfaces: Vec<String>,
    pub settings: UsbGadgetSettings,
}

pub struct UsbManager {
    settings: UsbGadgetSettings,
}

impl UsbManager {
    pub fn new(settings: UsbGadgetSettings) -> Self {
        Self { settings }
    }

    pub fn settings(&self) -> &UsbGadgetSettings {
        &self.settings
    }

    /// Detect the first available UDC controller (e.g. `20980000.usb` on Pi Zero W).
    pub fn detect_udc() -> Option<String> {
        let entries = fs::read_dir(UDC_CLASS_DIR).ok()?;
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
        }
        None
    }

    /// Read current UDC connection state (`configured`, `not attached`, `suspended`, ...).
    pub fn udc_state() -> String {
        let Some(udc) = Self::detect_udc() else {
            return "no_udc".into();
        };
        let state_path = Path::new(UDC_CLASS_DIR).join(&udc).join("state");
        fs::read_to_string(state_path)
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "unknown".into())
    }

    pub fn status(&self) -> UsbStatus {
        let mut net_ifaces = Vec::new();
        for name in ["usb0", "usb1", "usbeth"] {
            if Path::new("/sys/class/net").join(name).exists() {
                net_ifaces.push(name.to_string());
            }
        }
        UsbStatus {
            udc: Self::detect_udc(),
            state: Self::udc_state(),
            keyboard_dev: if self.settings.use_hid_keyboard && Path::new("/dev/hidg0").exists() {
                Some("/dev/hidg0".into())
            } else {
                None
            },
            mouse_dev: if self.settings.use_hid_mouse {
                let p = if self.settings.use_hid_keyboard {
                    "/dev/hidg1"
                } else {
                    "/dev/hidg0"
                };
                Path::new(p).exists().then(|| p.to_string())
            } else {
                None
            },
            serial_dev: if self.settings.use_serial && Path::new("/dev/ttyGS0").exists() {
                Some("/dev/ttyGS0".into())
            } else {
                None
            },
            net_interfaces: net_ifaces,
            settings: self.settings.clone(),
        }
    }

    /// Tear down any existing PwnPi ConfigFS gadget cleanly.
    pub fn teardown(&self) -> Result<()> {
        let g = PathBuf::from(CONFIGFS_ROOT).join(GADGET_NAME);
        if !g.exists() {
            return Ok(());
        }
        info!("tearing down existing USB gadget at {}", g.display());
        let _ = fs::write(g.join("UDC"), "\n");
        let _ = fs::remove_file(g.join("os_desc/c.1"));

        let cfg = g.join("configs/c.1");
        if cfg.exists() {
            if let Ok(entries) = fs::read_dir(&cfg) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_symlink() {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
            let _ = fs::remove_dir(cfg.join("strings/0x409"));
            let _ = fs::remove_dir(&cfg);
        }

        let funcs = g.join("functions");
        if funcs.exists() {
            if let Ok(entries) = fs::read_dir(&funcs) {
                for e in entries.flatten() {
                    let _ = fs::remove_dir(e.path());
                }
            }
        }
        let _ = fs::remove_dir(g.join("strings/0x409"));
        let _ = fs::remove_dir(&g);
        Ok(())
    }

    /// Compose and bind the composite USB OTG gadget to the Pi's UDC.
    pub fn deploy(&mut self, settings: UsbGadgetSettings) -> Result<UsbStatus> {
        // Prepare UMS backing image BEFORE tearing down the existing USB gadget
        // so any disk/format error never leaves the Pi disconnected.
        let mut resolved_ums = settings.ums_file.trim().to_string();
        if settings.enabled && settings.use_ums {
            if resolved_ums.is_empty() {
                resolved_ums = "/data/ums/flashdrive.img".to_string();
            }
            if !Path::new(&resolved_ums).exists() && !settings.ums_cdrom {
                ensure_fat_image(&resolved_ums, 2048, "PWNPI")?;
            }
        }

        let mut settings = settings;
        settings.ums_file = resolved_ums.clone();
        self.settings = settings.clone();
        self.teardown()?;

        if !settings.enabled {
            info!("USB gadget disabled in settings");
            return Ok(self.status());
        }

        let udc = Self::detect_udc().context(
            "no USB Device Controller found under /sys/class/udc (check dtoverlay=dwc2,dr_mode=peripheral)",
        )?;

        let g = PathBuf::from(CONFIGFS_ROOT).join(GADGET_NAME);
        fs::create_dir_all(&g).with_context(|| format!("creating {}", g.display()))?;

        // Device descriptors
        write_attr(&g, "idVendor", &settings.vid)?;
        write_attr(&g, "idProduct", &settings.pid)?;
        write_attr(&g, "bcdDevice", "0x0100")?;
        write_attr(&g, "bcdUSB", "0x0200")?;
        write_attr(&g, "bDeviceClass", "0xef")?;
        write_attr(&g, "bDeviceSubClass", "0x02")?;
        write_attr(&g, "bDeviceProtocol", "0x01")?;

        let strings = g.join("strings/0x409");
        fs::create_dir_all(&strings)?;
        write_attr(&strings, "manufacturer", &settings.manufacturer)?;
        write_attr(&strings, "product", &settings.product)?;
        write_attr(&strings, "serialnumber", &settings.serial)?;

        // Windows OS Descriptors for RNDIS automatic driver binding
        if settings.use_rndis {
            let os_desc = g.join("os_desc");
            let _ = write_attr(&os_desc, "use", "1");
            let _ = write_attr(&os_desc, "b_vendor_code", "0xcd");
            let _ = write_attr(&os_desc, "qw_sign", "MSFT100");
        }

        let cfg = g.join("configs/c.1");
        fs::create_dir_all(cfg.join("strings/0x409"))?;
        write_attr(&cfg.join("strings/0x409"), "configuration", "PwnPi Composite")?;
        write_attr(&cfg, "MaxPower", "250")?;

        let mut linked_funcs: Vec<String> = Vec::new();
        let mut net_func_dirs: Vec<PathBuf> = Vec::new();

        // 1. RNDIS (Windows USB Ethernet) -- must be first function for Windows OS descriptors
        if settings.use_rndis {
            let fname = "rndis.usb0";
            let fdir = g.join("functions").join(fname);
            fs::create_dir_all(&fdir)?;
            let _ = write_attr(&fdir, "host_addr", &settings.rndis_host_addr);
            let _ = write_attr(&fdir, "dev_addr", &settings.rndis_dev_addr);
            let _ = write_attr(&fdir.join("os_desc/interface.rndis"), "compatible_id", "RNDIS");
            let _ = write_attr(&fdir.join("os_desc/interface.rndis"), "sub_compatible_id", "5162001");
            symlink_func(&fdir, &cfg.join(fname))?;
            let _ = symlink_func(&cfg, &g.join("os_desc/c.1"));
            net_func_dirs.push(fdir);
            linked_funcs.push(fname.into());
        }

        // 2. CDC ECM (Linux / macOS USB Ethernet)
        if settings.use_cdc_ecm {
            let fname = "ecm.usb1";
            let fdir = g.join("functions").join(fname);
            fs::create_dir_all(&fdir)?;
            let _ = write_attr(&fdir, "host_addr", &settings.ecm_host_addr);
            let _ = write_attr(&fdir, "dev_addr", &settings.ecm_dev_addr);
            symlink_func(&fdir, &cfg.join(fname))?;
            net_func_dirs.push(fdir);
            linked_funcs.push(fname.into());
        }

        // 3. HID Keyboard
        if settings.use_hid_keyboard {
            let fname = "hid.usb0";
            let fdir = g.join("functions").join(fname);
            fs::create_dir_all(&fdir)?;
            write_attr(&fdir, "protocol", "1")?;
            write_attr(&fdir, "subclass", "1")?;
            write_attr(&fdir, "report_length", "8")?;
            fs::write(fdir.join("report_desc"), KEYBOARD_REPORT_DESC)?;
            symlink_func(&fdir, &cfg.join(fname))?;
            linked_funcs.push(fname.into());
        }

        // 4. HID Mouse
        if settings.use_hid_mouse {
            let fname = "hid.usb1";
            let fdir = g.join("functions").join(fname);
            fs::create_dir_all(&fdir)?;
            write_attr(&fdir, "protocol", "2")?;
            write_attr(&fdir, "subclass", "1")?;
            write_attr(&fdir, "report_length", "4")?;
            fs::write(fdir.join("report_desc"), MOUSE_REPORT_DESC)?;
            symlink_func(&fdir, &cfg.join(fname))?;
            linked_funcs.push(fname.into());
        }

        // 5. USB Serial (ACM)
        if settings.use_serial {
            let fname = "acm.usb0";
            let fdir = g.join("functions").join(fname);
            fs::create_dir_all(&fdir)?;
            symlink_func(&fdir, &cfg.join(fname))?;
            linked_funcs.push(fname.into());
        }

        // 6. USB Mass Storage (Flashdrive / CD-ROM)
        if settings.use_ums && !resolved_ums.is_empty() {
            let fname = "mass_storage.usb0";
            let fdir = g.join("functions").join(fname);
            fs::create_dir_all(&fdir)?;
            let lun = fdir.join("lun.0");
            write_attr(&lun, "removable", "1")?;
            write_attr(&lun, "cdrom", if settings.ums_cdrom { "1" } else { "0" })?;
            write_attr(&lun, "ro", if settings.ums_cdrom { "1" } else { "0" })?;
            write_attr(&lun, "file", &resolved_ums)?;
            symlink_func(&fdir, &cfg.join(fname))?;
            linked_funcs.push(fname.into());
        }

        if linked_funcs.is_empty() {
            bail!("USB gadget enabled but no USB functions selected");
        }

        // Bind to UDC!
        write_attr(&g, "UDC", &udc)?;
        info!("bound USB gadget ({:?}) to UDC {}", linked_funcs, udc);

        // Read assigned network interface names AFTER UDC bind (before bind, kernel
        // reports "(unnamed net_device)"), then bridge RNDIS + ECM onto `usbeth`.
        let mut net_ifaces: Vec<String> = Vec::new();
        for fdir in &net_func_dirs {
            if let Ok(ifname) = fs::read_to_string(fdir.join("ifname")) {
                let name = ifname.trim();
                if !name.is_empty() && !name.contains(' ') {
                    net_ifaces.push(name.to_string());
                }
            }
        }
        if !net_ifaces.is_empty() {
            info!("bridging USB ethernet interfaces {:?} -> usbeth", net_ifaces);
            setup_usb_bridge(&net_ifaces);
        }

        Ok(self.status())
    }
}

fn write_attr(dir: &Path, name: &str, value: &str) -> Result<()> {
    let p = dir.join(name);
    fs::write(&p, value).with_context(|| format!("writing {} = {:?}", p.display(), value))
}

#[cfg(unix)]
fn symlink_func(src: &Path, dst: &Path) -> Result<()> {
    if dst.exists() || dst.is_symlink() {
        let _ = fs::remove_file(dst);
    }
    std::os::unix::fs::symlink(src, dst)
        .with_context(|| format!("symlinking {} -> {}", src.display(), dst.display()))
}

#[cfg(not(unix))]
fn symlink_func(_src: &Path, _dst: &Path) -> Result<()> {
    bail!("USB ConfigFS gadgets are only supported on Linux")
}

fn setup_usb_bridge(ifaces: &[String]) {
    let _ = Command::new("ip")
        .args(["link", "add", "name", "usbeth", "type", "bridge"])
        .status();
    for iface in ifaces {
        if iface.is_empty() {
            continue;
        }
        let _ = Command::new("ip")
            .args(["link", "set", iface, "master", "usbeth"])
            .status();
        let _ = Command::new("ip")
            .args(["link", "set", iface, "up"])
            .status();
    }
    let st = Command::new("ip").args(["link", "set", "usbeth", "up"]).status();
    if let Err(e) = st {
        warn!("failed bringing up usbeth bridge: {e}");
    }
}

/// Create and FAT-format a USB Mass Storage backing image file.
pub fn ensure_fat_image(path: &str, size_mb: u32, label: &str) -> Result<()> {
    let p = Path::new(path);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let clean_label: String = label
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(11)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let vol_label = if clean_label.is_empty() {
        "PWNPI".to_string()
    } else {
        clean_label
    };
    info!("creating {}MB FAT UMS image '{}' at {}", size_mb, vol_label, path);
    let f = fs::File::create(p).with_context(|| format!("creating UMS image {path}"))?;
    f.set_len(u64::from(size_mb) * 1024 * 1024)?;
    f.sync_all()?;
    drop(f);

    // Try standard FAT formatters in order: dosfstools (mkfs.vfat / mkfs.fat)
    // and BusyBox (mkdosfs). Omit `-F 32` so smaller images (<=32 MB) work too.
    let mut formatted = false;
    let mut last_err = String::new();
    for bin in ["mkfs.vfat", "mkfs.fat", "mkdosfs", "/sbin/mkdosfs", "/sbin/mkfs.vfat", "/usr/sbin/mkfs.fat"] {
        match Command::new(bin).args(["-n", &vol_label, path]).status() {
            Ok(st) if st.success() => {
                formatted = true;
                break;
            }
            Ok(st) => {
                last_err = format!("{bin} exited with {st}");
            }
            Err(e) => {
                last_err = format!("{bin}: {e}");
            }
        }
    }
    if !formatted {
        let _ = fs::remove_file(p);
        bail!("failed formatting FAT image {path} ({last_err})");
    }
    Ok(())
}
