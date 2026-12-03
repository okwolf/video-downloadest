$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$directories = @(
    "companion/windows",
    "companion/windows-core",
    "companion/windows-tests"
)

Push-Location $root
try {
    foreach ($directory in $directories) {
        dotnet format whitespace $directory --folder --verify-no-changes --verbosity quiet
        if ($LASTEXITCODE -ne 0) {
            throw "Formatting check failed for $directory. Run scripts/format-windows.ps1."
        }
    }
} finally {
    Pop-Location
}
