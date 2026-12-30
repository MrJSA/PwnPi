# Updating PwnPi

There are two ways to update PwnPi depending on whether you want a fast in-place update or a full OS image upgrade.

---

## Option 1: Hot-Update Over SSH (No Re-Flash Needed)

Hot-updating replaces only the `pwnpi-daemon` binary and/or the static Svelte 5 Web Console on the rootfs partition. **All of your custom DuckyScripts, subfolders, templates, triggers, sequences, WiFi/USB settings, and UMS drives live on `/data` and stay completely intact.**

### Using `make deploy` (after building locally)
```bash
make web
make firmware WIFI_COUNTRY=DE SSID=PwnPi
make deploy PI=172.16.0.1
```

### Manual SSH Commands
```bash
# Update Web Console UI only (instant, no daemon restart needed)
ssh root@172.16.0.1 "rm -rf /usr/local/pwnpi/www/*"
scp -r web/dist/* root@172.16.0.1:/usr/local/pwnpi/www/

# Update pwnpi-daemon binary (settings in /data/db/startup.json are preserved)
scp ~/pwnpi-build/output/target/usr/local/bin/pwnpi-daemon root@172.16.0.1:/tmp/pwnpi-daemon.new
ssh root@172.16.0.1 "chmod 0755 /tmp/pwnpi-daemon.new && mv /tmp/pwnpi-daemon.new /usr/local/bin/pwnpi-daemon && sync && killall pwnpi-daemon"
```

After updating the Web UI, press **`Ctrl + Shift + R`** in your browser to load the new JavaScript bundle.

---

## Option 2: Upgrading to a New Full Release Image (With Backup & Restore)

Use this when a new **[GitHub Release](https://github.com/MrJSA/PwnPi/releases/latest)** includes kernel, Buildroot, or system package updates:

1. **Back up your config & scripts before flashing:**
   - Open the Web Console → **System** → **Config Backup & Restore** → click **Download Backup (`.tar.gz`)**.
   - This saves all of `/data/db` (templates, profiles, triggers, action sequences) and `/data/payloads` (all your custom DuckyScripts and folders).
2. **Flash the new `.img.xz` release** following [QUICKSTART.md](QUICKSTART.md).
3. **Restore your backup:**
   - Boot the Pi, sign in to the Web Console → **System** → **Config Backup & Restore** → click **Restore from Backup...** and select your `.tar.gz` file.
   - *(Optional)* Reboot or deploy your saved profile in **Templates** to apply your previous USB/WiFi/Trigger setup immediately.
