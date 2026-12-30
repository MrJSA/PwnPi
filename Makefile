# PwnPi -- Pure-Rust + Svelte 5 + Buildroot firmware for Raspberry Pi Zero W
#
#   make test                                # run Rust unit tests
#   make web                                 # build Svelte 5 static Web Console
#   make firmware [WIFI_COUNTRY=DE]          # build sdcard.img (WSL2 / Linux)
#   make release [VERSION=v0.1.0]            # compress sdcard.img -> release/*.img.xz + SHA256SUMS
#   make firmware-rebuild                    # rebuild Rust binaries + sdcard.img
#   make firmware-menuconfig                 # Buildroot menuconfig
#   make firmware-clean                      # clean Buildroot output
#   make deploy [PI=172.16.0.1]              # hot-deploy daemon + UI over SSH

.PHONY: all test web firmware release firmware-config firmware-rebuild firmware-menuconfig firmware-clean deploy help

all: firmware

test:
	cd rust && cargo test --workspace

web:
	npm --prefix web run build

firmware:
	$(MAKE) -f Makefile.buildroot all

release:
	$(MAKE) -f Makefile.buildroot release

firmware-config:
	$(MAKE) -f Makefile.buildroot config

firmware-rebuild:
	$(MAKE) -f Makefile.buildroot pwnpi-rebuild

firmware-menuconfig:
	$(MAKE) -f Makefile.buildroot menuconfig

firmware-clean:
	$(MAKE) -f Makefile.buildroot clean

deploy:
	$(MAKE) -f Makefile.buildroot deploy

help:
	@sed -n '2,8p' $(firstword $(MAKEFILE_LIST))
