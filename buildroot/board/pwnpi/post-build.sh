#!/bin/sh
# post-build.sh -- runs after Buildroot assembles TARGET_DIR ($1).
set -eu
TARGET_DIR="$1"

# 1. Normalize permissions
chmod 0644 \
	"$TARGET_DIR/etc/fstab" \
	"$TARGET_DIR/etc/default/pwnpi" \
	"$TARGET_DIR/etc/ssh/sshd_config"
chmod 0755 \
	"$TARGET_DIR/etc/init.d/S05data" \
	"$TARGET_DIR/etc/init.d/S15rfkill" \
	"$TARGET_DIR/etc/init.d/S20pwnpi-firstboot" \
	"$TARGET_DIR/etc/init.d/S30pwnpi" \
	"$TARGET_DIR/etc/init.d/S45bt-attach" \
	"$TARGET_DIR/usr/local/bin/pwnpi-run"

# Remove obsolete Go binaries/files or temporary bootlog if present
rm -f "$TARGET_DIR/etc/init.d/S10rfkill" \
      "$TARGET_DIR/etc/init.d/S99bootlog" \
      "$TARGET_DIR/usr/local/bin/P4wnP1_service" \
      "$TARGET_DIR/usr/local/bin/P4wnP1_cli" \
      "$TARGET_DIR/usr/local/bin/p4wnp1-hashpw"
rm -rf "$TARGET_DIR/usr/local/P4wnP1"

# 2. Bake selectable build-time WiFi country code & SSID
WIFI_CC="${PWNPI_WIFI_COUNTRY:-DE}"
SSID_VAL="${PWNPI_SSID:-PwnPi}"
sed -i "s|^WIFI_COUNTRY=.*|WIFI_COUNTRY=${WIFI_CC}|" "$TARGET_DIR/etc/default/pwnpi"
sed -i "s|^SSID=.*|SSID=${SSID_VAL}|" "$TARGET_DIR/etc/default/pwnpi"

# 3. Disable stock init scripts that would fight pwnpi-daemon for wlan0/usb0/DHCP
for s in S40network S41dhcpcd S50hostapd S80dnsmasq; do
	rm -f "$TARGET_DIR/etc/init.d/$s"
done

# 4. Wire persistent /data symlinks
mkdir -p "$TARGET_DIR/data" "$TARGET_DIR/boot" "$TARGET_DIR/var/lib"
rm -rf "$TARGET_DIR/etc/pwnpi" "$TARGET_DIR/var/lib/pwnpi" "$TARGET_DIR/etc/p4wnp1" "$TARGET_DIR/var/lib/p4wnp1"
ln -sfn /data/etc/pwnpi "$TARGET_DIR/etc/pwnpi"
ln -sfn /data/var/lib/pwnpi "$TARGET_DIR/var/lib/pwnpi"

[ -L "$TARGET_DIR/root" ] && rm -f "$TARGET_DIR/root"
mkdir -p "$TARGET_DIR/root"
chmod 0700 "$TARGET_DIR/root"
ln -sfn /data/root/.ssh "$TARGET_DIR/root/.ssh"
ln -sfn /data/INITIAL_CREDENTIALS.txt "$TARGET_DIR/root/INITIAL_CREDENTIALS.txt"

# 5. Sanity-check that Rust binaries were installed
[ -x "$TARGET_DIR/usr/local/bin/pwnpi-daemon" ] || {
	echo "post-build: missing /usr/local/bin/pwnpi-daemon" >&2
	exit 1
}
[ -x "$TARGET_DIR/usr/local/bin/pwnpi-hashpw" ] || {
	echo "post-build: missing /usr/local/bin/pwnpi-hashpw" >&2
	exit 1
}
