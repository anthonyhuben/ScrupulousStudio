$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Destination = if ($args.Count -gt 0) { $args[0] } else { Join-Path $RepoRoot "target\debug" }
$BuildRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("scrupulous-transcription-engine-" + [guid]::NewGuid().ToString("N"))
$Source = Join-Path $BuildRoot "source"
$Build = Join-Path $BuildRoot "build"

try {
    New-Item -ItemType Directory -Force -Path $BuildRoot | Out-Null
    git clone --depth 1 https://github.com/handy-computer/transcribe.cpp.git $Source
    if ($LASTEXITCODE -ne 0) { throw "Could not clone transcribe.cpp." }
    cmake -S $Source -B $Build -DCMAKE_BUILD_TYPE=Release
    if ($LASTEXITCODE -ne 0) { throw "CMake could not configure transcribe.cpp." }
    cmake --build $Build --config Release --parallel --target transcribe-cli
    if ($LASTEXITCODE -ne 0) { throw "Could not build transcribe-cli." }

    $Engine = Get-ChildItem -Path $Build -Filter "transcribe-cli.exe" -Recurse -File | Select-Object -First 1
    if (-not $Engine) { throw "Could not find transcribe-cli.exe in the build output." }
    New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    Copy-Item $Engine.FullName (Join-Path $Destination "transcribe-cli.exe") -Force
    if (Test-Path (Join-Path $Source "LICENSE")) {
        Copy-Item (Join-Path $Source "LICENSE") (Join-Path $Destination "transcribe.cpp-LICENSE") -Force
    }
    if (Test-Path (Join-Path $Source "THIRD-PARTY-LICENSES.md")) {
        Copy-Item (Join-Path $Source "THIRD-PARTY-LICENSES.md") (Join-Path $Destination "transcribe.cpp-THIRD-PARTY-LICENSES.md") -Force
    }
    Write-Host "Transcription engine installed at $(Join-Path $Destination 'transcribe-cli.exe')"
}
finally {
    if (Test-Path $BuildRoot) { Remove-Item $BuildRoot -Recurse -Force }
}
