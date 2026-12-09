param(
    [string]$Configuration = "Release",
    [string]$RuntimeIdentifier = "x86_64-pc-windows-msvc",
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$BuildVersion = $Version -replace '^v', ''
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$Dist = Join-Path $Root "dist\windows"
$App = Join-Path $Dist "Video Downloadest"
$Zip = Join-Path $Dist "Video Downloadest-$Version-windows-x64.zip"

Push-Location $Root
try {
    npm run build:icons
    if ($LASTEXITCODE -ne 0) { throw "Icon generation failed (exit $LASTEXITCODE)." }
    $env:APP_VERSION = $BuildVersion
    if ($Configuration -eq "Release") {
        cargo build --manifest-path companion/Cargo.toml --package videodownloadest-companion-windows --target $RuntimeIdentifier --release
        if ($LASTEXITCODE -ne 0) { throw "Rust companion build failed (exit $LASTEXITCODE)." }
        cargo build --manifest-path companion/Cargo.toml --package videodownloadest-native-host-bridge --target $RuntimeIdentifier --release
    } else {
        cargo build --manifest-path companion/Cargo.toml --package videodownloadest-companion-windows --target $RuntimeIdentifier
        if ($LASTEXITCODE -ne 0) { throw "Rust companion build failed (exit $LASTEXITCODE)." }
        cargo build --manifest-path companion/Cargo.toml --package videodownloadest-native-host-bridge --target $RuntimeIdentifier
    }
    if ($LASTEXITCODE -ne 0) { throw "Rust Native Messaging bridge build failed (exit $LASTEXITCODE)." }
}
finally { Pop-Location }

Remove-Item $App -Recurse -Force -ErrorAction SilentlyContinue
New-Item (Join-Path $App "NativeHost") -ItemType Directory -Force | Out-Null
$BuildFolder = if ($Configuration -eq "Release") { "release" } else { "debug" }
$Binary = Join-Path $Root "companion\target\$RuntimeIdentifier\$BuildFolder\videodownloadest-companion-windows.exe"
Copy-Item $Binary (Join-Path $App "VideoDownloadestCompanion.exe")
Copy-Item (Join-Path $Root "companion\windows\VideoDownloadestCompanion.exe.manifest") (Join-Path $App "VideoDownloadestCompanion.exe.manifest")
$Bridge = Join-Path $Root "companion\target\$RuntimeIdentifier\$BuildFolder\VideoDownloadestNativeHost.exe"
Copy-Item $Bridge (Join-Path $App "NativeHost")
Copy-Item (Join-Path $Root "native-host\native-host.js") (Join-Path $App "NativeHost")
Copy-Item (Join-Path $Root "native-host\capture-store.js") (Join-Path $App "NativeHost")
Copy-Item (Join-Path $Root "package.json") (Join-Path $App "NativeHost")
New-Item (Join-Path $App "Extension") -ItemType Directory -Force | Out-Null
Copy-Item (Join-Path $Root "extension\*") (Join-Path $App "Extension") -Recurse
@"
Video Downloadest for Windows

1. Extract this folder to a location where you want to keep the app.
2. Run VideoDownloadestCompanion.exe. On first launch, it downloads Node.js and FFmpeg and registers the capture host for your Windows account.
4. Choose Copy folder path, open Chrome extensions, enable Developer mode, then choose Load unpacked and select the copied folder.

Chrome starts the capture host when needed. Captures are saved in Videos\Video Downloadest\completed. Setup and capture logs are under %LOCALAPPDATA%\Video Downloadest\Logs.
Requirements: Windows 10/11 x64, Chrome, and internet access for initial runtime downloads.
"@ | Set-Content (Join-Path $App "Install Guide.txt") -Encoding UTF8
Remove-Item $Zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $App "*") -DestinationPath $Zip -CompressionLevel Optimal
Write-Host "Packaged $Zip"
