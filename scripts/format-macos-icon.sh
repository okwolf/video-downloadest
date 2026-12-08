#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

command -v swift >/dev/null || { echo "Swift is required to format the macOS icon generator." >&2; exit 1; }

swift format format --in-place --configuration "$ROOT/.swift-format" \
  "$ROOT/companion/macos/generate-icon.swift"
