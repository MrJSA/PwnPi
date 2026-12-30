#!/bin/bash
# post-image.sh -- Builds boot.vfat, data.ext4, and the flashable sdcard.img
# for Raspberry Pi Zero / Zero W.
set -euo pipefail

BOARD_DIR="$(cd "$(dirname "$0")" && pwd)"
GENIMAGE_TMP="$BUILD_DIR/genimage.tmp"
ROOTPATH_TMP="$(mktemp -d)"
trap 'rm -rf "$ROOTPATH_TMP"' EXIT

run_genimage() {
	rm -rf "$GENIMAGE_TMP"
	genimage \
		--rootpath "$ROOTPATH_TMP" \
		--tmppath "$GENIMAGE_TMP" \
		--inputpath "$BINARIES_DIR" \
		--outputpath "$BINARIES_DIR" \
		--config "$1"
}

# Collect all boot files: DTBs, overlays, rpi-firmware/*, and zImage
FILES=()
for f in "$BINARIES_DIR"/*.dtb "$BINARIES_DIR"/rpi-firmware/*; do
	[ -e "$f" ] || continue
	FILES+=("${f#"$BINARIES_DIR"/}")
done
KERNEL="$(sed -n 's/^kernel=//p' "$BINARIES_DIR/rpi-firmware/config.txt")"
FILES+=("${KERNEL:-zImage}")

# Ship a ready-to-edit pwnpi.conf template on the FAT32 boot partition so the
# operator can change WIFI_COUNTRY (e.g. US / DE) or SSID right from Windows/Mac.
cat > "$BINARIES_DIR/pwnpi.conf.example" <<EOF
# Rename this file to pwnpi.conf on the boot partition to override defaults at boot.
# WIFI_COUNTRY can be any 2-letter ISO code (e.g. US, DE, GB, NL).
WIFI_COUNTRY=${PWNPI_WIFI_COUNTRY:-US}
SSID=${PWNPI_SSID:-PwnPi}
PSK=
EOF
FILES+=("pwnpi.conf.example")

{
	echo 'image boot.vfat {'
	echo '	vfat {'
	echo '		label = "PWNPI_BOOT"'
	echo '		files = {'
	for entry in "${FILES[@]}"; do
		printf '\t\t\t"%s",\n' "$entry"
	done
	echo '		}'
	echo '	}'
	echo '	size = 64M'
	echo '}'
	echo
	echo 'image data.ext4 {'
	echo '	ext4 {'
	echo '		label = "pwnpi-data"'
	echo '		use-mke2fs = true'
	echo '	}'
	echo '	size = 256M'
	echo '}'
} > "$BINARIES_DIR/genimage-boot.cfg"
run_genimage "$BINARIES_DIR/genimage-boot.cfg"

# Build the final sdcard.img (p1=boot, p2=rootfs, p3=data)
run_genimage "$BOARD_DIR/genimage-sdcard.cfg"

echo "Flashable Pi Zero W image ready: $BINARIES_DIR/sdcard.img"
