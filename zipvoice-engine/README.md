# ZipVoice 本地语音引擎

本目录是 Windows x64 语音子进程的完整源码。主程序与语音引擎通过 UTF-8 JSON 行通信。语音合成只依赖同目录中的两个 DLL、三个 ONNX 模型、字典和四段固定参考音频。运行时不需要旧语音目录、Python、.NET 或独立显卡。

[ZipVoice 预训练模型卡](https://huggingface.co/k2-fsa/ZipVoice#4-license)标注的许可是 CC BY-NC，仅限非商业使用。完整署名和来源见 [assets/来源与许可.md](assets/来源与许可.md)。

## 准备环境

使用 PowerShell 7、CMake 4.2 或更高版本和 Visual Studio 的 C++ 桌面开发工具。构建脚本默认使用 Visual Studio 2026，Visual Studio 2022 用户可为 Build.ps1 加上 -Generator 'Visual Studio 17 2022'。下载和解包使用 Windows 的 curl.exe 和 tar.exe。

## 构建和验证

关闭正在使用语音的应用，在 `zipvoice-engine` 目录依次执行以下命令。

~~~powershell
pwsh -NoProfile -File .\Build.ps1
pwsh -NoProfile -File .\Verify.ps1
~~~

Build.ps1 会向相邻的 `ZipVoice` 写入引擎、引用音频与许可。若运行资产已存在，脚本对其做 SHA-256 校验，无需下载模型。若文件缺失，fetch.ps1 下载固定校验值的发行包并只提取必要文件。sherpa-onnx-core 的 Windows 包只用作 DLL 来源。没有安装 Python 包的步骤。

## 制作离线样音

在 `zipvoice-engine` 下运行以下命令，会在相邻的 `ZipVoice/Samples` 生成 4 段音色试听和 10 段默认提醒，覆盖同名 WAV。脚本不会播放声音。模型含随机采样，多次生成可能有细微差别。

~~~powershell
pwsh -NoProfile -File .\Samples.ps1
~~~

若只需生成 10 段默认提醒，可在 PowerShell 7 中调用脚本，向 `-Only` 传入不带扩展名的文件名数组。指定 `-OutputDirectory` 后，输出到该目录，保留运行包中的旧样音。

~~~powershell
$names = 'm1-test','m1-day','m1-hour','m1-due',
         'f1-test','f1-day','f1-hour','f1-due','enm-test','enf-test'
.\Samples.ps1 -Only $names -OutputDirectory .\build\samples
~~~

四段音色试听均从 `assets/Samples/` 复制。默认提醒按标点分段，将清理后的文字逐段送入引擎，然后按默认节奏插入静音。

默认提醒包括两种普通话音色的 `-test`、`-day`、`-hour`、`-due` 和两种英语音色的 `-test`。所有提醒都会重新分段合成，发送给引擎的文本只含汉字、英文字母和空格。每段是 24 kHz、16 位单声道 PCM，首尾各用 96 个采样点做 4 毫秒线性淡入淡出。段间遇到中英文逗号插入 150 毫秒静音，遇到句号、问号或感叹号插入 350 毫秒静音，分别对应 3600 和 8400 个零值采样点。文件首尾不再添加静音。

脚本在输出目录的独立临时子目录中检查每个片段的 WAV 头、帧大小和有效语音，并检查合并后的文件。全部通过后才替换选中的样音，最后移除临时片段。

## 引擎自检

若要测试实际中英文合成和变速，执行以下命令。它不会播放音频。新文件保存在 build/verify/中文路径，便于核听。

~~~powershell
pwsh -NoProfile -File .\Verify.ps1 -Synthesize
~~~

## 接口

同一进程可以顺序接收多条请求。样例如下。

~~~json
{"voice":"m1","text":"还剩三分钟！现在就上传材料，确认提交！","speed":1.0,"path":"D:\\audio\\提醒.part.wav"}
{"ok":true}
~~~

失败返回 ok 为 false 的对象和 error 信息。输入使用不带 BOM 的 UTF-8。path 需要 Windows 绝对路径并以 .wav 结尾。输出为 WAV 单声道 24 kHz、16 位 PCM。关闭标准输入可终止进程。每条文案最多 2000 个 Unicode 字符。长文案受推理时长和上层等待时限影响，推荐使用短句和清晰标点。

- m1 是普通话严厉男声，f1 是更强调停顿的普通话女声。
- enm 和 enf 分别为英语男声和女声。
- speed 接受 0.6 到 1.6。引擎先按选定的参考音频、固定基础速度和四步推理生成语音，再用 WSOLA 调整输出时长，避免直接在模型中变速导致的短句遗漏。
- 原始词典会略过数字，spoken_numbers.h 对一般整数、小数、百分比和常见时刻作中英文读法转换。编码、特殊日期、专有名词等可直接写出想要的读法。

## 重建所需文件

保留本目录除 build、日志与临时测试结果外的源文件。vendor 中存有 sherpa-onnx 2.0.4 C 头文件及 Windows 导入库、yyjson 源文件。assets 包含本地生成的固定参考语音与第三方许可。checksums.txt 校验模型、字典、运行时库和参考声音。构建产物仅需 `ZipVoice`，缓存和编译中间文件均可在构建后清理。

本机试验中，一条无中间标点的长中文提醒经自动分段后保留到句尾，个别停顿位置不自然。m1 的「时间到了！」时长约 1.04 秒，同一句 0.8、1.0、1.25 倍分别约 5.47、4.32、3.34 秒。每次生成时长会有浮动。
