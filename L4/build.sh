#!/usr/bin/env sh
set -eu
"$(dirname -- "$0")/bootstrap.sh"
cd "$(dirname -- "$0")"
cargo build --release --locked --target aarch64-sel4
