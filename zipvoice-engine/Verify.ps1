# No audio playback. New WAV files, when requested, go into build/verify.
[CmdletBinding()]
param(
    [string]$Bundle=(Join-Path $PSScriptRoot '../ZipVoice'),
    [switch]$Synthesize
)
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath($Bundle)
$exe=Join-Path $root 'ZipVoice.exe'
if(!(Test-Path -LiteralPath $exe)){throw "Missing $exe"}
foreach($line in Get-Content -LiteralPath (Join-Path $PSScriptRoot 'checksums.txt')) {
    $digest,$name=$line -split '  '
    if((Get-FileHash -LiteralPath (Join-Path $root $name)).Hash -ne $digest) {throw "Check failed for $name"}
}
function Read-WaveDuration([string]$Path) {
    $b=[IO.File]::ReadAllBytes($Path)
    if ($b.Length -lt 4844 -or [Text.Encoding]::ASCII.GetString($b,0,4) -ne 'RIFF' -or
        [Text.Encoding]::ASCII.GetString($b,8,8) -ne 'WAVEfmt ' -or
        [BitConverter]::ToUInt16($b,20) -ne 1 -or
        [BitConverter]::ToUInt16($b,22) -ne 1 -or
        [BitConverter]::ToUInt32($b,24) -ne 24000 -or
        [BitConverter]::ToUInt16($b,34) -ne 16 -or
        [Text.Encoding]::ASCII.GetString($b,36,4) -ne 'data' -or
        [BitConverter]::ToUInt32($b,40) -ne $b.Length-44) {throw "Invalid speech file $Path"}
    $peak=0
    for($i=44;$i -lt $b.Length;$i+=16) {
        $peak=[Math]::Max($peak,[Math]::Abs([int][BitConverter]::ToInt16($b,$i)))
    }
    if($peak -lt 1024 -or $peak -ge 32767) {throw "Unexpected speech peak for $Path"}
    return ($b.Length-44)/48000
}
foreach($file in Get-ChildItem -Path (Join-Path $root 'References/*.wav')) {
    $null=Read-WaveDuration $file.FullName
}
$OutputEncoding=[Text.UTF8Encoding]::new($false)
$invalid=@('bad-json','{}','{"voice":"m1","text":"No relative path","path":"test.wav"}')
$results=@($invalid | & $exe)
if ($LASTEXITCODE -or $results.Count -ne $invalid.Count){throw 'Missing validation replies'}
foreach ($line in $results) {
    $result=$line|ConvertFrom-Json
    if($result.ok -ne $false -or !$result.error){throw "Unrecognized error response $line"}
}
Write-Host 'Runtime hashes, reference files and JSON rejection verified.'
if(!$Synthesize) {return}
$folder=(New-Item -Path (Join-Path $PSScriptRoot 'build/verify/中文路径') -ItemType Directory -Force).FullName
$base='还剩三分钟！现在就上传材料，确认提交！'
$cases=@(
    @{id='short';voice='m1';text='时间到了！';speed=1.0},
    @{id='digits';voice='m1';text='只剩10分钟！现在就要上传材料！';speed=1.0},
    @{id='enDigits';voice='enm';text='You only have 10 minutes left!';speed=1.0},
    @{id='slow';voice='m1';text=$base;speed=0.8},
    @{id='normal';voice='m1';text=$base;speed=1.0},
    @{id='fast';voice='m1';text=$base;speed=1.25},
    @{id='f1';voice='f1';text='小林，只剩十分钟！别再等了，马上检查附件！';speed=1.0},
    @{id='enf';voice='enf';text='Hurry! There are only three minutes left! Upload the report now!';speed=1.0},
    @{id='long';voice='m1';text='小林你负责的申请材料距离截止只剩三分钟请立刻打开报名系统核对身份证明检查预算表和时间安排上传完整文件然后仔细核对页面上的提交结果并马上通知负责人！';speed=1.0}
)
$requests=foreach($case in $cases) {
    $case.path=Join-Path $folder "$($case.id).part.wav"
    $case |ConvertTo-Json -Compress
}
$answers=@($requests | & $exe)
if ($LASTEXITCODE -or $answers.Count -ne $cases.Count){throw 'Missing synthesis replies'}
$duration=@{}
for($i=0;$i -lt $cases.Count;$i++) {
    $case=$cases[$i]
    if(($answers[$i]|ConvertFrom-Json).ok -ne $true){throw $answers[$i]}
    $duration[$case.id]=Read-WaveDuration $case.path
    Write-Host $case.id $duration[$case.id] 's'
}
if ($duration.slow -le $duration.normal -or $duration.fast -ge $duration.normal -or
    $duration.fast -lt 2 -or $duration.long -lt 10){throw 'Check speech speed or truncation'}
