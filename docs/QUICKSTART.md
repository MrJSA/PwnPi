# Quick Start — Download, Flash & Connect

You don't need to compile anything to run PwnPi. Pre-built images for **Raspberry Pi Zero / Zero W** and **Raspberry Pi Zero 2 W** are published automatically on the **[Latest GitHub Release](https://github.com/MrJSA/PwnPi/releases/latest)**.

---

## 1. Download the Latest Release Image

Go to **[Releases (Latest)](https://github.com/MrJSA/PwnPi/releases/latest)** and download the archive for your board:

- **Raspberry Pi Zero / Zero W:** `pwnpi-rpi0w-*.img.xz`
- **Raspberry Pi Zero 2 W:** `pwnpi-rpi02w-*.img.xz`

*(Optional)* Verify integrity using `SHA256SUMS`:
```bash
sha256sum -c SHA256SUMS --ignore-missing
```

---

## 2. Flash to a microSD Card

Use any microSD card (**4 GB or larger** — the `/data` partition automatically expands to fill 100% of your SD card on first boot):

- **Raspberry Pi Imager (recommended):**
  1. Open **Raspberry Pi Imager**.
  2. Click **Choose OS → Use custom** and select the downloaded `.img.xz` file directly (no need to decompress it first).
  3. Select your microSD card and click **Write**.
- **balenaEtcher:** Select the `.img.xz` file → select your microSD card → **Flash**.
- **Linux / macOS `dd`:**
  ```bash
  xz -dc pwnpi-rpi0w-*.img.xz | sudo dd of=/dev/sdX bs=4M conv=fsync status=progress
  ```

---

## 3. *(Optional)* Pre-Boot Configuration

Before inserting the SD card into the Pi, you can open the **`PWNPI_BOOT`** (FAT32) partition on your computer:

- **Override WiFi Country / SSID / Passphrase:** Rename `pwnpi.conf.example` to `pwnpi.conf` and edit:
  ```ini
  WIFI_COUNTRY=DE
  SSID=PwnPi
  PSK=MyStrongPassphrase
  ```
- **Enable Passwordless SSH Key Login:** Copy your public SSH key (e.g. `~/.ssh/id_ed25519.pub`) to a file named `authorized_keys` on `PWNPI_BOOT`. On first boot, `S05data` automatically imports it to `/root/.ssh/authorized_keys` (`0600`).

---

## 4. First Boot & Retrieving Credentials

1. Plug a **data-capable micro-USB cable** into the **inner port labeled `USB`** on your Raspberry Pi Zero / Zero W / Zero 2 W (not the outer `PWR IN` port).
2. Wait **~20–30 seconds** on the first boot while PwnPi expands `/data` to fill your SD card and generates unique per-device passwords and SSH host keys.
3. Retrieve your generated credentials (**no hardcoded passwords** are shipped):
   - **From the SD card:** Unplug after ~30 seconds, plug the card into your PC, and read **`pwnpi-credentials.txt`** on the `PWNPI_BOOT` drive (delete it once you've saved the passwords).
   - **Over SSH (if you added `authorized_keys`):**
     ```bash
     ssh root@172.16.0.1 cat /root/INITIAL_CREDENTIALS.txt
     ```
   - **Over UART Serial Console:** 3.3V USB-TTL on GPIO 14 (TX), GPIO 15 (RX), and GND at `115200 8N1`.

---

## 5. Connect to the Web Console & SSH

### Over USB Ethernet (`172.16.0.1`)
Your PC automatically receives a DHCP lease (`172.16.0.2`) via RNDIS (Windows) or CDC ECM (Linux/macOS):
- **Web Console:** `http://172.16.0.1:8000` (username: `admin`)
- **HTTPS (optional):** Enable in **System → HTTPS (Self-Signed TLS)** to also access `https://172.16.0.1:8443`
- **SSH:** `ssh root@172.16.0.1`

### Over WiFi AP (`172.24.0.1`)
Join the WiFi network (default SSID: `PwnPi`) using the WiFi password from `pwnpi-credentials.txt`:
- **Web Console:** `http://172.24.0.1:8000` (or `https://172.24.0.1:8443` when HTTPS is enabled)
- **SSH:** `ssh root@172.24.0.1`

---

## Troubleshooting

- **USB Ethernet not detected on Windows:** Make sure the cable is in the **inner `USB`** port and is a data cable (not charge-only). In Device Manager, if it appears under *Other devices*, choose *Update driver → Browse my computer → Let me pick → Network adapters → Microsoft → Remote NDIS Compatible Device*.
- **Mass Storage + USB Ethernet endpoint limit:** The Raspberry Pi Zero W & Zero 2 W `dwc2` controller has **7 USB endpoints**. Uncheck **CDC ECM** when enabling **Mass Storage** on Windows (`RNDIS 2 + Keyboard 1 + Mouse 1 + UMS 2 = 6 / 7`).
- **Inspecting logs:** Open **System → Live Log Viewer** in the Web Console, or over SSH inspect `/var/log/pwnpi.log`, `/data/firstboot.log`, and `dmesg`.
- **Resetting first-boot credentials:** Delete `/data/var/lib/pwnpi/firstboot.done` and `/etc/pwnpi/auth.json`, then `reboot`.
