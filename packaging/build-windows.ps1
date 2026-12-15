<#
.SYNOPSIS
  Build, optionally sign, and package Scrupulous for Windows.
.DESCRIPTION
  Produces a portable ZIP for x64, x86, or ARM64 and, when Inno Setup 6.3+ is
  available, a per-user installer with an optional all-users install. Release
  binaries are checked for their PE architecture and subsystem before packaging.
  Authenticode signing is enabled automatically when signing credentials are set;
  use -RequireSigning in a release job that must not publish unsigned files.
.EXAMPLE
  pwsh packaging/build-windows.ps1 -Arch x64
  pwsh packaging/build-windows.ps1 -Arch arm64 -NoBuild -PortableOnly
  pwsh packaging/build-windows.ps1 -Arch x64 -RequireInstaller -RequireSigning
#>
[CmdletBinding()]
param(
    [ValidateSet('x64', 'x86', 'arm64')]
    [string] $Arch = 'x64',
    [Alias('SkipBuild')]
    [switch] $NoBuild,
    [switch] $PortableOnly,
    [switch] $RequireInstaller,
    [switch] $RequireSigning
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
    $Stream = [IO.File]::OpenRead($Path)
    $Reader = [IO.BinaryReader]::new($Stream)
    try {
        if ($Stream.Length -lt 0x40 -or $Reader.ReadUInt16() -ne 0x5a4d) {
            throw "$Path is not a valid PE executable (DOS header missing)."
        }
        $Stream.Position = 0x3c
        $PeOffset = $Reader.ReadInt32()
        if ($PeOffset -lt 0x40 -or $PeOffset -gt ($Stream.Length - 0x60)) {
            throw "$Path has an invalid PE offset."
        }
        $Stream.Position = $PeOffset
        if ($Reader.ReadUInt32() -ne 0x00004550) { throw "$Path has an invalid PE signature." }
        $PeMachine = $Reader.ReadUInt16()
        $Stream.Position = $PeOffset + 0x5c
        return @{ Machine = $PeMachine; Subsystem = $Reader.ReadUInt16() }
    } finally {
        $Reader.Dispose()
        $Stream.Dispose()
    }
}

function Find-InnoSetup {
    foreach ($Base in @([Environment]::GetEnvironmentVariable('ProgramFiles(x86)'), $env:ProgramFiles)) {
        if ($Base) {
            $Candidate = Join-Path $Base 'Inno Setup 6/ISCC.exe'
            if (Test-Path -LiteralPath $Candidate -PathType Leaf) { return $Candidate }
        }
    }
    # Chocolatey adds a shim named ISCC.exe to PATH. Prefer the actual compiler
    # installation above so its version metadata is used for release validation.
    $Command = Get-Command 'ISCC.exe' -CommandType Application -ErrorAction SilentlyContinue
    if ($Command) { return $Command.Source }
}

function Get-BuildRevision {
    if ($env:SCRUPULOUS_BUILD_SHA) { return $env:SCRUPULOUS_BUILD_SHA }
    try {
        $Revision = (& git -C $Root rev-parse HEAD 2>$null | Out-String).Trim()
        if ($LASTEXITCODE -eq 0 -and $Revision) { return $Revision }
    } catch {
        # Source archives may not contain Git metadata.
    }
    return 'unknown'
}

function ConvertTo-RtfText([string] $Text) {
    $Builder = [Text.StringBuilder]::new()
    foreach ($Character in $Text.ToCharArray()) {
        $Codepoint = [int] $Character
        if ($Codepoint -eq 0x5c -or $Codepoint -eq 0x7b -or $Codepoint -eq 0x7d) {
            [void] $Builder.Append('\').Append($Character)
        } elseif ($Codepoint -gt 127) {
            $SignedCodepoint = if ($Codepoint -gt 32767) { $Codepoint - 65536 } else { $Codepoint }
            [void] $Builder.Append("\u$SignedCodepoint?")
        } else {
            [void] $Builder.Append($Character)
        }
    }
    return $Builder.ToString()
}

$Version = Get-WorkspaceVersion
if ($Version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?(\+[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$') {
    throw "Expected a Cargo version, got '$Version'."
}
$Revision = Get-BuildRevision
if ($Revision -cne 'unknown' -and $Revision -cnotmatch '^[0-9a-fA-F]{7,64}$') {
    throw "Expected SCRUPULOUS_BUILD_SHA to be a Git commit SHA, got '$Revision'."
}
$BuildDate = if ($env:SCRUPULOUS_BUILD_DATE) { $env:SCRUPULOUS_BUILD_DATE } else { [DateTime]::UtcNow.ToString('yyyy-MM-dd') }
if ($BuildDate -cnotmatch '^\d{4}-\d{2}-\d{2}$') { throw "Expected SCRUPULOUS_BUILD_DATE in YYYY-MM-DD format, got '$BuildDate'." }

$Iscc = if (-not $PortableOnly) { Find-InnoSetup }
if ($Iscc) {
    $InnoVersionText = (Get-Item -LiteralPath $Iscc).VersionInfo.ProductVersion
    if (-not $InnoVersionText) { $InnoVersionText = (Get-Item -LiteralPath $Iscc).VersionInfo.FileVersion }
    if ($InnoVersionText -notmatch '^(\d+\.\d+(?:\.\d+){0,2})') {
        throw "Could not determine the Inno Setup version from '$Iscc' ($InnoVersionText)."
    }
    if ([version] $Matches[1] -lt [version] '6.3') {
        throw "Inno Setup 6.3 or later is required; found $InnoVersionText at '$Iscc'."
    }
}
if ($RequireInstaller -and -not $Iscc) { throw 'Install Inno Setup 6.3 or later to create the installer.' }

$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist' }
if (-not [IO.Path]::IsPathRooted($Dist)) { $Dist = Join-Path $Root $Dist }
$Dist = [IO.Path]::GetFullPath($Dist)
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
if (-not [IO.Path]::IsPathRooted($TargetDir)) { $TargetDir = Join-Path $Root $TargetDir }
$TargetDir = [IO.Path]::GetFullPath($TargetDir)
$BinDir = Join-Path $TargetDir "$Target\release"
$PortableName = "Scrupulous-$Version-windows-$Arch-portable"
$PortableZipName = "$PortableName.zip"
$InstallerName = "Scrupulous-$Version-Setup-$Arch.exe"

New-Item -ItemType Directory -Force -Path $Dist | Out-Null
Write-Host "==> Packaging Scrupulous $Version for Windows $Arch ($Target)" -ForegroundColor Cyan
if (-not $NoBuild) {
    $FlagVariable = 'CARGO_TARGET_' + ($Target.ToUpperInvariant() -replace '-', '_') + '_RUSTFLAGS'
    $OldFlags = [Environment]::GetEnvironmentVariable($FlagVariable, 'Process')
    $NewFlags = if ($OldFlags -match 'target-feature=\+crt-static') { $OldFlags } elseif ($OldFlags) { "$OldFlags -C target-feature=+crt-static" } else { '-C target-feature=+crt-static' }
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
    if ((Get-Item -LiteralPath $Path).Length -le 0) { throw "Release binary is empty: $Path." }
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

$PackageInputs = @('README.md', 'LICENSE-MIT', 'LICENSE-APACHE', 'assets/app-icon/scrupulous.ico')
foreach ($Input in $PackageInputs) {
    $Path = Join-Path $Root $Input
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Required packaging input is missing: $Path" }
}

$Work = Join-Path $Dist ('.windows-package-' + [guid]::NewGuid().ToString('N'))
$Stage = Join-Path $Work 'stage'
New-Item -ItemType Directory -Path $Stage -Force | Out-Null
try {
    Copy-Item -LiteralPath (Join-Path $BinDir 'Scrupulous.exe') -Destination (Join-Path $Stage 'scrupulous-studio.exe')
    Copy-Item -LiteralPath (Join-Path $BinDir 'scrupulous-studio-cli.exe') -Destination $Stage
    foreach ($File in $PackageInputs) {
        Copy-Item -LiteralPath (Join-Path $Root $File) -Destination $Stage
    }
    $BuildInfo = @"
Scrupulous $Version
Platform: Windows
Architecture: $Arch
Source commit: $Revision
Build date (UTC): $BuildDate
"@
    [IO.File]::WriteAllText((Join-Path $Stage 'BUILD-INFO.txt'), $BuildInfo.Trim() + "`r`n", [Text.UTF8Encoding]::new($false))

    $Signer = Join-Path $PSScriptRoot 'windows/sign.ps1'
    $BinaryPaths = @((Join-Path $Stage 'scrupulous-studio.exe'), (Join-Path $Stage 'scrupulous-studio-cli.exe'))
    $SigningArguments = @()
    if ($RequireSigning) { $SigningArguments += '-RequireSigning' }
    $SigningArguments += $BinaryPaths
    Write-Host '==> Signing staged Windows binaries when credentials are configured' -ForegroundColor Cyan
    & $Signer @SigningArguments

    $HostArchitecture = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
    $CanRunCli = switch ($HostArchitecture) {
        'x86' { $Arch -eq 'x86' }
        'x64' { $Arch -ne 'arm64' }
        'arm64' { $true }
        default { $false }
    }
    $CliPath = Join-Path $Stage 'scrupulous-studio-cli.exe'
    if ($CanRunCli) {
        Write-Host '==> Checking the packaged CLI version' -ForegroundColor Cyan
        $CliOutput = (& $CliPath --version 2>&1 | Out-String).Trim()
        $CliExitCode = $LASTEXITCODE
        if ($CliExitCode -ne 0 -or $CliOutput -cne "Scrupulous $Version") {
            throw "CLI smoke check failed (exit $CliExitCode): $CliOutput"
        }
        Write-Host "    CLI reports Scrupulous $Version." -ForegroundColor Green
    } else {
        Write-Warning "Skipping the CLI smoke check: Windows $HostArchitecture cannot run the $Arch binary."
    }

    $PortableZip = Join-Path $Work $PortableZipName
    Compress-Archive -Path (Join-Path $Stage '*') -DestinationPath $PortableZip -CompressionLevel Optimal
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $Archive = [IO.Compression.ZipFile]::OpenRead($PortableZip)
    try {
        $Entries = @($Archive.Entries | ForEach-Object { $_.FullName })
        foreach ($RequiredEntry in @('scrupulous-studio.exe', 'scrupulous-studio-cli.exe', 'README.md', 'LICENSE-MIT', 'LICENSE-APACHE', 'BUILD-INFO.txt', 'scrupulous.ico')) {
            if ($RequiredEntry -notin $Entries) { throw "Portable ZIP is missing required file '$RequiredEntry'." }
        }
    } finally {
        $Archive.Dispose()
    }

    $ArtifactSources = @($PortableZip)
    if ($Iscc) {
        $Installer = Join-Path $Work $InstallerName
        $IssScript = Join-Path $PSScriptRoot 'windows-installer.iss'
        $LicenseRtf = Join-Path $Work 'LICENSES.rtf'
        $Paragraphs = [Collections.Generic.List[string]]::new()
        $Paragraphs.Add('\b Scrupulous\b0')
        $Paragraphs.Add((ConvertTo-RtfText 'Scrupulous is dual-licensed under the MIT License or the Apache License, Version 2.0, at your option. The texts of both licenses follow.'))
        foreach ($LicenseFile in @('LICENSE-MIT', 'LICENSE-APACHE')) {
            $IsTitle = $true
            foreach ($Paragraph in ((Get-Content -Raw (Join-Path $Root $LicenseFile)) -split '\r?\n\s*\r?\n')) {
                $Joined = (($Paragraph -split '\r?\n') | ForEach-Object { $_.Trim() } | Where-Object { $_ }) -join ' '
                if (-not $Joined) { continue }
                $Text = ConvertTo-RtfText $Joined
                $Paragraphs.Add($(if ($IsTitle) { "\b $Text\b0" } else { $Text }))
                $IsTitle = $false
            }
        }
        $Rtf = '{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fswiss\fcharset0 Tahoma;}}\viewkind4\uc1\pard\sa120\f0\fs16 ' +
            ($Paragraphs -join "\par`r`n") + "\par`r`n}`r`n"
        [IO.File]::WriteAllText($LicenseRtf, $Rtf, [Text.Encoding]::ASCII)

        Invoke-Native 'Compiling the Inno Setup installer' {
            & $Iscc "/DMyAppVersion=$Version" "/DMyAppArch=$Arch" "/DMyAppStage=$Stage" "/DMyAppLicense=$LicenseRtf" "/DMyAppOutputDir=$Work" $IssScript
        }
        if (-not (Test-Path -LiteralPath $Installer -PathType Leaf) -or (Get-Item -LiteralPath $Installer).Length -le 0) {
            throw "Inno Setup did not create the expected installer: $Installer"
        }
        $SigningArguments = @()
        if ($RequireSigning) { $SigningArguments += '-RequireSigning' }
        $SigningArguments += $Installer
        Write-Host '==> Signing the installer when credentials are configured' -ForegroundColor Cyan
        & $Signer @SigningArguments
        $ArtifactSources += $Installer
    } elseif (-not $PortableOnly) {
        Write-Warning 'Inno Setup was not found; created the portable ZIP only.'
    }

    foreach ($Source in $ArtifactSources) {
        $DestinationName = if ([IO.Path]::GetExtension($Source) -eq '.zip') { $PortableZipName } else { $InstallerName }
        $Destination = Join-Path $Dist $DestinationName
        Move-Item -LiteralPath $Source -Destination $Destination -Force
        $Hash = (Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash.ToLowerInvariant()
        Write-Host "    $DestinationName  SHA256 $Hash" -ForegroundColor Green
    }
} finally {
    Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host '==> Windows packaging complete.' -ForegroundColor Green
