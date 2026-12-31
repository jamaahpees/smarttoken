param(
    [string]$Toolchain = ""
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$web = Join-Path $root "web"
$desktop = Join-Path $root "desktop"
$srcTauri = Join-Path $desktop "src-tauri"

if ($Toolchain) {
    $env:RUSTUP_TOOLCHAIN = $Toolchain
}

Write-Host "==> Building web frontend"
Push-Location $web
try {
    npm run build
    if ($LASTEXITCODE -ne 0) { throw "web build failed" }
} finally {
    Pop-Location
}

Write-Host "==> Building SmartToken engine (release)"
Push-Location $root
try {
    cargo build --release -p smarttoken
    if ($LASTEXITCODE -ne 0) { throw "engine release build failed" }
} finally {
    Pop-Location
}

$engineExe = Join-Path $root "target\release\smarttoken.exe"
if (-not (Test-Path $engineExe)) { throw "engine binary missing: $engineExe" }
$binDir = Join-Path $srcTauri "binaries"
New-Item -ItemType Directory -Force -Path $binDir | Out-Null
Copy-Item $engineExe (Join-Path $binDir "smarttoken-engine.exe") -Force
Write-Host "==> Bundled engine sidecar resource: $(Join-Path $binDir 'smarttoken-engine.exe')"

Write-Host "==> Building Tauri NSIS installer"
Push-Location $desktop
try {
    npx tauri build
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed" }
} finally {
    Pop-Location
}

$nsisDir = Join-Path $srcTauri "target\release\bundle\nsis"
if (-not (Test-Path $nsisDir)) { throw "NSIS output directory not found: $nsisDir" }
$installer = Get-ChildItem $nsisDir -Filter "*setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $installer) { throw "NSIS installer not produced in $nsisDir" }

$outDir = Join-Path $desktop "installers"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$dest = Join-Path $outDir $installer.Name
Copy-Item $installer.FullName $dest -Force
Write-Host "Installer ready: $dest"
Write-Host "Installer bytes: $((Get-Item $dest).Length)"
