# packaging/build-windows.ps1
# Builds release binaries and packages Windows installer and portable zip archive.
#
# Requirements:
#   - Rust toolchain (cargo)
#   - Inno Setup 6 (optional, for installer .exe: choco install innosetup)
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File packaging\build-windows.ps1

param (
    [switch]$NoBuild = $false
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $Root "dist"
$BinDir = Join-Path $Root "target\release"

# Extract version from Cargo.toml
$CargoToml = Get-Content (Join-Path $Root "Cargo.toml") -Raw
if ($CargoToml -match 'version\s*=\s*"([^"]+)"') {
    $Version = $Matches[1]
} else {
    $Version = "0.4.0"
}

Write-Host "==> Packaging Scrupulous v$Version for Windows" -ForegroundColor Cyan

if (-not (Test-Path $Dist)) {
    New-Item -ItemType Directory -Path $Dist | Out-Null
}

if (-not $NoBuild) {
    Write-Host "==> Compiling release binaries..." -ForegroundColor Cyan
    Push-Location $Root
    try {
        cargo build --release -p scrupulous-studio -p scrupulous-studio-cli
    } finally {
        Pop-Location
    }
}

$Exe = Join-Path $BinDir "Scrupulous.exe"
if (-not (Test-Path $Exe)) {
    Write-Error "Error: binary not found at $Exe"
}
$TranscriptionExe = Join-Path $BinDir "transcribe-cli.exe"
if (-not (Test-Path $TranscriptionExe)) {
    Write-Error "Error: transcription engine not found at $TranscriptionExe. Build the desktop app first."
}
$TranscriptionLicense = Join-Path $BinDir "transcribe.cpp-LICENSE"
$TranscriptionThirdPartyLicense = Join-Path $BinDir "transcribe.cpp-THIRD-PARTY-LICENSES.md"
if (!(Test-Path $TranscriptionLicense) -or !(Test-Path $TranscriptionThirdPartyLicense)) {
    Write-Error "Error: transcription engine license notices are missing from $BinDir. Build the desktop app again."
}

# 1. Create Portable ZIP archive
$ZipStaging = Join-Path $Dist "Scrupulous-v$Version-windows-x86_64"
if (Test-Path $ZipStaging) {
    Remove-Item -Recurse -Force $ZipStaging
}
New-Item -ItemType Directory -Path $ZipStaging | Out-Null

Copy-Item $Exe -Destination (Join-Path $ZipStaging "scrupulous-studio.exe")
Copy-Item $TranscriptionExe -Destination $ZipStaging
Copy-Item $TranscriptionLicense -Destination $ZipStaging
Copy-Item $TranscriptionThirdPartyLicense -Destination $ZipStaging
$CliExe = Join-Path $BinDir "scrupulous-studio-cli.exe"
if (Test-Path $CliExe) {
    Copy-Item $CliExe -Destination $ZipStaging
}
Copy-Item (Join-Path $Root "README.md") -Destination $ZipStaging
Copy-Item (Join-Path $Root "LICENSE-MIT") -Destination $ZipStaging
Copy-Item (Join-Path $Root "LICENSE-APACHE") -Destination $ZipStaging
Copy-Item (Join-Path $Root "assets\app-icon\scrupulous.ico") -Destination $ZipStaging

$ZipPath = Join-Path $Dist "Scrupulous-$Version-windows-x86_64.zip"
if (Test-Path $ZipPath) {
    Remove-Item -Force $ZipPath
}

Write-Host "==> Creating portable zip archive: $ZipPath" -ForegroundColor Cyan
Compress-Archive -Path "$ZipStaging\*" -DestinationPath $ZipPath
Remove-Item -Recurse -Force $ZipStaging

# 2. Build Inno Setup Installer (if ISCC is found)
$IsccPaths = @(
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles}\Inno Setup 6\ISCC.exe",
    "ISCC.exe"
)

$Iscc = $null
foreach ($p in $IsccPaths) {
    if (Get-Command $p -ErrorAction SilentlyContinue) {
        $Iscc = $p
        break
    } elseif (Test-Path $p) {
        $Iscc = $p
        break
    }
}

if ($Iscc) {
    Write-Host "==> Compiling Inno Setup installer..." -ForegroundColor Cyan
    $IssScript = Join-Path $PSScriptRoot "windows-installer.iss"
    & $Iscc "/DMyAppVersion=$Version" $IssScript
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Host "==> Installer created in $Dist" -ForegroundColor Green
} else {
    Write-Host "Notice: Inno Setup 6 (ISCC.exe) not found." -ForegroundColor Yellow
    Write-Host "To generate the setup wizard, install Inno Setup 6 (e.g., 'choco install innosetup' or 'winget install JRSoftware.InnoSetup')." -ForegroundColor Yellow
}

Write-Host "==> Windows packaging complete!" -ForegroundColor Green
