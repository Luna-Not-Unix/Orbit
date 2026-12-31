SDK  ?= aarch64-swift-linux-musl

.PHONY: deploy clean

deploy:
	@test -n "$(HOST)" || (echo "Set HOST=user@host to choose the deployment target" >&2; exit 2)
	@test -n "$(DEST)" || (echo "Set DEST=/remote/path to choose the deployment directory" >&2; exit 2)
	@set -eu; bin_path=$$(swift build -c release --swift-sdk $(SDK) --show-bin-path); \
		swift build -c release --swift-sdk $(SDK); \
		rsync -avz "$$bin_path/orbit" "$(HOST):$(DEST)/orbit"

clean:
	@echo "Cleaning the trash in the factory"
	swift package clean
