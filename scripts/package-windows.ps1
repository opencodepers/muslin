# Package a built muslin binary for Windows.
# Usage: ./scripts/package-windows.ps1 -Tag v0.1.0 -Label windows-x86_64
# Run from the repository root after `cargo build --release --locked -p muslin-cli`.
param(
    [Parameter(Mandatory = $true)][string]$Tag,
    [Parameter(Mandatory = $true)][string]$Label
)

$ErrorActionPreference = "Stop"

$stage = Join-Path "dist" ".stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item "target/release/muslin.exe" (Join-Path $stage "muslin.exe")
Copy-Item "README.md" $stage
Copy-Item "LICENSE" $stage

$archiveName = "muslin-$Tag-$Label.zip"
$archivePath = Join-Path "dist" $archiveName
if (Test-Path $archivePath) { Remove-Item -Force $archivePath }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $archivePath
Remove-Item -Recurse -Force $stage

$hash = (Get-FileHash -Algorithm SHA256 -Path $archivePath).Hash.ToLowerInvariant()
$sumLine = "$hash  $archiveName`n"
[System.IO.File]::WriteAllText((Join-Path (Resolve-Path "dist") "$archiveName.sha256"), $sumLine)

Write-Output "Packaged dist/$archiveName"
Write-Output $sumLine.TrimEnd()
