# Changelog

## v0.1.0
Initial public release of **PwnPi** — a pure-Rust + Svelte 5 + Buildroot 2026.02.3 firmware for Raspberry Pi Zero / Zero W.

### Highlights
- **Pure-Rust Daemon & CLI (`rust/crates/`):** Composite USB OTG ConfigFS manager (`RNDIS`, `CDC ECM`, `HID Keyboard`, `HID Mouse`, `USB Serial`, `Mass Storage`), DuckyScript 1.0/2.0/3.0 parser & runner, international UTF-8 keymaps, WiFi AP/STA/Failover, Bluetooth NAP, per-interface `dnsmasq`/`dhcpcd` networking, Trigger/Action engine, onboard ACT LED & GPIO watcher, and bcrypt-authenticated REST API.
- **Svelte 5 Static Web Console (`web/`):** Hash-routed single-page app (~42 KB gzipped) with Dashboard, Cable/USB endpoint budget meter, 64 MB–4 GB FAT32 UMS drive manager, OS/Category DuckyScript library with drag-and-drop moving & file upload, HID Mouse & Jiggler, Templates/Profiles, Triggers & Actions, WiFi, Bluetooth, Network & DHCP Leases table/editor, and System tools (Live Log Viewer, `.tar.gz` Config Backup/Restore, optional self-signed HTTPS on `:8443`, ACT LED, GPIO watcher, password change).
- **Minimal Buildroot 2026.02.3 Images (`BOARD=rpi0w` & `BOARD=rpi02w`):** Auto-expanding `/data` partition on first boot (supports 2 GB+ UMS images), unique per-device generated credentials, optional `/boot/pwnpi.conf` & `/boot/authorized_keys` overrides, and pre-installed pentest/diagnostic tools.
