<#
.SYNOPSIS
  Build unsigned Scrupulous Windows release packages.
.DESCRIPTION
  Produces a portable ZIP for x64, x86, or ARM64 and an installer when Inno Setup
  6.3+ is available. Use -RequireInstaller to require both artifacts in CI.
.EXAMPLE
  pwsh packaging/build-windows.ps1 -Arch x64
  pwsh packaging/build-windows.ps1 -Arch arm64 -NoBuild
#>
[CmdletBinding()]
param(
    [ValidateSet('x64', 'x86', 'arm64')]
    [string] $Arch = 'x64',
    [Alias('SkipBuild')]
    [switch] $NoBuild,
    [switch] $PortableOnly,
    [switch] $RequireInstaller
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($PortableOnly -and $RequireInstaller) {
    throw 'Choose either -PortableOnly or -RequireInstaller.'
}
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
            $InWorkspacePackage = ($Line -match '^\s*\[workspace\.package\]\s*(#.*)?$')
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
    $Reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Path))
    try {
        if ($Reader.BaseStream.Length -lt 0x40 -or $Reader.ReadUInt16() -ne 0x5a4d) {
            throw "$Path is not a valid PE executable (DOS header missing)."
        }
        $Reader.BaseStream.Position = 0x3c
        $PeOffset = $Reader.ReadInt32()
        if ($PeOffset -lt 0x40 -or $PeOffset -gt ($Reader.BaseStream.Length - 0x60)) {
            throw "$Path has an invalid PE offset."
        }
        $Reader.BaseStream.Position = $PeOffset
        if ($Reader.ReadUInt32() -ne 0x00004550) { throw "$Path has an invalid PE signature." }
        $PeMachine = $Reader.ReadUInt16()
        $Reader.BaseStream.Position = $PeOffset + 0x5c
        return @{ Machine = $PeMachine; Subsystem = $Reader.ReadUInt16() }
    } finally {
        $Reader.Dispose()
    }
}

function Find-InnoSetup {
    $Command = Get-Command 'ISCC.exe' -CommandType Application -ErrorAction SilentlyContinue
    if ($Command) { return $Command.Source }
    foreach ($Base in @([Environment]::GetEnvironmentVariable('ProgramFiles(x86)'), $env:ProgramFiles)) {
        if ($Base) {
            $Candidate = Join-Path $Base 'Inno Setup 6/ISCC.exe'
            if (Test-Path -LiteralPath $Candidate -PathType Leaf) { return $Candidate }
        }
    }
}

$Version = Get-WorkspaceVersion
if ($Version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?(\+[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$') {
    throw "Expected a Cargo version, got '$Version'."
}
$Iscc = if (-not $PortableOnly) { Find-InnoSetup }
if ($RequireInstaller -and -not $Iscc) { throw 'Install Inno Setup 6.3 or later to create the installer.' }

$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist' }
if (-not [IO.Path]::IsPathRooted($Dist)) { $Dist = Join-Path $Root $Dist }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
if (-not [IO.Path]::IsPathRooted($TargetDir)) { $TargetDir = Join-Path $Root $TargetDir }
$BinDir = Join-Path $TargetDir "$Target\release"
$PortableName = "Scrupulous-$Version-windows-$Arch-portable"

New-Item -ItemType Directory -Force -Path $Dist | Out-Null
Write-Host "==> Packaging Scrupulous $Version for Windows $Arch ($Target)" -ForegroundColor Cyan
if (-not $NoBuild) {
    $FlagVariable = 'CARGO_TARGET_' + ($Target.ToUpperInvariant() -replace '-', '_') + '_RUSTFLAGS'
    $OldFlags = [Environment]::GetEnvironmentVariable($FlagVariable, 'Process')
    $NewFlags = if ($OldFlags) { "$OldFlags -C target-feature=+crt-static" } else { '-C target-feature=+crt-static' }
    $BuildEnvironment = @{
        $FlagVariable = $NewFlags
        LLAMA_STATIC_CRT = '1'
        LLAMA_BUILD_SHARED_LIBS = '0'
    }
    if ($Arch -eq 'arm64') {
        # llama.cpp needs Clang to build a portable ARM64 CPU baseline on Windows.
        $BuildEnvironment['CMAKE_GENERATOR_aarch64_pc_windows_msvc'] = 'Ninja'
        $BuildEnvironment['CC_aarch64_pc_windows_msvc'] = 'clang-cl'
        $BuildEnvironment['CXX_aarch64_pc_windows_msvc'] = 'clang-cl'
    }
    $PreviousEnvironment = @{}
    Push-Location $Root
    try {
        foreach ($Name in $BuildEnvironment.Keys) {
            $PreviousEnvironment[$Name] = [Environment]::GetEnvironmentVariable($Name, 'Process')
            [Environment]::SetEnvironmentVariable($Name, $BuildEnvironment[$Name], 'Process')
        }
        Invoke-Native "Installing Rust target $Target" { rustup target add $Target }
        Invoke-Native "Building locked release binaries for $Arch" {
            cargo build --locked --release -p scrupulous-studio -p scrupulous-studio-cli --target $Target --target-dir $TargetDir
        }
    } finally {
        foreach ($Name in $PreviousEnvironment.Keys) {
            [Environment]::SetEnvironmentVariable($Name, $PreviousEnvironment[$Name], 'Process')
        }
        Pop-Location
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

$Work = Join-Path $Dist ('.windows-package-' + [guid]::NewGuid().ToString('N'))
$Stage = Join-Path $Work 'stage'
New-Item -ItemType Directory -Path $Stage -Force | Out-Null
try {
    Copy-Item -LiteralPath (Join-Path $BinDir 'Scrupulous.exe') -Destination (Join-Path $Stage 'scrupulous-studio.exe')
    Copy-Item -LiteralPath (Join-Path $BinDir 'scrupulous-studio-cli.exe') -Destination $Stage
    foreach ($File in @('README.md', 'LICENSE-MIT', 'LICENSE-APACHE', 'assets/app-icon/scrupulous.ico')) {
        Copy-Item -LiteralPath (Join-Path $Root $File) -Destination $Stage
    }
    $PortableZip = Join-Path $Work "$PortableName.zip"
    Compress-Archive -Path (Join-Path $Stage '*') -DestinationPath $PortableZip -CompressionLevel Optimal
    if ($Iscc) {
        $InstallerName = "Scrupulous-$Version-Setup-$Arch.exe"
        $Installer = Join-Path $Work $InstallerName
        $IssScript = Join-Path $PSScriptRoot 'windows-installer.iss'
        Invoke-Native 'Compiling the Inno Setup installer' {
            & $Iscc "/DMyAppVersion=$Version" "/DMyAppArch=$Arch" "/DMyAppStage=$Stage" "/DMyAppOutputDir=$Work" $IssScript
        }
        if (-not (Test-Path -LiteralPath $Installer -PathType Leaf)) {
            throw "Inno Setup did not create the expected installer: $Installer"
        }
        Move-Item -LiteralPath $Installer -Destination $Dist -Force
        Write-Host "    Installer:    $(Join-Path $Dist $InstallerName)" -ForegroundColor Green
    } elseif (-not $PortableOnly) {
        Write-Warning 'Inno Setup was not found; created the portable ZIP only.'
    }
    Move-Item -LiteralPath $PortableZip -Destination $Dist -Force
    Write-Host "    Portable ZIP: $(Join-Path $Dist "$PortableName.zip")" -ForegroundColor Green
} finally {
    Remove-Item -LiteralPath $Work -Recurse -Force
}

Write-Host '==> Windows packaging complete (unsigned).' -ForegroundColor Green
