# Build & Install from Source

This guide covers building PwnPi from source using **Rust**, **Svelte 5**, and **Buildroot 2026.02.3**, plus the SD card layout, CLI usage, and REST API reference.

---

## 1. Prerequisites (Linux or WSL2 Ubuntu)

```bash
sudo apt-get update
sudo apt-get install -y build-essential git wget cpio unzip rsync bc file xz-utils

# Rust toolchain + cross-compilation targets
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup target add arm-unknown-linux-gnueabihf   # Pi Zero / Zero W (ARMv6 32-bit)
rustup target add aarch64-unknown-linux-gnu     # Pi Zero 2 W (ARM64 64-bit)
```

*(Optional, only needed if you modify the Svelte UI in `web/src/`)*: Node.js 20+ and `npm`.

---

## 2. Build Frontend, Run Tests & Build Firmware

Buildroot artifacts are stored on the fast Linux filesystem (`~/pwnpi-build`), and the final flashable `sdcard.img` is automatically copied into the repository root (`./sdcard.img`).

```bash
# 1. Rebuild Svelte 5 static assets (only needed after editing web/src/)
npm --prefix web install
npm --prefix web run build

# 2. Run Rust workspace unit tests
make test

# 3. Build flashable image for Raspberry Pi Zero / Zero W -> ./sdcard.img
make firmware WIFI_COUNTRY=DE SSID=PwnPi

# 4. Or build for Raspberry Pi Zero 2 W (64-bit) -> ./sdcard.img
make firmware BOARD=rpi02w WIFI_COUNTRY=DE SSID=PwnPi

# 5. Package compressed GitHub Release image + SHA256SUMS -> release/
make release VERSION=v0.1.1 WIFI_COUNTRY=DE SSID=PwnPi
make release BOARD=rpi02w VERSION=v0.1.1 WIFI_COUNTRY=DE SSID=PwnPi
```

From **Windows PowerShell** (via WSL2 Ubuntu):
```powershell
wsl -d Ubuntu -- make -C /mnt/c/path/to/PwnPi test
wsl -d Ubuntu -- make -C /mnt/c/path/to/PwnPi firmware WIFI_COUNTRY=DE SSID=PwnPi
```

Other helpful targets: `make firmware-rebuild`, `make firmware-config`, `make firmware-menuconfig`, `make firmware-clean`, `make deploy`.

---

## 3. Repository Layout

```text
rust/
  Cargo.toml
  crates/
    pwnpi-core/       # Config types, bcrypt AuthStore, TokenManager, atomic fsync TemplateStore
    pwnpi-usb/        # Linux ConfigFS USB OTG composite gadget manager, usbeth bridge, FAT32 UMS helper
    pwnpi-hid/        # /dev/hidg0 & /dev/hidg1 injector, UTF-8 keymaps, DuckyScript 1.0/2.0/3.0 runner
    pwnpi-net/        # WiFi AP/STA/Failover, Bluetooth NAP, dnsmasq/dhcpcd manager
    pwnpi-triggers/   # Event bus & TriggerAction engine
    pwnpi-daemon/     # Axum HTTP/REST API, static Web Console, UDC/DHCP/GPIO watchers, LED, HTTPS, Sequences
    pwnpi-cli/        # `pwnpi` CLI client
    pwnpi-hashpw/     # `pwnpi-hashpw` credential helper for firstboot
web/                  # Svelte 5 + Vite Web Console (compiled static assets in web/dist/)
keymaps/              # International HID keyboard layouts (JSON)
payloads/             # Seeded benign payload scripts organized by OS/Category
buildroot/            # Buildroot 2026.02.3 external tree (rpi0w & rpi02w)
docs/                 # Documentation and Web Console screenshots
Makefile              # Top-level test, web, firmware, release & deploy targets
Makefile.buildroot    # Buildroot 2026.02.3 orchestration
```

---

## 4. SD Card Partition Layout & Auto-Expansion

The generated `sdcard.img` (580 MB) contains three MBR partitions:

| Partition | Label | Filesystem | Image Size | Runtime Purpose |
|---|---|---|---|---|
| `mmcblk0p1` | `PWNPI_BOOT` | FAT32 | 64 MB | RPi firmware (`bootcode.bin`, `start.elf`, `fixup.dat`), kernel (`zImage` / `Image`), DTBs, `overlays/`, `config.txt`, `cmdline.txt`, `pwnpi.conf.example` |
| `mmcblk0p2` | `rootfs` | ext4 | 256 MB | Minimal Buildroot Linux, Rust binaries, pre-compiled Svelte Web Console, keymaps, baked-in pentest & diagnostic tools |
| `mmcblk0p3` | `pwnpi-data` | ext4 | 256 MB | **Auto-expands on first boot** (`S05data`) to fill 100% of your SD card (with `large_file` enabled for 2 GB+ UMS images). Stores templates/DB, payloads, UMS drives, SSH keys, `auth.json`, WiFi PSK, TLS certs, and credentials. |

### Baked-In Tools
`python3`, `nmap`, `ncat`, `tcpdump`, `socat`, `screen`, `curl`, `wget`, `macchanger`, `ethtool`, `mtr`, `lsof`, `strace`, `iptables`, `iproute2`, `bridge-utils`, `usbutils`, `dosfstools` (`mkfs.vfat`/`mkfs.fat`), `e2fsprogs` (`resize2fs`/`e2fsck`/`tune2fs`), `partx`, `cdrkit` (`genisoimage`), `openssl`, `openssh`.

---

## 5. `pwnpi` CLI Usage

Over SSH on the Pi (or remotely with `--host http://172.16.0.1:8000`):

```bash
pwnpi login --username admin --password '<web-password>'
pwnpi status
pwnpi leases
pwnpi templates
pwnpi type "hello from PwnPi" --layout de
pwnpi ducky /data/payloads/Windows/Prank/ASCIIRickRoll.txt --layout de
```

---

## 6. REST API Reference

All `/api/v1/*` endpoints require `Authorization: Bearer <token>` from `POST /api/auth/login`.

| Endpoint | Methods | Purpose |
|---|---|---|
| `/api/auth/login`, `/api/auth/logout` | `POST` | Issue / revoke 24h sliding bearer token |
| `/api/v1/status` | `GET` | Full system state (USB, WiFi, BT, networks, leases, HID jobs, layouts, UMS images, storage, LED, GPIO, HTTPS, boot profile) |
| `/api/v1/usb` | `POST` | Deploy & persist USB ConfigFS gadget |
| `/api/v1/ums`, `/api/v1/ums/create`, `/api/v1/ums/:name` | `GET`, `POST`, `DELETE` | List, create (4–4096 MB FAT32), and delete UMS backing images |
| `/api/v1/hid/type`, `/api/v1/hid/ducky`, `/api/v1/hid/mouse`, `/api/v1/hid/cancel` | `POST` | Direct typing, DuckyScript 1/2/3 execution, mouse reports, cancel jobs |
| `/api/v1/payloads`, `/file`, `/folder`, `/move`, `/run` | `GET`, `POST`, `DELETE` | Browse, read, save, move, create folders, delete, and run saved scripts |
| `/api/v1/templates`, `/snapshot`, `/:name`, `/:name/deploy`, `/:name/startup` | `GET`, `POST`, `DELETE` | Save snapshots, inspect, deploy, delete, and set boot profile |
| `/api/v1/triggers`, `/api/v1/triggers/test` | `GET`, `POST` | Manage persisted trigger rules and fire test events |
| `/api/v1/sequences`, `/api/v1/sequences/:id/run` | `GET`, `POST` | Manage and manually run multi-step Action Sequences |
| `/api/v1/wifi`, `/api/v1/bluetooth`, `/api/v1/network`, `/api/v1/network/leases` | `GET`, `POST` | Configure & persist WiFi, Bluetooth NAP, interfaces, and view DHCP leases |
| `/api/v1/system/led`, `/gpio`, `/password`, `/logs`, `/backup`, `/restore`, `/https`, `/reboot`, `/shutdown` | `GET`, `POST` | Live logs, backup/restore, HTTPS TLS toggle, ACT LED, GPIO watcher, password, and power |
