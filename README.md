# PwnPi — Pure-Rust + Svelte 5 Buildroot Firmware for Raspberry Pi Zero W & Zero 2 W

[![Latest Release](https://img.shields.io/github/v/release/MrJSA/PwnPi?label=Latest%20Release&color=22c55e)](https://github.com/MrJSA/PwnPi/releases/latest)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

> **Download pre-built images (Pi Zero W & Pi Zero 2 W):** **[Go to Latest Release →](https://github.com/MrJSA/PwnPi/releases/latest)**

## About

**PwnPi** is inspired by the original **P4wnP1 A.L.O.A.** concept and feature set, rebuilt from scratch in **Rust**, **Svelte 5**, and **Buildroot 2026.02.3** for **Raspberry Pi Zero / Zero W** and **Raspberry Pi Zero 2 W**.

The original P4wnP1 A.L.O.A. became quite fragile over time — Kali Linux no longer supports it or offers the pre-built image on their website, and most remaining forks and repositories have gone vacant and unmaintained. Rather than patching an aging Go/Raspbian stack, I built my own clean-room version in **Rust** and **Svelte** so it is **fast, secure, refined, and works reliably out of the box**:

- **100% Rust backend** (`rust/crates/`): Fast boot, low RAM usage, atomic `fsync` persistence, native DuckyScript 1.0/2.0/3.0 engine, and zero Go/gRPC bloat.
- **Pre-compiled Svelte 5 Web Console** (`web/`): ~45 KB gzipped static bundle served directly by `pwnpi-daemon` — zero Node.js and zero runtime overhead on the Pi.
- **Minimal Buildroot 2026.02.3 images (`rpi0w` & `rpi02w`)**: BusyBox init, no OLED/SPI overhead, no kernel boot logo, auto-expanding persistent `/data` partition (uses your full SD card), unique per-device generated credentials, and pre-installed pentest & diagnostic tools.

> **Authorized testing only.** Use PwnPi only on systems you own or have explicit written permission to test. See [DISCLAIMER.md](docs/DISCLAIMER.md).

---

## Documentation

| Guide | What's Inside |
|---|---|
| **[Quick Start](docs/QUICKSTART.md)** | Download the **[Latest Release](https://github.com/MrJSA/PwnPi/releases/latest)**, flash to microSD, first-boot credentials, connecting over USB/WiFi, and troubleshooting |
| **[Build & Install from Source](docs/INSTALL.md)** | Building `rpi0w` & `rpi02w` images in Linux/WSL2, SD card partition layout, REST API reference, and `pwnpi` CLI |
| **[Updating PwnPi](docs/UPDATE.md)** | Hot-updating over SSH (preserving your scripts & settings) and upgrading via Backup & Restore |
| **[Changelog](docs/CHANGELOG.md)** | Release history and highlights |
| **[Security Policy](docs/SECURITY.md)** | Secure-by-default design and vulnerability reporting |
| **[Contributing](docs/CONTRIBUTING.md)** | Development workflow for Rust, Svelte 5, and Buildroot |
| **[Disclaimer](docs/DISCLAIMER.md)** | Authorized testing notice and warranty disclaimer |

---

## Features at a Glance

- **Composite USB OTG Gadget (`Cable`):** Runtime-reconfigurable **RNDIS**, **CDC ECM**, **HID Keyboard**, **HID Mouse**, **USB Serial (ACM)**, and **Mass Storage (64 MB–4 GB FAT32 / CD-ROM ISO)** with a live **7-endpoint `dwc2` hardware meter**, custom USB VID/PID/manufacturer/product/serial, and automatic reconnect.
- **HID Keyboard, DuckyScript 1.0 / 2.0 / 3.0 & Mouse:** International UTF-8 keyboard layouts (`DE`, `US`, `GB`, `FR`, `CH`, `ES`, `IT`, `RU`, etc.), **Windows / MacOS / Linux / ChromeOS** tabs with **9 shared categories**, collapsible subfolders, **drag-and-drop script moving & file upload**, Quick Type, and an **HID Mouse & Jiggler** panel.
- **Templates & Profiles:** Snapshot your live USB, WiFi, Bluetooth, Network, Triggers, and Sequences into named profiles, **Deploy** or **Overwrite** in 1 click, and pick your **Boot Default**.
- **Triggers & Multi-Step Action Sequences:** Chain multiple DuckyScripts and actions with custom millisecond delays (run manually with **`▶ Run Now`** or automatically on **USB Connected**, **DHCP Lease**, **Boot**, **WiFi AP Started**, or **GPIO Pin Pressed**).
- **WiFi & Bluetooth NAP:** WPA2-PSK CCMP Access Point (with per-device random 20-char PSK), Station (Client), STA with AP Failover, selectable regulatory country code, and BlueZ 5 Bluetooth NAP bridge (`bteth`).
- **Network & DHCP Leases:** Live DHCP lease table plus a per-interface editor for `usbeth`, `wlan0`, and `bteth`.
- **System Tools:** Browser **Live Log Viewer** (`pwnpi.log`, `firstboot.log`, `dmesg`), one-click **`.tar.gz` Config Backup & Restore**, optional **HTTPS (Self-Signed TLS on `:8443`)**, **Onboard ACT LED** controls, **GPIO Button Watcher**, Web Console password change, and power controls.

---

## Screenshots

| Dashboard | USB Gadget (Cable & 7-Endpoint Budget) |
|---|---|
| ![Dashboard](docs/screenshots/dashboard.png) | ![USB Gadget](docs/screenshots/usb-gadget.png) |

| HID Keyboard, DuckyScript 3.0 & Mouse | Templates & Profiles |
|---|---|
| ![HID and DuckyScript](docs/screenshots/hid-duckyscript.png) | ![Templates and Profiles](docs/screenshots/templates.png) |

| Triggers & Multi-Step Action Sequences | Network & DHCP Leases |
|---|---|
| ![Triggers and Action Sequences](docs/screenshots/triggers-sequences.png) | ![Network and DHCP Leases](docs/screenshots/network-leases.png) |

| System (Live Logs, Backup/Restore, HTTPS, LED & GPIO) |
|---|
| ![System](docs/screenshots/system.png) |
