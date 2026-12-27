#requires -Version 7.0
# Generate from installed dependencies only. No package installation or network use.
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Push-Location -LiteralPath $root
try {
    $target='x86_64-pc-windows-msvc'
    $cargo=cargo metadata --locked --offline --filter-platform $target --format-version 1 --manifest-path src-tauri/Cargo.toml
    if($LASTEXITCODE){throw 'Offline cargo metadata failed. Check the local Windows dependency cache.'}
    $meta=($cargo -join [Environment]::NewLine)|ConvertFrom-Json -Depth 100 -AsHashtable
    $lock=Get-Content -LiteralPath package-lock.json -Raw |ConvertFrom-Json -AsHashtable
    $direct=($meta.resolve.nodes|Where-Object { $_.id -eq $meta.resolve.root }).deps
    $packages=[Collections.Generic.List[object]]::new()
    $seen=@{}
    foreach($key in $lock.packages.Keys) {
        $p=$lock.packages[$key]
        if(!$key -or $p.dev){continue}
        $local=Get-Content -LiteralPath (Join-Path $key 'package.json') -Raw|ConvertFrom-Json -AsHashtable
        if($p.version -ne $local.version){throw "Version mismatch for $key"}
        $id="$($local.name)@$($p.version)"
        if($seen.ContainsKey($id)){continue}
        $seen[$id]=$true
        $packages.Add(@{kind='npm';name=$local.name;version=$p.version;license=($local.license ?? $p.license);path=$key;
            direct=($key -eq "node_modules/$($local.name)" -and $lock.packages[''].dependencies.Contains($local.name));
            url="https://www.npmjs.com/package/$($local.name)/v/$($p.version)"})
    }
    foreach($p in $meta.packages){
        if($p.id -eq $meta.resolve.root){continue}
        $packages.Add(@{kind='Cargo';name=$p.name;version=$p.version;license=$p.license;path=(Split-Path -Parent $p.manifest_path);repo=$p.repository;
            direct=($direct.pkg -contains $p.id);url="https://crates.io/crates/$($p.name)/$($p.version)"})
    }
    $items=[Collections.Generic.List[string]]::new()
    $bodies=[Collections.Generic.List[string]]::new()
    $missing=[Collections.Generic.List[string]]::new()
    $ids=@{}
    $summary=[Collections.Generic.List[string]]::new()
    $mpl=[Collections.Generic.List[string]]::new()
    foreach($p in ($packages|Sort-Object {$_.kind},{$_.name},{$_.version})) {
        $files=@(Get-ChildItem -LiteralPath $p.path -File |Where-Object { $_.Name -match '^(LICEN[SC]E|NOTICE|COPYING|UNLICENSE|COPYRIGHT|THIRD.PARTY.NOTICE)' } |Sort-Object Name)
        $refs=foreach($f in $files) {
            $body=[IO.File]::ReadAllText($f.FullName,[Text.UTF8Encoding]::new($false,$true)).Replace("`r`n","`n").Trim()
            if(!$body){continue}
            $sum=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($body)))
            if(!$ids.ContainsKey($sum)){
                $number='L{0:D3}' -f ($bodies.Count+1)
                $ids[$sum]=$number
                $bodies.Add("===== $number =====`n`n$body")
            }
            "$($f.Name) [$($ids[$sum])]"
        }
        if(!$p.license){throw "Missing license metadata for $($p.name)"}
        $label="$($p.name) $($p.version)"
        $ref=if($refs){$refs -join ', '} else {
            $source=$p.url
            $vcs=Join-Path $p.path '.cargo_vcs_info.json'
            if($p.kind -eq 'Cargo' -and $p.repo -match '^https://github.com/' -and (Test-Path -LiteralPath $vcs)){
                $commit=(Get-Content -LiteralPath $vcs -Raw|ConvertFrom-Json).git.sha1
                if($commit -match '^[a-f0-9]{40}$'){$source="$($p.repo -replace '\.git$','')/tree/$commit"}
            }
            $missing.Add("[$label]($source)")
            'Manifest only. No separate license file in the installed package root.'
        }
        $items.Add("$($p.kind) | $label | $($p.license) | $ref`n  $($p.url)")
        if($p.direct) {
            $summary.Add("| $($p.kind) | $($p.name) | $($p.version) | $($p.license) |")
        }
        if($p.license -match 'MPL-2.0'){
            $mpl.Add("[$label](https://crates.io/api/v1/crates/$($p.name)/$($p.version)/download)")
        }
    }
    $contents=@(
      'Third-party dependencies for Windows x64'
      'The inventory includes the non-dev npm lock graph and Cargo metadata for the Windows target, including build dependencies.'
      'File names are followed by their corresponding license text identifiers. Only identical texts after newline and outer whitespace normalization are shared.'
      ''
      ($items -join "`n`n")
      ''
      ($bodies -join "`n`n")
      ''
    ) -join "`n"
    $npmCount=@($packages|Where-Object {$_.kind -eq 'npm'}).Count
    $cargoCount=$packages.Count-$npmCount
    $version=$lock.packages[''].version
    $notice=@"
# 第三方组件与许可 · Third-party notices

迫在眉睫 $version · Windows x64

本清单只记录第三方组件和素材的许可，不指定主程序的授权方式。安装包内含限非商业使用的 ZipVoice 预训练模型。请保留第三方署名及许可文件。

These notices cover third-party components and assets only. They do not assign a license to the application. The bundled ZipVoice model weights are restricted to non-commercial use.

## 本地语音 · Offline speech

- **ZipVoice Distill INT8** 使用 Emilia 数据训练的预训练权重。随附的模型卡列明 CC BY-NC，代码采用 Apache-2.0。模型、词表及中文发音词典来自 K2 团队的 sherpa-onnx 发行包。
- **sherpa-onnx 2.0.4、Vocos 24 kHz、ONNX Runtime 1.28.2、yyjson、CMUdict** 的署名和许可分别见语音目录中的 Licenses。ONNX Runtime 随附独立的第三方声明。
- **四段参考音频** 由 Qwen3-TTS 1.7B CustomVoice 的预设音色 Vivian、Uncle_Fu 和 Ryan 在本地生成。运行包不包含 Qwen3-TTS 权重。
- 源码中的说明位于 zipvoice-engine/assets/来源与许可.md，便携包中的说明位于 ZipVoice/来源与许可.md。两者的同级 Licenses 目录均包含原始模型声明和许可文件。

## 直接依赖 · Direct dependencies

| 来源 | 组件 | 版本 | 本地清单中的许可 |
| --- | --- | --- | --- |
$($summary -join "`n")

## 完整清单与许可正文 · Inventory and license texts

[依赖版本、上游来源与许可正文 · Package versions, sources and license texts](docs/licenses/dependencies.txt)

按本地锁文件和已安装包统计，清单包含 $npmCount 个去重的 npm 非开发依赖和 $cargoCount 个 Windows 目标的 Rust 依赖，后者含构建工具。相同正文共用编号。以下已安装包在包根目录没有单独的许可文件，清单保留其声明和对应版本的来源链接。

$($missing -join '、')

The packages listed above have no separate license file at the root of the installed package. The inventory records their declared licenses and versioned source links.

MPL-2.0 组件源码可按使用的版本获取。Source packages for MPL-2.0 components are available at the following links.

$($mpl -join ' · ')
"@
    foreach($s in @($contents,$notice)) {
        if($s -match '(?i)[a-z]:[\\/](?:users|desktop|workspace|program files)[\\/]' -or $s.Contains($root)){throw 'Unexpected local path in notices'}
    }
    $folder=[IO.Directory]::CreateDirectory((Join-Path $root 'docs/licenses'))
    [IO.File]::WriteAllText((Join-Path $folder.FullName 'dependencies.txt'),$contents,[Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText((Join-Path $root 'THIRD_PARTY_NOTICES.md'),$notice,[Text.UTF8Encoding]::new($false))
    Write-Output "$npmCount npm / $cargoCount Rust / $($bodies.Count) unique texts / $($missing.Count) metadata only"
} finally {Pop-Location}
