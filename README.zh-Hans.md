<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="HOLO Archiver 标志" src="assets/logo/Logo%20preto%20SF.png" width="140" height="140">
</picture>

# HOLO Archiver

**一款开源归档工具：能压缩，能像文件夹一样打开，受损后还能自我修复。完全离线运行。**

[![版本](https://img.shields.io/github/v/release/PedroVitor-Dev/HOLO-Archiver?label=%E7%89%88%E6%9C%AC&color=2f6feb)](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)
[![许可证 AGPL-3.0](https://img.shields.io/badge/%E8%AE%B8%E5%8F%AF%E8%AF%81-AGPL--3.0-blue)](LICENSE)
![平台](https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Windows%20%7C%20Linux%20%7C%20macOS-555)

[English](README.en.md) · **简体中文** · [हिन्दी](README.hi.md) · [Español](README.es.md) · [العربية](README.ar.md) · [Français](README.fr.md) · [বাংলা](README.bn.md) · [Português](README.md)

[网站](https://pedrovitor-dev.github.io/HOLO-Archiver/zh/) · [下载](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest) · [文档](docs/README.md#简体中文) · [参与贡献](CONTRIBUTING.md)

</div>

> 本页为机器翻译，待母语者审校。网站、命令行、HOLO Studio、资源管理器菜单和重编译游戏的菜单已支持简体中文；技术文档为葡萄牙语。[语言说明](docs/i18n.md)

## 功能

- **损坏修复。** 每个最大 2 MiB 的分组都带有 RaptorQ 修复符号。*普通*保护可重建每组约 10% 的数据，*高*保护约 33%。索引保存两份。`heal` 写出修复后的副本，`salvage` 导出所有仍然完好的文件。
- **完整性校验。** `.holo` 中的每个数据块都经过 BLAKE3 校验。HOLO 要么还原出与原文件完全一致的字节，要么明确报告问题，绝不会把损坏的文件当作正常文件交给你。
- **像文件夹一样打开。** Windows 版 HOLO Studio 以目录树、列表和预览（文本、照片、视频、音频）显示归档内容，只读取需要的数据块，无需全部解压。
- **挂载为磁盘。** 直接从虚拟磁盘打开视频、文档和 SQLite 数据库。Windows 上的 Studio 使用 WinFsp。命令行支持通过 WinFsp 或 FUSE 进行[可写挂载](docs/cli.md#editar-pela-unidade)。
- **归档内搜索。** 支持精确文本搜索，以及基于概念的离线语义搜索，可选的索引直接保存在 `.holo` 中。
- **自适应压缩。** FastCDC 分块与去重、相似块之间的增量、带字典的 Zstd，以及带统计预测器的算术编码器。引擎为每个数据块选择最佳路径。
- **其他压缩格式。** 在 Studio 中打开、浏览、测试并解压 ZIP、7z、RAR 和 TAR.GZ。命令行还能导出 ZIP 和 7z，包括分卷。[格式说明](docs/compatibilidade.md)
- **同一归档内的历史版本。** 添加增量快照，无需为每个文件夹保留完整副本即可恢复旧版本。[快照](docs/snapshots.md)
- **集成到 Windows。** 资源管理器中的 **HOLO** 子菜单提供压缩对话框和针对整个选择的快捷操作。在 Windows 11 中，它位于“显示更多选项”里。

**关于体积：** 在我们测试的大多数文件类型中，RAR 目前生成的归档仍然更小。我们的目标是在保留保护的前提下，让文本、代码和日志至少比 RAR 小 25%。所有测量结果（包括落后的情况）都公开在 [Desempenho contra o RAR](docs/desempenho-contra-rar.md) 中。

## 快速开始

下载 Windows 版 `HOLO-Studio-Setup.exe`，或适用于 Windows x64、Linux x64、Apple Silicon macOS 的 `holo` 命令行包。每个发布文件都附有 `.sha256`，用于校验下载。[网站](https://pedrovitor-dev.github.io/HOLO-Archiver/zh/#download) · [最新版本](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)

```sh
holo pack Documents documents.holo        # 使用普通保护压缩
holo list documents.holo --long           # 不解压直接列出内容
holo search documents.holo "发票"          # 在归档内搜索
holo verify documents.holo                # 校验完整性
holo heal documents.holo repaired.holo    # 写出修复后的副本
holo language set zh-Hans                 # 命令行消息使用简体中文
```

从源码构建：安装 [Rust](https://rustup.rs) 后运行 `cargo build --locked --release`。

## 二进制分析与游戏移植

Reverse Engine 可通过命令行或 Studio 检查二进制文件和游戏容器，包括 `.holo` 中的条目。在 Windows x64 上，**重新编译**向导可使用你自己的原始 ROM，为 **Game Boy Advance** 和 **Nintendo 64** 生成离线可执行文件，支持自定义菜单、按键重映射、带音频的 4 倍快进和 12 个存档位。[Reverse Engine](docs/REVERSE_ENGINE.md)

## 参与贡献

用你自己的文件夹进行测试并报告体积和速度，与编写代码同样有价值。欢迎参与 Rust（引擎）、C#/WPF（Studio）、文档、翻译和设计。如果你的母语是中文，审校本页和网站的翻译会是很大的帮助。请先阅读[贡献指南](CONTRIBUTING.md)，查看 [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue) 标签，并遵守[行为准则](CODE_OF_CONDUCT.md)。安全漏洞请按照[安全政策](SECURITY.md)私下报告。

## 许可证

[GNU Affero General Public License v3.0 only](LICENSE)。分发或通过网络向他人提供的修改版本必须保持相同的许可证并公开源代码。1.1.2 及更早的版本以 GPL-3.0-only 发布。
