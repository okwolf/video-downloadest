#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

command -v swift >/dev/null || { echo "Swift is required to check the macOS icon generator formatting." >&2; exit 1; }

swift format lint --strict --configuration "$ROOT/.swift-format" \
  "$ROOT/companion/macos/generate-icon.swift"
