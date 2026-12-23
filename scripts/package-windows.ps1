# Package built muslin and muslin-editor binaries for Windows.
# Usage: ./scripts/package-windows.ps1 -Tag v0.6.0 -Label windows-x86_64
# Run from the repository root after `cargo build --release --locked -p muslin-cli -p muslin-app`.
param(
    [Parameter(Mandatory = $true)][string]$Tag,
    [Parameter(Mandatory = $true)][string]$Label
)

$ErrorActionPreference = "Stop"

$stage = Join-Path "dist" ".stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $stage "examples") | Out-Null
Copy-Item "target/release/muslin.exe" (Join-Path $stage "muslin.exe")
Copy-Item "target/release/muslin-editor.exe" (Join-Path $stage "muslin-editor.exe")
Copy-Item "README.md" $stage
Copy-Item "LICENSE" $stage
Copy-Item "examples/tshirt.muslin" (Join-Path $stage "examples")
Copy-Item "examples/layered.muslin" (Join-Path $stage "examples")
Copy-Item "examples/sketch-dress.svg" (Join-Path $stage "examples")
Copy-Item "examples/sketch-dress.png" (Join-Path $stage "examples")
Copy-Item "examples/sketch-front-back.svg" (Join-Path $stage "examples")
Copy-Item "examples/pleated-skirt.spec.json" (Join-Path $stage "examples")
Copy-Item "examples/pleated-skirt.muslin" (Join-Path $stage "examples")
New-Item -ItemType Directory -Force -Path (Join-Path $stage "examples/patterns") | Out-Null
Copy-Item "examples/patterns/muslin_sample_tee.svg" (Join-Path $stage "examples/patterns")
Copy-Item "examples/patterns/muslin_sample_tee.dxf" (Join-Path $stage "examples/patterns")
New-Item -ItemType Directory -Force -Path (Join-Path $stage "examples/motion") | Out-Null
Copy-Item "examples/motion/walk.bvh" (Join-Path $stage "examples/motion")
Copy-Item "examples/motion/wave.fbx" (Join-Path $stage "examples/motion")
New-Item -ItemType Directory -Force -Path (Join-Path $stage "examples/regression") | Out-Null
Copy-Item "examples/regression/README.md" (Join-Path $stage "examples/regression")
Copy-Item "examples/regression/*.scene.json" (Join-Path $stage "examples/regression")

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
