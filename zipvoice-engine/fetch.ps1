# Fetch the non-commercial ZipVoice model, extract only TTS data, and verify
# every DLL/model/reference before it is used. No Python installation is needed.
param([string]$Destination=(Join-Path $PSScriptRoot '../ZipVoice'))
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath($Destination)
$cache=Join-Path $PSScriptRoot 'build/downloads'
$base='https://github.com/k2-fsa/sherpa-onnx/releases/download'
$pack='sherpa-onnx-zipvoice-distill-int8-zh-en-emilia'
$runtime='https://files.pythonhosted.org/packages/17/1c/c257f40d17c228c627961f7d65fbb2aa4397c7393cb6779b99eeb32f9947/sherpa_onnx_core-2.0.4-py3-none-win_amd64.whl'
foreach ($dir in @($root,$cache,(Join-Path $root 'References'),(Join-Path $root 'Licenses'))) {
    New-Item -ItemType Directory -Path $dir -Force |Out-Null
}
$hashes=@{}
foreach ($line in Get-Content -LiteralPath (Join-Path $PSScriptRoot 'checksums.txt')) {
    if ($line -notmatch '^([A-F0-9]{64})  ((References/)?[A-Za-z0-9_.-]+)$') {throw "Bad digest entry $line"}
    $hashes[$Matches[2]]=$Matches[1]
}
function Get-VerifiedFile([string]$Url,[string]$File,[string]$Expected) {
    if (!(Test-Path -LiteralPath $File)) {
        curl.exe --fail --silent --show-error --location --retry 3 $Url -o "$File.partial"
        if ($LASTEXITCODE) {throw "Failed downloading $Url"}
        if ((Get-FileHash -LiteralPath "$File.partial").Hash -ne $Expected) {throw "Checksum mismatch for $Url"}
        Move-Item -LiteralPath "$File.partial" -Destination $File
    }
    if ((Get-FileHash -LiteralPath $File).Hash -ne $Expected) {throw "Checksum mismatch for $File"}
}
$acoustic=@('encoder.int8.onnx','decoder.int8.onnx','tokens.txt','lexicon.txt')
if ($acoustic | Where-Object {!(Test-Path -LiteralPath (Join-Path $root $_))}) {
    $archive=Join-Path $cache 'model.tar.bz2'
    Get-VerifiedFile "$base/tts-models/$pack.tar.bz2" $archive '77219C8B40F4EE8D73A7F902305FF6C1128EF9B54461C41B4CA6ED890B6C2803'
    tar -xjf $archive -C $cache --strip-components=1 "$pack/encoder.int8.onnx" "$pack/decoder.int8.onnx" "$pack/tokens.txt" "$pack/lexicon.txt"
    if ($LASTEXITCODE) {throw 'Could not extract speech model.'}
}
$dlls=@('sherpa-onnx-c-api.dll','onnxruntime.dll')
if ($dlls | Where-Object {!(Test-Path -LiteralPath (Join-Path $root $_))}) {
    $archive=Join-Path $cache 'engine.whl'
    Get-VerifiedFile $runtime $archive 'C4AE7A06BEDC35B52F1278C2DBDDD5D33758AE0573A11357BCF87577C8502574'
    tar -xf $archive -C $cache --strip-components=2 'sherpa_onnx/lib/sherpa-onnx-c-api.dll' 'sherpa_onnx/lib/onnxruntime.dll'
    if ($LASTEXITCODE) {throw 'Could not extract the Windows DLLs.'}
}
Get-VerifiedFile "$base/vocoder-models/vocos_24khz.onnx" (Join-Path $root 'vocos_24khz.onnx') $hashes['vocos_24khz.onnx']
Get-VerifiedFile "$base/tts-models/lexicon-en-us.txt" (Join-Path $root 'lexicon-en-us.txt') $hashes['lexicon-en-us.txt']
foreach($file in $hashes.Keys) {
    $out=Join-Path $root $file
    if (!(Test-Path -LiteralPath $out)) {
        $from=if($file.StartsWith('References/')) {Join-Path $PSScriptRoot "assets/$file"} else {Join-Path $cache $file}
        if ((Get-FileHash -LiteralPath $from).Hash -ne $hashes[$file]) {throw "Hash error for $file"}
        Copy-Item -LiteralPath $from -Destination $out
    }
    if ((Get-FileHash -LiteralPath $out).Hash -ne $hashes[$file]) {throw "Unexpected $file, restore the original asset."}
}
Copy-Item -Path (Join-Path $PSScriptRoot 'assets/Licenses/*') -Destination (Join-Path $root 'Licenses') -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'assets/来源与许可.md') -Destination $root -Force
