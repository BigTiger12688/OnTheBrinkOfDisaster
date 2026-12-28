# 第三方组件与许可 · Third-party notices

迫在眉睫 2.5.1 · Windows x64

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
| Cargo | chrono | 0.4.46 | MIT OR Apache-2.0 |
| Cargo | regex | 1.13.2 | MIT OR Apache-2.0 |
| Cargo | serde | 1.0.230 | MIT OR Apache-2.0 |
| Cargo | serde_json | 1.0.157 | MIT OR Apache-2.0 |
| Cargo | sha2 | 0.10.9 | MIT OR Apache-2.0 |
| Cargo | tauri | 2.13.1 | Apache-2.0 OR MIT |
| Cargo | tauri-build | 2.8.1 | Apache-2.0 OR MIT |
| Cargo | windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| npm | @heroui/react | 3.2.9 | Apache-2.0 |
| npm | @heroui/styles | 3.2.9 | Apache-2.0 |
| npm | @tauri-apps/api | 2.13.0 | Apache-2.0 OR MIT |
| npm | lucide-react | 1.94.0 | ISC |
| npm | motion | 12.43.0 | MIT |
| npm | react | 19.3.1 | MIT |
| npm | react-dom | 19.3.1 | MIT |
| npm | tailwind-variants | 3.3.1 | MIT |

## 完整清单与许可正文 · Inventory and license texts

[依赖版本、上游来源与许可正文 · Package versions, sources and license texts](docs/licenses/dependencies.txt)

按本地锁文件和已安装包统计，清单包含 31 个去重的 npm 非开发依赖和 236 个 Windows 目标的 Rust 依赖，后者含构建工具。相同正文共用编号。以下已安装包在包根目录没有单独的许可文件，清单保留其声明和对应版本的来源链接。

[alloc-stdlib 0.3.0](https://github.com/dropbox/rust-alloc-no-stdlib/tree/0a81fd6928ea3b33c8cd484aa4575d50ffb98012)、[selectors 0.41.0](https://github.com/servo/stylo/tree/34d25f741765a0bdb894f8271852e633299352d8)、[webview2-com 0.39.1](https://github.com/wravery/webview2-rs/tree/edc2caf886175ccaebe86078c9cfe1ae2a187328)、[webview2-com-macros 0.8.1](https://github.com/wravery/webview2-rs/tree/dffa41a8a46d3f5565eefbff2de57d38d399f158)、[webview2-com-sys 0.39.1](https://github.com/wravery/webview2-rs/tree/edc2caf886175ccaebe86078c9cfe1ae2a187328)、[client-only 0.0.1](https://www.npmjs.com/package/client-only/v/0.0.1)

The packages listed above have no separate license file at the root of the installed package. The inventory records their declared licenses and versioned source links.

MPL-2.0 组件源码可按使用的版本获取。Source packages for MPL-2.0 components are available at the following links.

[cssparser 0.38.0](https://crates.io/api/v1/crates/cssparser/0.38.0/download) · [cssparser-macros 0.7.1](https://crates.io/api/v1/crates/cssparser-macros/0.7.1/download) · [dtoa-short 0.3.5](https://crates.io/api/v1/crates/dtoa-short/0.3.5/download) · [option-ext 0.2.0](https://crates.io/api/v1/crates/option-ext/0.2.0/download) · [selectors 0.41.0](https://crates.io/api/v1/crates/selectors/0.41.0/download)