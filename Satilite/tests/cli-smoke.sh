#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
cargo build --release --locked --quiet
bin="target/release/orbit"
test -x "$bin"

expect_usage_error() {
  local description="$1"
  shift
  local output status
  set +e
  output="$("$bin" "$@" 2>&1)"
  status=$?
  set -e
  if [[ "$status" -ne 2 || "$output" != *"usage: orbit"* ]]; then
    printf 'FAIL: %s (exit %s)\n%s\n' "$description" "$status" "$output" >&2
    exit 1
  fi
}

expect_usage_error "missing arguments"
expect_usage_error "unknown option" /tmp/rootfs --unknown /bin/true
expect_usage_error "zero memory limit" /tmp/rootfs --memory-max 0 /bin/true
expect_usage_error "invalid CPU quota" /tmp/rootfs --cpu-quota nope /bin/true
expect_usage_error "zero process limit" /tmp/rootfs --pids-max 0 /bin/true

set +e
output="$("$bin" / /bin/true 2>&1)"
status=$?
set -e
if [[ "$status" -ne 2 || "$output" != *"host root cannot be used"* ]]; then
  printf 'FAIL: host rootfs rejection (exit %s)\n%s\n' "$status" "$output" >&2
  exit 1
fi

echo "Satilite CLI smoke checks passed"
