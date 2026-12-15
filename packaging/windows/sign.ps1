<#
.SYNOPSIS
  Authenticode-sign Windows release files with signtool.
.DESCRIPTION
  Uses WINDOWS_CERTIFICATE (base64 PFX) when configured, otherwise Azure Trusted
  Signing when all AZURE_* credentials are present. With no credentials, files
  remain unsigned and a warning is emitted. Pass -RequireSigning to make missing
  credentials an error. WINDOWS_TIMESTAMP_URL and SIGNTOOL can override defaults.
.EXAMPLE
  pwsh packaging/windows/sign.ps1 dist/Scrupulous-Setup-x64.exe
#>
[CmdletBinding()]
param(
    [switch] $RequireSigning,
    [Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)]
    [string[]] $Files
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Write-SigningWarning([string] $Message) {
    if ($env:GITHUB_ACTIONS) { Write-Output "::warning::$Message" } else { Write-Warning $Message }
}

function Find-SignTool {
    if ($env:SIGNTOOL) {
        if (-not (Test-Path -LiteralPath $env:SIGNTOOL -PathType Leaf)) {
            throw "SIGNTOOL does not point to an existing file: $env:SIGNTOOL"
        }
        return $env:SIGNTOOL
    }
    $OnPath = Get-Command 'signtool.exe' -CommandType Application -ErrorAction SilentlyContinue
    if ($OnPath) { return $OnPath.Source }

    $KitsRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
    if (-not (Test-Path -LiteralPath $KitsRoot -PathType Container)) {
        $KitsRoot = Join-Path $env:ProgramFiles 'Windows Kits/10/bin'
    }
    $Found = Get-ChildItem -LiteralPath $KitsRoot -Recurse -Filter 'signtool.exe' -File -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '[\\/]x64[\\/]signtool\.exe$' } |
        Sort-Object FullName -Descending |
        Select-Object -First 1
    if (-not $Found) { throw 'signtool.exe was not found. Install the Windows SDK or set SIGNTOOL.' }
    return $Found.FullName
}

function Invoke-SignTool([string[]] $Arguments) {
    & $script:SignTool @Arguments
    if ($LASTEXITCODE -ne 0) { throw "signtool $($Arguments[0]) failed with exit code $LASTEXITCODE." }
}

if (-not $Files -or $Files.Count -eq 0) { throw 'Provide at least one file to sign.' }
$Files = @($Files | ForEach-Object { (Resolve-Path -LiteralPath $_).Path })

$AzureVariables = @(
    'AZURE_TENANT_ID',
    'AZURE_CLIENT_ID',
    'AZURE_CLIENT_SECRET',
    'AZURE_SIGNING_ENDPOINT',
    'AZURE_SIGNING_ACCOUNT',
    'AZURE_CERT_PROFILE'
)
$HaveCertificate = [bool] $env:WINDOWS_CERTIFICATE
$AzureConfiguredCount = @($AzureVariables | Where-Object { [Environment]::GetEnvironmentVariable($_) }).Count
$HaveAzure = $AzureConfiguredCount -eq $AzureVariables.Count
$AnyAzureConfigured = $AzureConfiguredCount -gt 0

if (-not $HaveCertificate -and -not $HaveAzure) {
    if ($RequireSigning) { throw 'Signing was required, but WINDOWS_CERTIFICATE or all six AZURE_* signing variables are missing.' }
    if ($AnyAzureConfigured) { throw 'Azure Trusted Signing is only partially configured; set all six AZURE_* signing variables.' }
    if ($env:WINDOWS_CERTIFICATE_PASSWORD) { throw 'WINDOWS_CERTIFICATE_PASSWORD is set without WINDOWS_CERTIFICATE.' }
    Write-SigningWarning "Windows signing credentials are not configured; leaving files unsigned: $($Files -join ', ')"
    return
}
if (-not $HaveCertificate -and $AnyAzureConfigured -and -not $HaveAzure) {
    throw 'Azure Trusted Signing is only partially configured; set all six AZURE_* signing variables.'
}

$script:SignTool = Find-SignTool
$CommonArguments = @('sign', '/v', '/fd', 'SHA256', '/td', 'SHA256', '/d', 'Scrupulous', '/du', 'https://github.com/anthonyhuben/ScrupulousStudio')
$TemporaryDirectory = Join-Path ([IO.Path]::GetTempPath()) "scrupulous-sign-$([guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $TemporaryDirectory | Out-Null
try {
    if ($HaveCertificate) {
        Write-Output "Signing with WINDOWS_CERTIFICATE: $($Files -join ', ')"
        try {
            $CertificateBytes = [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE)
        } catch {
            throw 'WINDOWS_CERTIFICATE must contain a base64-encoded PFX file.'
        }
        $CertificatePath = Join-Path $TemporaryDirectory 'certificate.pfx'
        [IO.File]::WriteAllBytes($CertificatePath, $CertificateBytes)
        $TimestampUrl = if ($env:WINDOWS_TIMESTAMP_URL) { $env:WINDOWS_TIMESTAMP_URL } else { 'http://timestamp.digicert.com' }
        $SignArguments = $CommonArguments + @('/tr', $TimestampUrl, '/f', $CertificatePath)
        if ($env:WINDOWS_CERTIFICATE_PASSWORD) { $SignArguments += @('/p', $env:WINDOWS_CERTIFICATE_PASSWORD) }
        Invoke-SignTool ($SignArguments + $Files)
    } else {
        Write-Output "Signing with Azure Trusted Signing ($env:AZURE_SIGNING_ACCOUNT / $env:AZURE_CERT_PROFILE): $($Files -join ', ')"
        $TrustedSigningVersion = '1.0.95'
        $TrustedSigningSha256 = '3bfcf1e0a3cb42af1692f0a8ed45c15de070c2de86f28a59b2795d904d8a920f'
        $PackagePath = Join-Path $TemporaryDirectory 'trusted-signing-client.nupkg'
        $PackageUri = "https://api.nuget.org/v3-flatcontainer/microsoft.trusted.signing.client/$TrustedSigningVersion/microsoft.trusted.signing.client.$TrustedSigningVersion.nupkg"
        Invoke-WebRequest -Uri $PackageUri -OutFile $PackagePath
        $ActualHash = (Get-FileHash -LiteralPath $PackagePath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($ActualHash -cne $TrustedSigningSha256) {
            throw "Microsoft.Trusted.Signing.Client $TrustedSigningVersion checksum mismatch."
        }
        $ClientDirectory = Join-Path $TemporaryDirectory 'client'
        Expand-Archive -LiteralPath $PackagePath -DestinationPath $ClientDirectory -Force
        $Dlib = Get-ChildItem -LiteralPath $ClientDirectory -Recurse -Filter 'Azure.CodeSigning.Dlib.dll' -File |
            Where-Object { $_.FullName -match '[\\/]x64[\\/]' } |
            Select-Object -First 1
        if (-not $Dlib) { throw 'Azure.CodeSigning.Dlib.dll was not found in Microsoft.Trusted.Signing.Client.' }

        $MetadataPath = Join-Path $TemporaryDirectory 'metadata.json'
        $Metadata = @{
            Endpoint = $env:AZURE_SIGNING_ENDPOINT
            CodeSigningAccountName = $env:AZURE_SIGNING_ACCOUNT
            CertificateProfileName = $env:AZURE_CERT_PROFILE
        } | ConvertTo-Json
        [IO.File]::WriteAllText($MetadataPath, $Metadata, [Text.UTF8Encoding]::new($false))
        $TimestampUrl = if ($env:WINDOWS_TIMESTAMP_URL) { $env:WINDOWS_TIMESTAMP_URL } else { 'http://timestamp.acs.microsoft.com' }
        $TrustedArguments = $CommonArguments + @('/tr', $TimestampUrl, '/dlib', $Dlib.FullName, '/dmdf', $MetadataPath) + $Files
        Invoke-SignTool $TrustedArguments
    }
    Invoke-SignTool (@('verify', '/pa', '/v') + $Files)
} finally {
    Remove-Item -LiteralPath $TemporaryDirectory -Recurse -Force -ErrorAction SilentlyContinue
}
