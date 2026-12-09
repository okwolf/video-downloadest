#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
command -v cargo >/dev/null || { echo "Rust and Cargo are required to test the companion app." >&2; exit 1; }

cargo test --manifest-path "$ROOT/companion/Cargo.toml" --workspace
