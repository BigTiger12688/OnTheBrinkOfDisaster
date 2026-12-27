#requires -Version 7.0
param([switch]$SkipInstall,[switch]$RebuildVoice,[switch]$PublicBuild)
$ErrorActionPreference='Stop'
$oldFlags=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $PSScriptRoot
try {
 if ($PublicBuild) {
   # Keep local source and registry directories out of Rust panic messages.
   $flags = @()
   if ($oldFlags) { $flags += $oldFlags }
   elseif ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS.Trim() -split '\s+' }
   $flags += "--remap-path-prefix=$PSScriptRoot=/app"
   if ($env:CARGO_HOME) { $flags += "--remap-path-prefix=$env:CARGO_HOME=/cargo" }
   if ($env:USERPROFILE) { $flags += "--remap-path-prefix=$env:USERPROFILE=/home/builder" }
   $env:CARGO_ENCODED_RUSTFLAGS=$flags -join [char]31
 }
 if ($RebuildVoice -or !(Test-Path -LiteralPath 'ZipVoice/ZipVoice.exe')) {
    & ./zipvoice-engine/Build.ps1
 }
 $names = 'm1','m1-hour','m1-day','m1-due','m1-test','f1','f1-hour','f1-day','f1-due','f1-test','enm','enm-test','enf','enf-test'
 $missing = @($names | Where-Object { !(Test-Path -LiteralPath "ZipVoice/Samples/$_.wav") })
 if ($missing.Count) { & ./zipvoice-engine/Samples.ps1 -Only $missing }
 foreach ($line in Get-Content -LiteralPath 'zipvoice-engine/checksums.txt') {
   $hash,$path=$line -split '  ',2
   if ((Get-FileHash -LiteralPath (Join-Path 'ZipVoice' $path)).Hash -ne $hash) { throw "请重新构建语音包。$path" }
 }
 if(-not $SkipInstall){npm ci; if($LASTEXITCODE){throw 'npm ci failed'}}
 npm test
 if($LASTEXITCODE){throw 'Frontend tests failed'}
 npm run build
 if($LASTEXITCODE){throw 'Frontend build failed'}
 cargo test --release --locked --manifest-path src-tauri/Cargo.toml
 if($LASTEXITCODE){throw 'Tests failed'}
 cargo build --release --locked --manifest-path src-tauri/Cargo.toml
 if($LASTEXITCODE){throw 'Rust build failed'}
 $out=Join-Path $PSScriptRoot 'release/迫在眉睫'
 New-Item -ItemType Directory -Force -Path $out | Out-Null
 Copy-Item -LiteralPath 'src-tauri/target/release/on-the-brink-of-disaster.exe' -Destination (Join-Path $out '迫在眉睫.exe') -Force
 # Keep the full voice pack in the portable folder. NTFS hard links avoid
 # storing duplicate model data on the build volume.
 $source=(Resolve-Path 'ZipVoice').Path
 foreach ($item in Get-ChildItem -LiteralPath $source -File -Recurse) {
   $target=Join-Path $out (Join-Path 'ZipVoice' ([IO.Path]::GetRelativePath($source,$item.FullName)))
   New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
   if (Test-Path -LiteralPath $target) {
     if ((Get-FileHash -LiteralPath $target).Hash -eq (Get-FileHash -LiteralPath $item.FullName).Hash) {continue}
     Copy-Item -LiteralPath $item.FullName -Destination $target -Force
   } else {
     try {New-Item -ItemType HardLink -Path $target -Target $item.FullName -ErrorAction Stop | Out-Null}
     catch {Copy-Item -LiteralPath $item.FullName -Destination $target}
   }
 }
 Copy-Item -LiteralPath '使用说明.md' -Destination $out -Force
 Copy-Item -LiteralPath 'THIRD_PARTY_NOTICES.md' -Destination $out -Force
 $licenses=Join-Path $out 'docs/licenses'
 New-Item -ItemType Directory -Path $licenses -Force | Out-Null
 Copy-Item -LiteralPath 'docs/licenses/dependencies.txt' -Destination $licenses -Force
 Write-Output $out
} finally {
 if ($PublicBuild) { $env:CARGO_ENCODED_RUSTFLAGS=$oldFlags }
 Pop-Location
}
