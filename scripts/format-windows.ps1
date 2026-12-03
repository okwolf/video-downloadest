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
        dotnet format whitespace $directory --folder --verbosity quiet
        if ($LASTEXITCODE -ne 0) {
            throw "Formatting failed for $directory"
        }
    }
} finally {
    Pop-Location
}
