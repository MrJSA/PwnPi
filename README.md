# PwnPi — Pure-Rust + Svelte 5 Buildroot Firmware for Raspberry Pi Zero W & Zero 2 W

## About

**PwnPi** is inspired by the original **P4wnP1 A.L.O.A.** concept and feature set, rebuilt from scratch in **Rust**, **Svelte 5**, and **Buildroot 2026.02.3** for **Raspberry Pi Zero / Zero W** and **Raspberry Pi Zero 2 W**.

The original P4wnP1 A.L.O.A. became quite fragile over time — Kali Linux no longer supports it or offers the pre-built image on their website, and most remaining forks and repositories have gone vacant and unmaintained. Rather than patching an aging Go/Raspbian stack, I built my own clean-room version in **Rust** and **Svelte** so it is **fast, secure, refined, and works reliably out of the box**:

- **100% Rust backend** (`rust/crates/`): `pwnpi-daemon`, `pwnpi` CLI, `pwnpi-hashpw`, plus `pwnpi-core`, `pwnpi-usb`, `pwnpi-hid`, `pwnpi-net`, and `pwnpi-triggers` — fast boot, low RAM usage, atomic `fsync` config persistence, and native DuckyScript 1.0/2.0/3.0 execution.
- **Pre-compiled Svelte 5 Web Console** (`web/`): ~45 KB gzipped static bundle served directly by `pwnpi-daemon` — zero Node.js and zero runtime overhead on the Pi.
- **Minimal Buildroot 2026.02.3 images (`rpi0w` & `rpi02w`)**: BusyBox init, no OLED/SPI bloat, no kernel boot logo, auto-expanding persistent `/data` partition (uses your full SD card), unique per-device generated credentials, and baked-in pentest & diagnostic tools.

> **Authorized testing only.** Use PwnPi only on systems you own or have explicit written permission to test. See [DISCLAIMER.md](DISCLAIMER.md).

---

## Quick Start — Download & Flash

You don't need to build anything to get started. Pre-built images for **Raspberry Pi Zero / Zero W** and **Raspberry Pi Zero 2 W** are published automatically on the **[Latest GitHub Release](https://github.com/MrJSA/PwnPi/releases/latest)**:

1. **Download the image for your board** from **[Releases (Latest)](https://github.com/MrJSA/PwnPi/releases/latest)**:
   - **Raspberry Pi Zero / Zero W:** `pwnpi-rpi0w-*.img.xz`
   - **Raspberry Pi Zero 2 W:** `pwnpi-rpi02w-*.img.xz`
   - *(Optional)* Verify the download with `SHA256SUMS`:
     ```bash
     sha256sum -c SHA256SUMS --ignore-missing
     ```
2. **Flash to a microSD card** (4 GB or larger — `/data` auto-expands to use the full card on first boot):
   - **Raspberry Pi Imager (recommended):** Open Raspberry Pi Imager → *Choose OS* → *Use custom* → select the `.img.xz` file directly (no need to extract it) → choose your microSD card → *Write*.
   - **balenaEtcher:** Select the `.img.xz` file → select your microSD card → *Flash*.
   - **Linux / macOS `dd`:**
     ```bash
     xz -dc pwnpi-rpi0w-*.img.xz | sudo dd of=/dev/sdX bs=4M conv=fsync status=progress
     ```
3. ***(Optional)* Pre-boot config:** Open the `PWNPI_BOOT` FAT32 partition on your PC to rename `pwnpi.conf.example` → `pwnpi.conf` (to set `WIFI_COUNTRY` / `SSID` / `PSK`) or drop in your `authorized_keys` file for passwordless SSH.
4. **Boot & connect:** Plug a **data-capable micro-USB cable** into the **inner `USB` port** on the Pi Zero (not `PWR IN`), wait **~20–30 seconds** on first boot, then open **`http://172.16.0.1:8000`** (retrieve your generated first-boot password from `pwnpi-credentials.txt` on `PWNPI_BOOT` or over SSH at `/root/INITIAL_CREDENTIALS.txt`).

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

---

## Web Console & What You Can Adjust

Every tab in the Web Console (`http://172.16.0.1:8000` over USB or `http://172.24.0.1:8000` over WiFi) uses hash-based URLs (`#/usb`, `#/hid/Windows/Prank`, `#/templates`, etc.), so refreshing the browser keeps your current page. All deployed changes automatically persist to `/data/db/startup.json` using atomic `fsync` writes.

### 1. Dashboard (`#/dashboard`)
- Live status cards for **USB Gadget** state & UDC, **WiFi** mode/SSID/country, **Bluetooth** state, **active DHCP leases**, **running HID jobs**, and **`/data` SD card storage** usage.

### 2. USB Gadget / Cable (`#/usb`)
- **Composite USB Functions** (Linux ConfigFS `dwc2` + `libcomposite`):
  - **RNDIS** (`2 ep`) — Windows USB Ethernet with MSFT100 OS descriptors for automatic driver binding.
  - **CDC ECM** (`2 ep`) — Linux / macOS USB Ethernet (bridged with RNDIS onto `usbeth`).
  - **HID Keyboard** (`1 ep`) — `/dev/hidg0` for Quick Type and DuckyScript payloads.
  - **HID Mouse** (`1 ep`) — `/dev/hidg1` for mouse movement, clicks, scrolling, and jiggler.
  - **USB Serial (ACM)** (`2 ep`) — Virtual COM / `ttyACM` port (`/dev/ttyGS0`).
  - **Mass Storage (UMS)** (`2 ep`) — Emulated writable FAT32 USB flash drive or read-only CD-ROM (`.iso`).
- **Live Endpoint Budget Meter (`X / 7`):** The Raspberry Pi Zero / Zero W (and Zero 2 W) `dwc2` hardware controller supports **7 USB endpoints**. To enable **Mass Storage** alongside Windows networking + Keyboard + Mouse, uncheck **CDC ECM** (`RNDIS 2 + Keyboard 1 + Mouse 1 + UMS 2 = 6 / 7`).
- **USB Drive Image Manager:**
  - Create sparse FAT32 drive images from **64 MB up to 4 GB** directly on `/data/ums/` with one click (**+ Create & Select**).
  - Switch between multiple drive images, see which image is currently **Mounted**, delete unused images, or toggle **Read-only CD-ROM mode** for `.iso` files.
- **USB Identity Descriptors:** Customize **Vendor ID**, **Product ID**, **Manufacturer**, **Product**, and **Serial**.
- **Seamless USB Reconnect:** Re-deploying USB over `172.16.0.1` automatically waits for the ~3-second USB re-enumeration and reconnects the Web Console.

### 3. HID Keyboard, DuckyScript & Mouse (`#/hid/<OS>/<Category>`)
- **Quick Type:** Send instant keystrokes using any installed international keymap (`DE`, `US`, `GB`, `FR`, `CH`, `ES`, `IT`, `BE`, `BR`, `CA`, `FI`, `RU`, `SV`, etc.).
- **Organized Script Library:**
  - **4 OS tabs:** `Windows`, `MacOS`, `Linux`, `ChromeOS`.
  - **9 shared category subtabs:** `General`, `Recon`, `Credentials`, `Exfiltration`, `Execution`, `Remote Access`, `Phishing`, `Prank`, `Incident Response` with live script count badges.
  - **Collapsible subfolders, search filter, and Drag-and-Drop:** Drag any script row (via `⋮⋮`) into a subfolder, out to the category root dropzone, or directly onto another category subtab.
  - **One-click `▶ Run`**, **Edit**, **Save to SD**, and **Stop All** (cancels active HID jobs).
- **DuckyScript 1.0 / 2.0 / 3.0 Engine (`pwnpi-hid`):**
  - Classic commands: `REM`, `DELAY`, `DEFAULT_DELAY` / `DEFAULTDELAY`, `STRING`, `STRINGLN`, `REPEAT`, `GUI`/`COMMAND`/`WINDOWS`, `CTRL`, `ALT`, `SHIFT`, function keys, arrow/navigation keys, and modifier combos (`GUI r`, `COMMAND SPACE`, `CTRL ALT DELETE`, etc.).
  - DuckyScript 2.0 / 3.0 features: `DEFINE`, `VAR` (`$x = 1`, arithmetic & variable interpolation in `STRING`), `IF` / `ELSE` / `END_IF`, `WHILE` / `END_WHILE`, `FUNCTION` / `END_FUNCTION`, `STRING` / `STRINGLN` blocks (preserving indentation), `REM_BLOCK` / `END_REM`, `STRING_DELAY`, `HOLD` / `RELEASE`, and `RANDOM_LOWERCASE_LETTER` / `RANDOM_UPPERCASE_LETTER` / `RANDOM_LETTER` / `RANDOM_NUMBER` / `RANDOM_CHAR`.
- **HID Mouse & Jiggler:** Directional movement (`↑ ↓ ← →`) with adjustable step size, **Left / Right / Middle Click**, **Scroll ↑ / ↓**, and an optional **Mouse Jiggler** (subtle cursor nudge every 8 seconds).

### 4. Templates & Profiles (`#/templates`)
- **Save Snapshot:** Capture your current USB, WiFi, Bluetooth, Network, and Trigger configuration into a named profile stored on `/data/db/`.
- **1-Click Deploy:** Switch between setups (e.g. *2 GB Flash Drive*, *Stealth Keyboard Only*, *WiFi Lab*) with automatic reconnect.
- **Set as Boot:** Choose which profile loads automatically on boot (tracked with the green **Boot Default** badge).
- **Inspect & Delete:** View the raw JSON of any profile or delete unused ones.

### 5. Triggers & Actions (`#/triggers`)
- Automate actions without touching the Web Console. Rules are saved to `startup.json` and survive reboots.
- **Supported Events:**
  - `USB Connected to Host` / `USB Disconnected`
  - `DHCP Lease Granted` (optionally filtered by interface, e.g. `usbeth`)
  - `On Boot (Service Started)`
  - `WiFi AP Started`
  - `GPIO Pin Pressed (Falling Edge)` (BCM pins `2–27`)
- **Supported Actions:**
  - `Run DuckyScript` (pick any saved script from `/data/payloads` or enter inline DuckyScript + choose keyboard layout)
  - `Blink Onboard ACT LED` (`1–20` blinks)
  - `Deploy Saved Template`
  - `Run Shell Command`
  - `Log Message`
- Supports **Enable/Disable**, **One-shot** (fire only once per boot), and a **Test** button to trigger any rule immediately.

### 6. WiFi (`#/wifi`)
- **Modes:** `Access Point (WPA2-PSK CCMP)`, `Station (Client)`, `STA with AP Failover`, or `Disabled`.
- **Settings:** Regulatory **Country Code** (`DE`, `US`, `GB`, etc.), **AP SSID**, **AP Passphrase** (leave blank to use the per-device 20-character random PSK in `/etc/pwnpi/generated-ap.psk`; weak/default passphrases are rejected), **Channel** (`1–13`), **Hidden SSID**, and **STA SSID / Passphrase**.

### 7. Bluetooth NAP (`#/bluetooth`)
- Onboard BCM43430 Bluetooth attached automatically over `/dev/ttyAMA0` via BlueZ 5.
- Toggle **Enabled**, **Discoverable**, **Pairable**, **NAP Bridge (`bteth`)**, and **Device Name**.

### 8. Network & DHCP Leases (`#/network`)
- **Active DHCP Leases Table:** Live list of connected clients showing **Interface**, **IP Address**, **Hostname**, **MAC Address**, and **Lease Expiry**.
- **Per-Interface Editor (`usbeth`, `wlan0`, `bteth`):**
  - Switch mode between **DHCP Server (`dnsmasq`)**, **Static IP**, **DHCP Client (`dhcpcd`)**, and **Disabled**.
  - Edit **IP/CIDR**, **DHCP Range Start/End**, **Lease Time**, **Gateway**, and **DNS Server**.

### 9. System (`#/system`)
- **Live Log Viewer:** View `/var/log/pwnpi.log`, `/data/firstboot.log`, or kernel `dmesg` directly in the browser (100/200/500 lines + optional 3-second auto-refresh).
- **Config Backup & Restore:** Download all saved templates, triggers, and DuckyScript payloads (`/data/db` + `/data/payloads`) as a single `.tar.gz` archive, and restore from any backup safely.
- **Optional HTTPS (Self-Signed TLS):** Enable/disable an encrypted TLS proxy on port **8443** alongside HTTP (`:8000`) with an auto-generated self-signed certificate (and one-click cert regeneration).
- **Onboard ACT LED:** `Blink ×3`, `Solid On`, `Off`, `Heartbeat`, or `SD Activity (mmc0)`.
- **GPIO Button Watcher:** Configure BCM GPIO pins (`2–27`) to monitor for button presses to GND and fire `GPIO Pin Pressed` triggers.
- **Change Web Console Password:** Update your bcrypt-hashed `admin` password directly from the UI.
- **Power:** Clean **Reboot Pi** and **Power Off**.

---

## Baked-In Pentest & Diagnostic Tools

Pre-installed in the Buildroot rootfs:
`python3`, `nmap`, `ncat`, `tcpdump`, `socat`, `screen`, `curl`, `wget`, `macchanger`, `ethtool`, `mtr`, `lsof`, `strace`, `iptables`, `iproute2`, `bridge-utils`, `usbutils`, `dosfstools` (`mkfs.vfat`/`mkfs.fat`), `e2fsprogs` (`resize2fs`/`e2fsck`/`tune2fs`), `partx`, `cdrkit` (`genisoimage`), `openssh`.

---

## Repository Layout

```text
rust/
  Cargo.toml
  crates/
    pwnpi-core/       # Config types, bcrypt AuthStore, TokenManager, atomic fsync TemplateStore
    pwnpi-usb/        # Linux ConfigFS USB OTG composite gadget manager, usbeth bridge, FAT32 UMS helper
    pwnpi-hid/        # /dev/hidg0 & /dev/hidg1 injector, UTF-8 keymaps, DuckyScript 1.0/2.0/3.0 runner
    pwnpi-net/        # WiFi AP/STA/Failover, Bluetooth NAP, dnsmasq/dhcpcd manager
    pwnpi-triggers/   # Event bus & TriggerAction engine
    pwnpi-daemon/     # Axum HTTP/REST API, static Web Console, UDC/DHCP/GPIO watchers, LED control
    pwnpi-cli/        # `pwnpi` CLI client
    pwnpi-hashpw/     # `pwnpi-hashpw` credential helper for firstboot
web/                  # Svelte 5 + Vite Web Console (compiled static assets in web/dist/)
keymaps/              # International HID keyboard layouts (JSON)
payloads/             # Seeded benign payload scripts organized by OS/Category
buildroot/            # Buildroot 2026.02.3 external tree for Raspberry Pi Zero / Zero W
Makefile              # Top-level test & firmware build targets
Makefile.buildroot    # Buildroot 2026.02.3 orchestration
```

---

## SD Card Partition Layout & Auto-Expansion

The generated `sdcard.img` (580 MB) contains three MBR partitions:

| Partition | Label | Filesystem | Image Size | Runtime Size & Purpose |
|---|---|---|---|---|
| `mmcblk0p1` | `PWNPI_BOOT` | FAT32 | 64 MB | RPi firmware (`bootcode.bin`, `start.elf`, `fixup.dat`), `zImage`, DTBs, `overlays/`, `config.txt`, `cmdline.txt`, `pwnpi.conf.example` |
| `mmcblk0p2` | `rootfs` | ext4 | 256 MB | Minimal Buildroot Linux, Rust binaries, pre-compiled Svelte Web Console, keymaps, pentest tools |
| `mmcblk0p3` | `pwnpi-data` | ext4 | 256 MB | **Auto-expands on first boot** (`S05data`) to fill 100% of your SD card (with `large_file` enabled for 2 GB+ UMS images). Stores templates/DB, payloads, UMS drives, SSH keys, `auth.json`, WiFi PSK, and credentials. |

---

## Building the Image (`sdcard.img`)

Build artifacts stay on the fast Linux filesystem (`~/pwnpi-build`), and the final `sdcard.img` is automatically copied into the repository root (`sdcard.img`).

### 1. One-Time Prerequisites (WSL2 Ubuntu or Linux)

```bash
sudo apt-get update
sudo apt-get install -y build-essential git wget cpio unzip rsync bc file
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup target add arm-unknown-linux-gnueabihf
```

*(Optional, only needed if you modify the Svelte UI in `web/src/`)*: Node.js 20+ & `npm`.

### 2. Build Frontend, Test Rust & Build Firmware

```bash
# Rebuild Svelte 5 static assets (only needed after editing web/src/)
npm --prefix web install
npm --prefix web run build

# Run Rust workspace unit tests
make test

# Build flashable Pi Zero / Zero W image -> ./sdcard.img
make firmware WIFI_COUNTRY=DE SSID=PwnPi

# Or build for Raspberry Pi Zero 2 W (64-bit) — requires `rustup target add aarch64-unknown-linux-gnu`
make firmware BOARD=rpi02w WIFI_COUNTRY=DE SSID=PwnPi

# Package compressed release image + SHA256SUMS -> release/pwnpi-<BOARD>-<VERSION>.img.xz
make release VERSION=v0.1.0 WIFI_COUNTRY=DE SSID=PwnPi
```

From **Windows PowerShell** (via WSL2 Ubuntu):

```powershell
wsl -d Ubuntu -- make -C /mnt/c/path/to/PwnPi test
wsl -d Ubuntu -- make -C /mnt/c/path/to/PwnPi firmware WIFI_COUNTRY=DE SSID=PwnPi
```

- Override `WIFI_COUNTRY` (`DE`, `US`, `GB`, `NL`, etc.) and `SSID` at build time or at boot time via `pwnpi.conf`.
- Useful targets: `make firmware-rebuild`, `make firmware-config`, `make firmware-menuconfig`, `make firmware-clean`.

---

## Flashing & Pre-Boot Customization

1. Flash `sdcard.img` to a microSD card using **Raspberry Pi Imager** (*Choose OS → Use custom*), **balenaEtcher**, or `dd`:
   ```bash
   sudo dd if=sdcard.img of=/dev/sdX bs=4M conv=fsync status=progress
   ```
2. *(Optional)* Open the **`PWNPI_BOOT`** (FAT32) partition on your PC before first boot:
   - **Override WiFi country / SSID / PSK:** Rename `pwnpi.conf.example` to `pwnpi.conf` and edit:
     ```ini
     WIFI_COUNTRY=DE
     SSID=PwnPi
     PSK=MyStrongPassphrase
     ```
   - **Enable passwordless SSH key login:** Copy your public key (`~/.ssh/id_ed25519.pub`) to a file named `authorized_keys` on `PWNPI_BOOT`. `S05data` automatically imports it to `/root/.ssh/authorized_keys` (`0600`).

---

## Connecting to the Pi After First Boot

### 1. Plug into the Data USB Port
Plug a **data-capable micro-USB cable** into the **inner port labeled `USB`** on the Raspberry Pi Zero / Zero W (not the outer `PWR IN` port).

Wait **~20–30 seconds** on first boot while `S05data` expands `/data` to fill the SD card and `S20pwnpi-firstboot` generates unique SSH host keys and random passwords.

### 2. Retrieve Generated Credentials
PwnPi ships with **no hardcoded passwords**. On first boot, it generates unique per-device passwords for **SSH (`root`)**, the **Web Console (`admin`)**, and the **WiFi AP**:

- **From the SD card:** Unplug after ~30 seconds, insert the card into your PC, and read **`pwnpi-credentials.txt`** on `PWNPI_BOOT` (delete it after saving the passwords).
- **Over SSH (if you added `authorized_keys`):**
  ```bash
  ssh root@172.16.0.1 cat /root/INITIAL_CREDENTIALS.txt
  ```
- **Over Serial Console (UART):** 3.3V USB-TTL on GPIO 14 (TX), GPIO 15 (RX), and GND at `115200 8N1`.

### 3. Access Interfaces
- **Over USB Ethernet (`usbeth`):** Your PC receives `172.16.0.2` via DHCP.
  - Web Console: `http://172.16.0.1:8000` (username: `admin`)
  - SSH: `ssh root@172.16.0.1`
- **Over WiFi AP (`wlan0`):** Join the WiFi network (default SSID `PwnPi`) using the generated WiFi password.
  - Web Console: `http://172.24.0.1:8000`
  - SSH: `ssh root@172.24.0.1`

### 4. Using the `pwnpi` CLI

```bash
pwnpi login --username admin --password '<web-password>'
pwnpi status
pwnpi leases
pwnpi templates
pwnpi type "hello from PwnPi" --layout de
pwnpi ducky /data/payloads/Windows/Prank/ASCIIRickRoll.txt --layout de
```

---

## REST API Overview

All `/api/v1/*` endpoints require `Authorization: Bearer <token>` from `POST /api/auth/login`.

| Endpoint | Methods | Purpose |
|---|---|---|
| `/api/auth/login`, `/api/auth/logout` | `POST` | Issue / revoke 24h sliding bearer token |
| `/api/v1/status` | `GET` | Full system state (USB, WiFi, BT, networks, leases, HID jobs, layouts, UMS images, storage, LED, GPIO, boot profile) |
| `/api/v1/usb` | `POST` | Deploy & persist USB ConfigFS gadget |
| `/api/v1/ums`, `/api/v1/ums/create`, `/api/v1/ums/:name` | `GET`, `POST`, `DELETE` | List, create (4–4096 MB FAT32), and delete UMS backing images |
| `/api/v1/hid/type`, `/api/v1/hid/ducky`, `/api/v1/hid/mouse`, `/api/v1/hid/cancel` | `POST` | Direct typing, DuckyScript 1/2/3 execution, mouse reports, cancel jobs |
| `/api/v1/payloads`, `/file`, `/folder`, `/move`, `/run` | `GET`, `POST`, `DELETE` | Browse, read, save, organize (move/folder), delete, and run saved scripts |
| `/api/v1/templates`, `/snapshot`, `/:name`, `/:name/deploy`, `/:name/startup` | `GET`, `POST`, `DELETE` | Save snapshots, inspect, deploy, delete, and set boot profile |
| `/api/v1/triggers`, `/api/v1/triggers/test` | `GET`, `POST` | Manage persisted trigger rules and fire test events |
| `/api/v1/wifi`, `/api/v1/bluetooth`, `/api/v1/network`, `/api/v1/network/leases` | `GET`, `POST` | Configure & persist WiFi, Bluetooth NAP, interfaces, and view DHCP leases |
| `/api/v1/system/led`, `/gpio`, `/password`, `/logs`, `/backup`, `/restore`, `/https`, `/reboot`, `/shutdown` | `GET`, `POST` | Live logs, backup/restore, HTTPS TLS toggle, ACT LED, GPIO watcher, password, and power |

---

## Hot-Updating Over SSH (No Re-Flash Needed)

After rebuilding locally (`npm --prefix web run build` and/or `make firmware`), you can update a running Pi over SSH without re-flashing the SD card:

```bash
# Update Web Console UI only (instant, no restart needed)
ssh root@172.16.0.1 "rm -rf /usr/local/pwnpi/www/*"
scp -r web/dist/* root@172.16.0.1:/usr/local/pwnpi/www/

# Update pwnpi-daemon binary (settings in /data/db/startup.json are preserved)
scp ~/pwnpi-build/output/target/usr/local/bin/pwnpi-daemon root@172.16.0.1:/tmp/pwnpi-daemon.new
ssh root@172.16.0.1 "chmod 0755 /tmp/pwnpi-daemon.new && mv /tmp/pwnpi-daemon.new /usr/local/bin/pwnpi-daemon && sync && killall pwnpi-daemon"
```

---

## Troubleshooting

- **USB Ethernet not detected on Windows:** Verify the cable is in the **inner `USB`** port and is a data cable (not charge-only). In Device Manager, if it appears under *Other devices*, choose *Update driver → Browse my computer → Let me pick → Network adapters → Microsoft → Remote NDIS Compatible Device*.
- **Mass Storage + USB Ethernet endpoint limit:** The Pi Zero W `dwc2` controller has **7 endpoints**. Disable **CDC ECM** when enabling **Mass Storage** on Windows (`RNDIS + Keyboard + Mouse + UMS = 6 / 7`).
- **Inspecting logs:** View live logs directly in **System → Live Log Viewer**, or over SSH via `/var/log/pwnpi.log`, `/data/firstboot.log`, and `dmesg`.
- **Resetting first-boot credentials:** Delete `/data/var/lib/pwnpi/firstboot.done` and `/etc/pwnpi/auth.json`, then `reboot`.
