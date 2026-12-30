################################################################################
#
# pwnpi (pure Rust workspace)
#
################################################################################

PWNPI_VERSION = 0.1.0
PWNPI_SOURCE =
PWNPI_SRC_DIR = $(BR2_EXTERNAL_PWNPI_PATH)/..

ifeq ($(BR2_aarch64),y)
PWNPI_RUST_TARGET = aarch64-unknown-linux-gnu
PWNPI_CARGO_ENV = \
	CARGO_TARGET_DIR=$(@D)/target \
	CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$(TARGET_CC) \
	CC_aarch64_unknown_linux_gnu=$(TARGET_CC) \
	AR_aarch64_unknown_linux_gnu=$(TARGET_AR)
else
PWNPI_RUST_TARGET = arm-unknown-linux-gnueabihf
PWNPI_CARGO_ENV = \
	CARGO_TARGET_DIR=$(@D)/target \
	CARGO_TARGET_ARM_UNKNOWN_LINUX_GNUEABIHF_LINKER=$(TARGET_CC) \
	CC_arm_unknown_linux_gnueabihf=$(TARGET_CC) \
	AR_arm_unknown_linux_gnueabihf=$(TARGET_AR)
endif

define PWNPI_BUILD_CMDS
	cd $(PWNPI_SRC_DIR)/rust && $(PWNPI_CARGO_ENV) cargo build --release \
		--target $(PWNPI_RUST_TARGET) \
		-p pwnpi-daemon -p pwnpi-cli -p pwnpi-hashpw
endef

define PWNPI_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/target/$(PWNPI_RUST_TARGET)/release/pwnpi-daemon $(TARGET_DIR)/usr/local/bin/pwnpi-daemon
	$(INSTALL) -D -m 0755 $(@D)/target/$(PWNPI_RUST_TARGET)/release/pwnpi-cli    $(TARGET_DIR)/usr/local/bin/pwnpi
	$(INSTALL) -D -m 0755 $(@D)/target/$(PWNPI_RUST_TARGET)/release/pwnpi-hashpw $(TARGET_DIR)/usr/local/bin/pwnpi-hashpw

	rm -rf $(TARGET_DIR)/usr/local/pwnpi
	mkdir -p $(TARGET_DIR)/usr/local/pwnpi/www $(TARGET_DIR)/usr/local/pwnpi/keymaps
	cp -R $(PWNPI_SRC_DIR)/web/dist/. $(TARGET_DIR)/usr/local/pwnpi/www/
	if [ -d "$(PWNPI_SRC_DIR)/keymaps" ]; then \
		cp -R $(PWNPI_SRC_DIR)/keymaps/. $(TARGET_DIR)/usr/local/pwnpi/keymaps/; \
	fi
	if [ -d "$(PWNPI_SRC_DIR)/payloads" ]; then \
		mkdir -p $(TARGET_DIR)/usr/local/pwnpi/payloads-seed; \
		cp -R $(PWNPI_SRC_DIR)/payloads/. $(TARGET_DIR)/usr/local/pwnpi/payloads-seed/; \
	fi
	chmod -R a+rX $(TARGET_DIR)/usr/local/pwnpi
endef

$(eval $(generic-package))
