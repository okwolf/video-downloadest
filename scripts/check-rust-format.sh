#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
command -v cargo >/dev/null || { echo "Rust and Cargo are required to check Rust formatting." >&2; exit 1; }

cargo fmt --manifest-path "$ROOT/companion/Cargo.toml" --all -- --check
