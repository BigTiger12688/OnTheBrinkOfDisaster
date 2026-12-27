[CmdletBinding()]
param(
    [string]$Generator='Visual Studio 18 2026',
    [string]$Destination=(Join-Path $PSScriptRoot '../ZipVoice')
)
$ErrorActionPreference='Stop'
$out=[IO.Path]::GetFullPath($Destination)
Push-Location -LiteralPath $PSScriptRoot
try {
    & "$PSScriptRoot/fetch.ps1" -Destination $out
    cmake -G $Generator -A x64 -S . -B build
    if ($LASTEXITCODE) {throw 'CMake configuration failed'}
    cmake --build build --config Release -j 4
    if ($LASTEXITCODE) {throw 'ZipVoice.exe failed to compile'}
    Copy-Item -LiteralPath 'build/Release/ZipVoice.exe' -Destination $out -Force
    Write-Host "Ready: $out"
} finally { Pop-Location }
