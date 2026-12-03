#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

command -v swift >/dev/null || { echo "Swift is required to format Swift source files." >&2; exit 1; }

swift format format --in-place --recursive --configuration "$ROOT/.swift-format" \
  "$ROOT/companion/mac/Sources" \
  "$ROOT/companion/mac/Tests" \
  "$ROOT/companion/mac/Package.swift" \
  "$ROOT/companion/mac/generate-icon.swift"
