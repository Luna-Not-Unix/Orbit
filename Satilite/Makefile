HOST   ?= bhuvan@raspi.local
DEST   ?= ~/LunaProject/Orbit
TARGET ?= aarch64-unknown-linux-musl
CARGO  ?= cargo

.PHONY: deploy clean

deploy:
	@test -n "$(HOST)" || (echo "Set HOST=user@host to choose the deployment target" >&2; exit 2)
	@test -n "$(DEST)" || (echo "Set DEST=/remote/path to choose the deployment directory" >&2; exit 2)
	@set -eu; $(CARGO) build --release --locked --target $(TARGET); \
		rsync -avz "target/$(TARGET)/release/orbit" "$(HOST):$(DEST)/orbit"

clean:
	@echo "Cleaning the trash in the factory"
	$(CARGO) clean
