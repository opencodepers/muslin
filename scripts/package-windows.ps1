# Package built muslin and muslin-editor binaries for Windows.
# Usage: ./scripts/package-windows.ps1 -Tag v0.6.0 -Label windows-x86_64
# Run from the repository root after `cargo build --release --locked -p muslin-cli -p muslin-app`.
param(
    [Parameter(Mandatory = $true)][string]$Tag,
    [Parameter(Mandatory = $true)][string]$Label
)

$ErrorActionPreference = "Stop"

$binDir = if ($env:CARGO_TARGET_DIR) { Join-Path $env:CARGO_TARGET_DIR "release" } else { "target/release" }
$stage = Join-Path "dist" ".stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $stage "examples") | Out-Null
Copy-Item (Join-Path $binDir "muslin.exe") (Join-Path $stage "muslin.exe")
Copy-Item (Join-Path $binDir "muslin-editor.exe") (Join-Path $stage "muslin-editor.exe")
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

$hash = (Get-FileHash -Algorithm SHA256 -Path $archivePath).Hash.ToLowerInvariant()
$sumLine = "$hash  $archiveName`n"
[System.IO.File]::WriteAllText((Join-Path (Resolve-Path "dist") "$archiveName.sha256"), $sumLine)

Write-Output "Packaged dist/$archiveName"
Write-Output $sumLine.TrimEnd()

# NSIS installer (unsigned). Setup prompts for a per-user install directory.
$makensis = Get-Command "makensis" -ErrorAction SilentlyContinue
if (-not $makensis) {
  $candidate = Join-Path ${env:ProgramFiles(x86)} "NSIS\makensis.exe"
  if (Test-Path $candidate) { $makensis = Get-Item $candidate }
}
if ($makensis) {
  $setupName = "muslin-$Tag-$Label-setup.exe"
  $setupPath = Join-Path "dist" $setupName
  if (Test-Path $setupPath) { Remove-Item -Force $setupPath }
  $stage = Join-Path "dist" ".stage"
  $nsisExe = if ($makensis -is [System.Management.Automation.CommandInfo]) { $makensis.Source } else { $makensis.FullName }
  # NSIS resolves relative /D paths and script paths against its own working directory
  # (the .nsi folder), so pass absolute paths for the icon, stage, output and script.
  $iconPath = (Resolve-Path "packaging\windows\muslin.ico").Path
  $nsiPath = (Resolve-Path "packaging\windows\muslin.nsi").Path
  $stagePath = (Resolve-Path $stage).Path
  $setupPath = Join-Path (Resolve-Path "dist").Path $setupName
  & $nsisExe /DAPP_VERSION=$Tag /DSTAGE_DIR="$stagePath" /DOUT_FILE="$setupPath" /DICON_FILE="$iconPath" "$nsiPath"
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path $setupPath)) { throw "NSIS installer build failed" }
  $setupHash = (Get-FileHash -Algorithm SHA256 -Path $setupPath).Hash.ToLowerInvariant()
  $setupLine = "$setupHash  $setupName`n"
  [System.IO.File]::WriteAllText((Join-Path (Resolve-Path "dist") "$setupName.sha256"), $setupLine)
  Remove-Item -Recurse -Force $stage
  Write-Output "Packaged dist/$setupName"
  Write-Output $setupLine.TrimEnd()
} else {
  Remove-Item -Recurse -Force $stage
  Write-Output "makensis not found; portable zip built, NSIS installer skipped"
}
