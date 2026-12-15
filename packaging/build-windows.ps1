<#
.SYNOPSIS
  Build unsigned Scrupulous Windows release packages.
.DESCRIPTION
  Produces a portable ZIP for x64, x86, or ARM64 and, when Inno Setup is installed,
  an installer for x64 or x86. The ZIP and installer contain the GUI, CLI, app icon,
  README, and both license texts.
.EXAMPLE
  pwsh packaging/build-windows.ps1 -Arch x64
  pwsh packaging/build-windows.ps1 -Arch arm64 -NoBuild
#>
[CmdletBinding()]
param(
    [ValidateSet('x64', 'x86', 'arm64')]
    [string] $Arch = 'x64',
    [switch] $NoBuild
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Target = switch ($Arch) {
    'x64' { 'x86_64-pc-windows-msvc' }
    'x86' { 'i686-pc-windows-msvc' }
    'arm64' { 'aarch64-pc-windows-msvc' }
}
$Machine = switch ($Arch) {
    'x64' { 0x8664 }
    'x86' { 0x014c }
    'arm64' { 0xaa64 }
}

function Get-WorkspaceVersion {
    if ($env:SCRUPULOUS_VERSION) { return $env:SCRUPULOUS_VERSION }
    $InWorkspacePackage = $false
    foreach ($Line in Get-Content (Join-Path $Root 'Cargo.toml')) {
        if ($Line -match '^\s*\[') {
            $InWorkspacePackage = ($Line.Trim() -eq '[workspace.package]')
            continue
        }
        if ($InWorkspacePackage -and $Line -match '^\s*version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw 'Could not read [workspace.package] version from Cargo.toml.'
}

function Invoke-Native([string] $What, [scriptblock] $Command) {
    Write-Host "==> $What" -ForegroundColor Cyan
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE." }
}

function Get-PeHeader([string] $Path) {
    $Bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($Bytes.Length -lt 0x40 -or [System.Text.Encoding]::ASCII.GetString($Bytes, 0, 2) -ne 'MZ') {
        throw "$Path is not a valid PE executable (DOS header missing)."
    }
    $PeOffset = [BitConverter]::ToInt32($Bytes, 0x3c)
    if ($PeOffset -lt 0x40 -or $PeOffset + 0x60 -gt $Bytes.Length -or
        $Bytes[$PeOffset] -ne 0x50 -or $Bytes[$PeOffset + 1] -ne 0x45 -or
        $Bytes[$PeOffset + 2] -ne 0 -or $Bytes[$PeOffset + 3] -ne 0) {
        throw "$Path has an invalid PE header."
    }
    return @{
        Machine = [BitConverter]::ToUInt16($Bytes, $PeOffset + 4)
        Subsystem = [BitConverter]::ToUInt16($Bytes, $PeOffset + 0x5c)
    }
}

$Version = Get-WorkspaceVersion
$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist' }
if (-not [IO.Path]::IsPathRooted($Dist)) { $Dist = Join-Path $Root $Dist }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
if (-not [IO.Path]::IsPathRooted($TargetDir)) { $TargetDir = Join-Path $Root $TargetDir }
$BinDir = Join-Path $TargetDir "$Target\release"
$Stage = Join-Path $TargetDir "windows-package\$Arch"
$PortableName = "Scrupulous-$Version-windows-$Arch-portable"
$PortableDir = Join-Path $TargetDir "windows-package\$PortableName"
$PortableZip = Join-Path $Dist "$PortableName.zip"

New-Item -ItemType Directory -Force -Path $Dist | Out-Null
Write-Host "==> Packaging Scrupulous $Version for Windows $Arch ($Target)" -ForegroundColor Cyan
if (-not $NoBuild) {
    $FlagVariable = 'CARGO_TARGET_' + ($Target.ToUpperInvariant() -replace '-', '_') + '_RUSTFLAGS'
    $OldFlags = [Environment]::GetEnvironmentVariable($FlagVariable, 'Process')
    $NewFlags = if ($OldFlags) { "$OldFlags -C target-feature=+crt-static" } else { '-C target-feature=+crt-static' }
    [Environment]::SetEnvironmentVariable($FlagVariable, $NewFlags, 'Process')
    Invoke-Native "Installing Rust target $Target" { rustup target add $Target }
    Invoke-Native "Building locked release binaries for $Arch" {
        Push-Location $Root
        try { cargo build --locked --release -p scrupulous-studio -p scrupulous-studio-cli --target $Target }
        finally { Pop-Location }
    }
}

foreach ($RequiredFile in @('Scrupulous.exe', 'scrupulous-studio-cli.exe')) {
    $Path = Join-Path $BinDir $RequiredFile
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Release binary is missing: $Path. Build first or omit -NoBuild."
    }
}
$ExpectedSubsystems = @{ 'Scrupulous.exe' = 2; 'scrupulous-studio-cli.exe' = 3 }
foreach ($File in $ExpectedSubsystems.Keys) {
    $Header = Get-PeHeader (Join-Path $BinDir $File)
    if ($Header.Machine -ne $Machine) {
        throw "$File targets PE machine 0x$('{0:X4}' -f $Header.Machine), expected 0x$('{0:X4}' -f $Machine) ($Arch)."
    }
    if ($Header.Subsystem -ne $ExpectedSubsystems[$File]) {
        throw "$File has PE subsystem $($Header.Subsystem), expected $($ExpectedSubsystems[$File])."
    }
    Write-Host "    Validated $File ($Arch, subsystem $($Header.Subsystem))."
}

Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $Stage, $PortableDir
New-Item -ItemType Directory -Force -Path $Stage, $PortableDir | Out-Null
Copy-Item -LiteralPath (Join-Path $BinDir 'Scrupulous.exe') -Destination (Join-Path $Stage 'scrupulous-studio.exe')
Copy-Item -LiteralPath (Join-Path $BinDir 'scrupulous-studio-cli.exe') -Destination $Stage
$Docs = @('README.md', 'LICENSE-MIT', 'LICENSE-APACHE')
foreach ($Document in $Docs) {
    $Path = Join-Path $Root $Document
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Required release document is missing: $Path" }
    Copy-Item -LiteralPath $Path -Destination $Stage
}
$Icon = Join-Path $Root 'assets\app-icon\scrupulous.ico'
if (-not (Test-Path -LiteralPath $Icon -PathType Leaf)) { throw "Windows app icon is missing: $Icon" }
Copy-Item -LiteralPath $Icon -Destination $Stage
Copy-Item -Path (Join-Path $Stage '*') -Destination $PortableDir -Recurse -Force

Remove-Item -Force -ErrorAction SilentlyContinue $PortableZip
Compress-Archive -Path (Join-Path $PortableDir '*') -DestinationPath $PortableZip -CompressionLevel Optimal
Write-Host "    Portable ZIP: $PortableZip" -ForegroundColor Green

# Inno Setup's x86/x64 installer supports the current architecture matrix. ARM64 gets
# the standalone ZIP; no incorrectly labelled or emulated installer is produced.
if ($Arch -ne 'arm64') {
    $ProgramFilesX86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    $IsccCandidates = @()
    if ($ProgramFilesX86) { $IsccCandidates += Join-Path $ProgramFilesX86 'Inno Setup 6\ISCC.exe' }
    if ($env:ProgramFiles) { $IsccCandidates += Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe' }
    $IsccCommand = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
    $Iscc = if ($IsccCommand) { $IsccCommand.Source } else { $IsccCandidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1 }
    if ($Iscc) {
        $InstallerName = "Scrupulous-$Version-Setup-$Arch.exe"
        $Installer = Join-Path $Dist $InstallerName
        $IssScript = Join-Path $PSScriptRoot 'windows-installer.iss'
        Invoke-Native 'Compiling the Inno Setup installer' {
            & $Iscc "/DMyAppVersion=$Version" "/DMyAppArch=$Arch" "/DMyAppBinDir=$BinDir" "/DMyAppOutputDir=$Dist" $IssScript
        }
        if (-not (Test-Path -LiteralPath $Installer -PathType Leaf)) {
            throw "Inno Setup did not create the expected installer: $Installer"
        }
        Write-Host "    Installer:    $Installer" -ForegroundColor Green
    } else {
        Write-Warning 'Inno Setup 6 was not found; created the portable ZIP only.'
    }
} else {
    Write-Host '    Inno Setup installer skipped for ARM64; created the portable ZIP.' -ForegroundColor Yellow
}

Write-Host '==> Windows packaging complete (unsigned).' -ForegroundColor Green
