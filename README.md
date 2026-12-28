<p align="center">
  <img src="./docs/images/logo.png" width="80" height="80" alt="迫在眉睫的黄色翻页时钟图标">
</p>

<h1 align="center">迫在眉睫</h1>

<p align="center">
  <strong>“紧急的、迫在眉睫的事情，我完全没有紧迫感，Why？”</strong>
</p>

<p align="center">
  我需要一个强提醒的工具，来提醒我，这个事情很紧急，请重视它。<br>
  迫在眉睫，一款 Windows 专用强提醒工具。
</p>

<p align="center">
  <a href="https://github.com/BigTiger12688/OnTheBrinkOfDisaster/releases/download/v2.5.1/OnTheBrinkOfDisaster-v2.5.1-Windows-x64.zip"><strong>下载 Windows x64 便携版</strong></a>
  &nbsp; · &nbsp; <a href="https://github.com/BigTiger12688/OnTheBrinkOfDisaster/releases/tag/v2.5.1">更新说明</a>
  <br><a href="./使用说明.md">使用说明</a>
  &nbsp; · &nbsp; <a href="./使用说明.md#english-quick-start">English</a>
</p>

<p align="center">
  <strong>v2.5.1</strong>　解除警报时，直接定位错字。<br>
  <a href="#全屏警报与安全提示">安全提示</a> · <a href="#同时跟进多件事">多事件</a> · <a href="#解除文字逐字对比">逐字对比</a> · <a href="#全屏警报演示">三屏演示</a>
</p>

<p align="center">
  <img src="./docs/images/clock.png" width="48%" alt="当前倒计时，剩余 1 小时 52 分 36 秒，检查附件">
  <img src="./docs/images/soon.png" width="48%" alt="临近截止，剩余 45 分 18 秒，上传材料">
  <br>
  <img src="./docs/images/urgent.png" width="48%" alt="紧急，剩余 7 分 24 秒，确认提交结果">
  <img src="./docs/images/overdue.png" width="48%" alt="超时 2 分 13 秒，等待确认结束">
</p>

<p align="center">
  <strong>当前</strong>　→　<strong>临近</strong>　→　<strong>紧急</strong>　→　<strong>超时</strong>
</p>

<details>
<summary>查看跨天倒计时和英文样式</summary>

<p align="center">
  <img src="./docs/images/days.png" width="48%" alt="超过 24 小时，按天、时、分、秒显示">
  <img src="./docs/images/english.png" width="48%" alt="English clock with time remaining and the next step">
</p>

剩余时间达到 24 小时，时钟会自动多出一张「天」卡片。首次打开时，软件根据 Windows 显示语言选择简体中文或英文。之后会记住你的选择。切换界面语言不会改写你的文案。

</details>

## 解除文字逐字对比

明明字数一样，为什么还是无法解除？下图中，文案要求输入「申请**材**料」，实际输入的是「申请**资**料」。按回车或点击「解除」，输入框会选中第 16 位的「资」。直接输入「材」，就能保留前后已经输对的文字。

<p align="center">
  <img src="./docs/images/compare.png" width="560" alt="解除面板显示文案 38 字、已输入 17 字，标出第 16 位应为材，实际输入了资">
</p>

- **看进度**　绿色文字表示已经匹配，下划线指向下一位。出现差异时，面板标出第一处错字、漏字或多字。漏字时提交会把光标放到缺字处。
- **看字数**　解除时按实际字符数显示，去掉首尾空白后，一个汉字算一个字。设置页用来判断短句是否够长，一个汉字计 2。因此，15 个汉字在设置页计 30，在解除面板显示 15 字。
- **用中文输入法**　选词时按回车不会提交。中英文逗号和句号可以混用，全半角英文字母、数字和常用标点也可以混用。英文大小写和句子中间的空格仍需一致。

## 全屏警报演示

还剩 10 分钟时，先听到“小林，只剩十分钟！别再等了，马上检查附件！”随后三块屏幕同步闪红光，Alert 开始循环播放。在任意一屏输入指定短句并按回车，三屏一起解除警报，倒计时继续。

> **播放前请调低音量。** 视频包含闪烁红光和警报音。对闪光敏感时，可以跳过视频，直接查看[全屏警报设置](#04全屏警报)。

https://github.com/user-attachments/assets/9c9ea60e-331a-4d89-b81d-f00a6adc0856

<sub>20.6 秒 · 1080p · 中文语音与字幕。视频录制于旧版，片中的短句低于当前版本的最低长度要求。新版解除界面见上方截图。三屏桌面为合成场景，使用软件实际的时钟、解除窗口、闪烁节奏和内置音频。</sub>

## 全屏警报与安全提示

> [!WARNING]
> **全屏警报可能引起杀毒软件误报。** 如果安全软件报告了具体威胁，请先停止运行并保留隔离。仅凭软件有全屏警报功能，无法判断某一次检测是否属于误报。

**为什么可能被误报为病毒？** 开启全屏警报后，置顶的半透明红光会覆盖所有显示器和任务栏，警报音循环播放。按 Esc 或 Alt + F4 不能解除，未确认的正式警报还会在下次启动时恢复。正式版每次运行也会检查并按需写入当前用户的 Windows 登录启动项。这些行为组合起来，可能与干扰桌面操作的软件相似。[微软对 Defender 行为监视的说明](https://learn.microsoft.com/zh-cn/defender-endpoint/behavior-monitor)提到，安全软件会观察程序运行时的行为，包括对启动项的修改。

**如何退出？** 输入面板以外仍能操作 Windows。右键单击系统托盘图标，选择「退出」即可停止本次运行。只有输入屏幕上的完整短句才会将正式警报标记为已确认。短句会明文显示，请勿使用密码。详见[启动项位置和移除方法](./使用说明.md#开机自启动)。

**遇到 Windows 提示时，先看提示内容。**

- **SmartScreen 提示「无法识别的应用」**　v2.5.1 的主程序和 ZipVoice 语音引擎均未签名。新文件积累的下载信誉不足时也可能出现此提示。仅凭这条提示无法判定文件含有病毒。[了解 SmartScreen 文件信誉](https://learn.microsoft.com/zh-cn/windows/apps/package-and-deploy/smartscreen-reputation)
- **杀毒软件报告具体威胁**　请保持防护开启，不要添加排除项。记录软件版本、文件名、SHA-256、杀毒软件名称和检测名称，提交到 [Issues](https://github.com/BigTiger12688/OnTheBrinkOfDisaster/issues)。请勿附上个人配置。怀疑是 Defender 误报时，可[向微软提交文件复核](https://www.microsoft.com/en-us/wdsi/filesubmission)。

<details>
<summary>如何核对 v2.5.1 便携包的 SHA-256？</summary>

从 [GitHub 发布页](https://github.com/BigTiger12688/OnTheBrinkOfDisaster/releases/tag/v2.5.1)下载便携包和同版本的 [SHA256SUMS.txt](https://github.com/BigTiger12688/OnTheBrinkOfDisaster/releases/download/v2.5.1/SHA256SUMS.txt)。在下载目录打开 PowerShell，解压前运行以下命令。

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath '.\OnTheBrinkOfDisaster-v2.5.1-Windows-x64.zip' | Select-Object -ExpandProperty Hash
```

将结果与校验文件中的 64 位十六进制值逐位比较，忽略字母大小写。如果不一致，请勿运行。校验一致只能说明下载的文件与发布的文件相同，无法证明文件安全。

</details>

## 第一次使用

1. **完整解压。** 在[下载页](https://github.com/BigTiger12688/OnTheBrinkOfDisaster/releases/latest)选择文件名以 `Windows-x64.zip` 结尾的便携包。保留 `ZipVoice` 文件夹，双击 `迫在眉睫.exe`。需要 Windows x64 和 WebView2。
2. **设定第一件事。** 在「倒计时」写下任务，填入截止时间或倒数时长，再把下一步拆成几件能马上做的事。
3. **先试听，再开始。** 选好提醒时间和声音，设置解除短句。点「开始倒计时」，关掉设置窗口，时钟会留在桌面上。

### 从旧版升级

先保存各个事件的修改，从系统托盘选择「退出」，再完整解压 v2.5.1 并打开。只关闭设置窗口会让旧版继续在后台运行。请避免新旧版本交替写入同一份配置。

- **倒计时**　已有事件和截止时间会保留。从 v2.3.0 升级时，原来的任务会成为第一个事件。
- **解除文字**　从 v2.5.0 升级时无需重设短句。更早版本中长度不足的短句会自动补足。请在「全屏警报」核对统一短句或各状态的短句，再点击「测试完整流程」演练。

> [!IMPORTANT]
> 正式版会自动随 Windows 登录启动。每次打开都会检查当前用户的启动项，路径变了就自动更新。空闲时只驻留托盘，有任务时恢复所有运行中的桌面时钟。软件内没有自启动开关，Windows 的启动应用设置仍然有效。

## 同时跟进多件事

在设置窗口左上角点开事件名称，选择 **「新增事件」**。例如，提交材料还有两小时，项目会议却只剩十五分钟。你可以给两件事各开一只桌面时钟，分别设置提醒文案、步骤和解除文字。新事件会沿用当前事件已保存的声音和显示偏好，之后可以单独调整。

![三个事件中，完成申请材料与参加项目会议正在倒数，整理会议纪要尚未启动](./docs/images/events.png)

- **切换事件**　从托盘打开设置，在左上角选择事件。也可以在某只时钟上停留 3 秒后双击，直接编辑对应事件。切换时会保留草稿，退出软件前请分别保存。
- **同时到点**　多个事件依次提醒。解除当前警报后，下一件事再提醒。等待期间，同一事件只保留最新一次提醒。
- **结束与删除**　结束一件事，其他时钟继续走。要删除事件，先结束计时，再从列表点击删除并确认。列表会保留至少一个事件。

## 从现在到晚上八点

假设你今晚 **20:00** 前要提交申请材料。把时钟放在一直看得见的地方，再决定它什么时候开口、具体说什么。

### 01　倒计时

把任务拆成 **检查附件 → 上传材料 → 确认提交结果**。每完成一步，时钟底部和下一次语音都会跟着更新。

![倒计时设置页，左侧是任务与三个步骤，右侧是实尺寸预览、变色时间和大小设置](./docs/images/countdown.png)

- **摆放时钟**　拖动「时钟大小」查看实尺寸预览。正式计时后，鼠标在时钟上停留 3 秒即可拖动、滚轮缩放或双击编辑。移开立即恢复穿透。
- **调整颜色**　默认剩余 1 小时进入临近，10 分钟进入紧急。两个时间都能改。到点后按秒显示超时时长，直到确认结束。

### 02　提醒文案

默认在提前 1 天、1 小时、10 分钟和到点时各提醒一次。每张卡片都能单独写文案。举个例子，把最后 10 分钟改成每隔 3 分钟提醒一次。

| 提醒卡片 | 实际播报时间 | 还剩多久 |
| :--- | :--- | :--- |
| 提前 1 小时，提醒一次 | 19:00 | 1 小时 |
| 提前 10 分钟，每隔 3 分钟 | 19:50、19:53、19:56、19:59 | 10、7、4、1 分钟 |
| 到点 | 20:00 | 开始显示超时 |

![提醒文案设置页，提前十分钟的卡片每隔三分钟重复，右侧是自定义变量](./docs/images/reminders.png)

把 `称呼` 设为“小林”，`提交入口` 设为“报名系统”，再把下面这句话粘贴到卡片里。

```text
{称呼}，{任务}只剩{剩余时间}！[停顿0.8秒]现在先{下一步}，然后打开{提交入口}。
```

如果 19:50 还没做完第一步，你会听到“小林，提交申请材料只剩十分钟！”停顿 0.8 秒后，接着说“现在先检查附件，然后打开报名系统。”

想从一开始就每隔 15 分钟提醒一次，点「添加全程间隔」。与阶段提醒重合时优先使用阶段卡片。电脑从睡眠中唤醒时只补最近一次提醒。

### 03　离线语音

便携版已内置四种中英文音色。下表提供每种音色的 WAV 样音。

| 语言 | 男声 · 严厉催促 | 女声 · 急切催办 |
| :--- | :--- | :--- |
| 中文 | [试听中文男声（默认）](./zipvoice-engine/assets/Samples/m1.wav) | [试听中文女声](./zipvoice-engine/assets/Samples/f1.wav) |
| English | [Stern](./zipvoice-engine/assets/Samples/enm.wav) | [Urgent](./zipvoice-engine/assets/Samples/enf.wav) |

![离线语音设置页，左侧可选择中英文男女声，右侧可调整语速、短停顿和长停顿](./docs/images/voice.png)

语速可调至 **0.60–1.60 倍**。标点保留在编辑器里，合成时按短句分段处理。新文案首次生成需要时间，建议先点「生成并试听」。后续会复用本地缓存。

### 04　全屏警报

开启后，语音播报完毕，所有屏幕同步闪烁半透明红光，循环播放所选音效。内置 **Alert**，也可以导入自己的 MP3 或 WAV。

> [!WARNING]
> 「测试完整流程」也会闪烁和循环播放警报。请先调低音量。对闪光敏感时，请关闭「红光闪烁」改用常亮。
>
> 在任意一屏输入解除短句并按回车即可解除所有屏幕的警报。请逐字输入，Esc 和 Alt + F4 无法解除警报。解除警报后，任务会继续计时。

**设置解除文字**　去掉首尾空白后，汉字计 2，其他字符计 1，合计至少 30。15 个汉字或 14 个汉字加两位数字都能达标。每条最多输入 80 个字符。输入框不接受粘贴或拖放。

警报面板显示时，设置、桌面时钟和常规托盘操作会暂停，解除后恢复。正式警报未解除就关机或退出，应用在下次启动时会恢复待确认的警报。输入面板以外仍可操作 Windows，托盘退出不会清除待确认状态。恢复时沿用警报出现时的解除文字，输入到一半的内容不会保存。演练不会在下次启动时恢复。

每个事件可以统一使用一句解除文字，也可以打开 **「按状态设置」**，分别填写当前、临近、紧急和超时的短句。第一次开启时会自动填入原来的解除文字。你可以只改紧急和超时两行，再在右侧选择对应状态演练。

![按状态填写解除文字，在右侧演练紧急状态并核对短句](./docs/images/phrases.png)

状态跟随「倒计时」里设置的临近和紧急时间。以全屏警报出现时的状态为准，输入过程中不会切换短句。解除文字会直接显示在各个屏幕上，请使用普通短句。

<details>
<summary>所有状态都用同一句话</summary>

关闭「按状态设置」，填入统一的解除文字。之前填写的四条短句会保留，重新打开时可以继续使用。

![统一解除文字模式，所有状态都输入“我已确认这件事很紧急，现在就开始行动”](./docs/images/alarm.png)

</details>

## 日常使用

| 想做什么 | 怎么操作 |
| :--- | :--- |
| 收起设置 | 关闭窗口即可驻留托盘。单击托盘图标或重新打开程序可继续编辑。 |
| 暂时静音 | 右键托盘图标，选择「切换静音」。播报期间作用于正在提醒的事件，平时作用于当前选中的事件。解除面板显示时无法切换静音。 |
| 彻底退出 | 先保存修改，再从托盘菜单选择「退出」。下次打开时恢复保存的任务。 |
| 移动便携版 | 退出后移动整个文件夹，在新位置打开一次，启动项就会指向新路径。 |

配置、导入的音效和语音缓存保存在 `%LOCALAPPDATA%\OnTheBrinkOfDisaster`。启动项位置和移除方法见[使用说明](./使用说明.md#开机自启动)。

## 从源码构建

桌面端使用 Rust、Tauri 2、React、TypeScript、Vite、HeroUI、Tailwind CSS、Lucide 和 Motion。语音引擎由 C++ 编译。

在 Windows x64 上准备 PowerShell 7、Node.js 22.12 或更高的 22.x 版本、Rust MSVC 工具链、Visual Studio 2026 的 C++ 桌面开发工具、Windows SDK 和 CMake 4.2 或更高版本。首次构建需要联网获取依赖及语音模型。

```powershell
git clone https://github.com/BigTiger12688/OnTheBrinkOfDisaster.git
cd OnTheBrinkOfDisaster
pwsh -NoProfile -File .\构建.ps1 -PublicBuild
```

脚本会校验模型、准备样音、运行前端和 Rust 主程序测试，并将便携版输出到 `release\迫在眉睫`。Visual Studio 2022 用户可先按[语音引擎构建说明](./zipvoice-engine/README.md)指定生成器。调试构建和指定了 `BRINK_HOME` 的隔离测试实例不会注册自启动。

构建后，可以在 Windows 桌面运行 [悬停回归测试](./scripts/check-clock-hover.ps1)。脚本会启动独立的静音测试实例，将两只测试时钟依次移到鼠标下，检查它们在悬停前后是否保持可见、置顶，并正确切换鼠标穿透。测试期间请让鼠标停在桌面空白处。

```powershell
pwsh -NoProfile -File .\scripts\check-clock-hover.ps1
```

## 组件与许可

便携版包含的 ZipVoice 预训练模型采用 CC BY-NC 许可，仅供非商业使用。请查阅[语音模型与音色来源](./zipvoice-engine/assets/来源与许可.md)和[第三方组件声明](./THIRD_PARTY_NOTICES.md)。
