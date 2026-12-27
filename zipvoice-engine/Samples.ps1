param(
  [string[]]$Only,
  [string]$OutputDirectory = (Join-Path $PSScriptRoot '../ZipVoice/Samples')
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../ZipVoice')).Path
$dest = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)).FullName
$zh = [ordered]@{
  '' = '还剩三分钟！现在就上传材料，确认提交！'
  '-test' = '小林，只剩十分钟！别再等了，马上检查附件！'
  '-day' = '小林，明天就要提交申请材料。今天先检查附件，别拖到最后。'
  '-hour' = '小林，只剩一小时！马上检查附件。完成后记得打开报名系统。'
  '-due' = '时间到了！提交申请材料已经截止，马上确认报名系统里的提交结果！'
}
$en = [ordered]@{
  '' = 'Three minutes left! Upload the files and confirm now!'
  '-test' = 'Alex, ten minutes left! Check the attachments now!'
}

# ZipVoice.cpp writes a canonical 44-byte WAV header. Validate each part before
# copying its data and the final file before publishing it.
function Read-SampleWave([string]$Path) {
  $b = [IO.File]::ReadAllBytes($Path)
  if ($b.Length -lt 4844 -or $b.Length % 2 -ne 0 -or
      [Text.Encoding]::ASCII.GetString($b,0,4) -ne 'RIFF' -or
      [BitConverter]::ToUInt32($b,4) -ne $b.Length-8 -or
      [Text.Encoding]::ASCII.GetString($b,8,8) -ne 'WAVEfmt ' -or
      [BitConverter]::ToUInt32($b,16) -ne 16 -or
      [BitConverter]::ToUInt16($b,20) -ne 1 -or
      [BitConverter]::ToUInt16($b,22) -ne 1 -or
      [BitConverter]::ToUInt32($b,24) -ne 24000 -or
      [BitConverter]::ToUInt32($b,28) -ne 48000 -or
      [BitConverter]::ToUInt16($b,32) -ne 2 -or
      [BitConverter]::ToUInt16($b,34) -ne 16 -or
      [Text.Encoding]::ASCII.GetString($b,36,4) -ne 'data' -or
      [BitConverter]::ToUInt32($b,40) -ne $b.Length-44) {
    throw "Invalid mono 24 kHz 16-bit PCM file $Path"
  }
  for ($i=44; $i -lt $b.Length; $i+=2) {
    if ([Math]::Abs([int][BitConverter]::ToInt16($b,$i)) -ge 256) { return ,$b }
  }
  throw "Silent sample $Path"
}

function Request-Speech([string]$VoiceId, [string]$Line, [string]$Path) {
  $clean = ($Line -creplace '[^A-Za-z\u3400-\u4DBF\u4E00-\u9FFF ]',' ' -replace ' +',' ').Trim()
  if (!$clean) { throw "Empty speech segment in $Path" }
  $job = @{voice=$VoiceId; text=$clean; path=$Path; speed=1.0}
  $proc.StandardInput.WriteLine(($job | ConvertTo-Json -Compress))
  $response = $proc.StandardOutput.ReadLine()
  if (!$response) { throw "ZipVoice exited during $Path" }
  $status = $response | ConvertFrom-Json
  if (!$status.ok) { throw "Failed $Path -> $($status.error)" }
}

function Set-EdgeFades([byte[]]$Wave) {
  # 4 ms at 24 kHz. Both outermost samples are zero, both inner ones full scale.
  $count = 96
  for ($i=0; $i -lt $count; $i++) {
    foreach ($p in (44+2*$i), ($Wave.Length-2-2*$i)) {
      $v = [BitConverter]::ToInt16($Wave,$p)
      $scaled = [int16][Math]::Round($v*$i/($count-1))
      [BitConverter]::GetBytes($scaled).CopyTo($Wave,$p)
    }
  }
}

function New-ReminderWave([string]$VoiceId, [string]$Text, [string]$Path) {
  $track = [IO.MemoryStream]::new()
  try {
    $gap = 0
    $count = 0
    foreach ($part in [regex]::Split($Text,'([,，。.!！?？]+)')) {
      if ($part -match '[。.!！?？]') { $gap = 350; continue }
      if ($part -match '[，,]') { $gap = [Math]::Max(150,$gap); continue }
      if ($part -cnotmatch '[A-Za-z\u3400-\u4DBF\u4E00-\u9FFF]') { continue }
      $partPath = "$Path.$count.wav"
      Request-Speech $VoiceId $part $partPath
      $wave = Read-SampleWave $partPath
      Set-EdgeFades $wave
      if ($count -eq 0) {
        $track.Write($wave,0,44)
      } elseif ($gap) {
        # Only insert silence when there is actually another spoken segment.
        $zeros = [byte[]]::new(48*$gap)
        $track.Write($zeros,0,$zeros.Length)
      }
      $track.Write($wave,44,$wave.Length-44)
      $gap = 0
      $count++
    }
    if (!$count) { throw "No speech segments in $Text" }
    $wav = $track.ToArray()
    [BitConverter]::GetBytes([uint32]($wav.Length-8)).CopyTo($wav,4)
    [BitConverter]::GetBytes([uint32]($wav.Length-44)).CopyTo($wav,40)
    [IO.File]::WriteAllBytes($Path,$wav)
    Write-Verbose "$count segments in $Path"
  } finally {
    $track.Dispose()
  }
}

$start = [Diagnostics.ProcessStartInfo]::new((Join-Path $root 'ZipVoice.exe'))
$start.WorkingDirectory = $root
$start.CreateNoWindow = $true
$start.UseShellExecute = $false
$start.RedirectStandardInput = $start.RedirectStandardOutput = $true
$start.StandardInputEncoding = $start.StandardOutputEncoding = [Text.UTF8Encoding]::new($false)
$work = [IO.Directory]::CreateDirectory((Join-Path $dest ('.samples-' + [guid]::NewGuid().ToString('N')))).FullName
$ready = [Collections.Generic.List[string]]::new()
$proc = $null
try {
  $proc = [Diagnostics.Process]::Start($start)
  foreach ($voice in 'm1','enm','f1','enf') {
    $scripts = if ($voice.StartsWith('en')) { $en } else { $zh }
    foreach ($suffix in $scripts.Keys) {
      $name = "$voice$suffix"
      if ($Only -and $name -notin $Only) { continue }
      $wav = Join-Path $work "$name.wav"
      if ($suffix) {
        New-ReminderWave $voice $scripts[$suffix] $wav
      } else {
        # Fixed demos ship with the source. Do not depend on a developer's cache.
        $take = Join-Path $PSScriptRoot "assets/Samples/$voice.wav"
        Copy-Item -LiteralPath $take -Destination $wav
      }
      $bytes = Read-SampleWave $wav
      if ($bytes.Length -lt 48044) { throw "Short sample $name" }
      $ready.Add("$name.wav")
      Write-Output ("{0}: {1:n3}s" -f $name,(($bytes.Length-44)/48000))
    }
  }
  foreach ($file in $ready) {
    [IO.File]::Move((Join-Path $work $file),(Join-Path $dest $file),$true)
  }
} finally {
  if ($proc) {
    $proc.StandardInput.Close()
    $proc.WaitForExit()
    $proc.Dispose()
  }
  # Only files created in our own fresh staging directory can be removed.
  if ([IO.Path]::GetDirectoryName($work) -eq $dest -and [IO.Path]::GetFileName($work) -match '^\.samples-[0-9a-f]{32}$') {
    foreach ($part in [IO.Directory]::EnumerateFiles($work,'*.wav')) { [IO.File]::Delete($part) }
    [IO.Directory]::Delete($work)
  }
}
