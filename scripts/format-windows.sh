#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
command -v dotnet >/dev/null || { echo ".NET 10 SDK is required to format the Windows companion." >&2; exit 1; }

cd "$ROOT"
for directory in companion/windows companion/windows-core companion/windows-tests; do
  dotnet format whitespace "$directory" --folder --verbosity quiet
done
