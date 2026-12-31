#!/usr/bin/env sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
dependency_path="$repo_root/../rust-sel4"
revision=f631577eb7def6fe6fb57fcaf7b8fd61bf144fcc

if [ -e "$dependency_path" ]; then
    head=$(git -C "$dependency_path" rev-parse HEAD 2>/dev/null || true)
    if [ "$head" != "$revision" ]; then
        echo "$dependency_path exists and is not the pinned rust-sel4 revision; move it aside first." >&2
        exit 1
    fi
    echo "rust-sel4 is already at $revision"
    exit 0
fi

git clone --filter=blob:none https://github.com/seL4/rust-sel4.git "$dependency_path"
git -C "$dependency_path" checkout --detach "$revision"
