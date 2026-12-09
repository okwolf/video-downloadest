param(
    [string]$Configuration = "Release",
    [string]$RuntimeIdentifier = "win-x64",
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$BuildVersion = $Version -replace '^v', ''
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$Project = Join-Path $Root "companion\windows\VideoDownloadestCompanion.csproj"
$Dist = Join-Path $Root "dist\windows"
$App = Join-Path $Dist "Video Downloadest"
$Zip = Join-Path $Dist "Video Downloadest-$Version-windows-x64.zip"

Push-Location $Root
try {
    npm run build:icons
    if ($LASTEXITCODE -ne 0) { throw "Icon generation failed (exit $LASTEXITCODE)." }
}
finally {
    Pop-Location
}

Remove-Item $App -Recurse -Force -ErrorAction SilentlyContinue
New-Item $App -ItemType Directory -Force | Out-Null
dotnet publish $Project -c $Configuration -r $RuntimeIdentifier --self-contained false -p:PublishSingleFile=true "-p:Version=$BuildVersion" -o $App
if ($LASTEXITCODE -ne 0) { throw "Companion publish failed (exit $LASTEXITCODE)." }

$NativeHost = Join-Path $App "NativeHost"
$Extension = Join-Path $App "Extension"
$HostProject = Join-Path $Root "companion\windows-native-host\VideoDownloadestNativeHost.csproj"
dotnet publish $HostProject -c $Configuration -r $RuntimeIdentifier --self-contained false -p:PublishSingleFile=true -o $NativeHost
if ($LASTEXITCODE -ne 0) { throw "Native host publish failed (exit $LASTEXITCODE)." }
New-Item $Extension -ItemType Directory -Force | Out-Null
foreach ($Name in @("native-host.js", "capture-store.js")) {
    Copy-Item (Join-Path $Root "native-host\$Name") (Join-Path $NativeHost $Name)
}
Copy-Item (Join-Path $Root "package.json") (Join-Path $NativeHost "package.json")
Copy-Item (Join-Path $Root "extension\*") $Extension -Recurse

@"
Video Downloadest for Windows

1. Extract this folder to a location where you want to keep the app.
2. Install the .NET 8 Desktop Runtime (x64) if it is not already installed: https://dotnet.microsoft.com/en-us/download/dotnet/8.0/runtime
3. Run VideoDownloadestCompanion.exe. On first launch, it downloads Node.js and FFmpeg and registers the capture host with Chrome for your Windows account (no administrator access needed).
4. In the app, choose Copy folder path.
5. Open Chrome extensions and turn on Developer mode.
6. Choose Load unpacked, paste the copied folder path into the picker, and select the folder.

7. Reload the extension and player page after updates. If upgrading from the HTTP version, remove the old unpacked extension and load this copy again.

Chrome starts the capture host on demand. You can close the companion after setup. Captures are saved in your Videos\Video Downloadest\completed folder. Setup and capture logs are under %LOCALAPPDATA%\Video Downloadest\Logs\native-host.log.

Requirements: Windows 10/11 x64, .NET 8 Desktop Runtime x64, Google Chrome, and an internet connection for the initial runtime downloads.
"@ | Set-Content (Join-Path $App "Install Guide.txt") -Encoding UTF8

Remove-Item $Zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $App "*") -DestinationPath $Zip -CompressionLevel Optimal
Write-Host "Packaged $Zip"
