#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

command -v swift >/dev/null || { echo "Swift is required to check Swift formatting." >&2; exit 1; }

swift format lint --strict --configuration "$ROOT/.swift-format" --recursive \
  "$ROOT/companion/mac/Sources" \
  "$ROOT/companion/mac/Tests" \
  "$ROOT/companion/mac/Package.swift" \
  "$ROOT/companion/mac/generate-icon.swift"
