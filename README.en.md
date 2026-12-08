<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="HOLO Archiver logo" src="assets/logo/Logo%20preto%20SF.png" width="140" height="140">
</picture>

# HOLO Archiver

**An open archiver that compresses, opens like a folder and repairs itself from damage. Works without internet.**

[![Release](https://img.shields.io/github/v/release/PedroVitor-Dev/HOLO-Archiver?color=2f6feb)](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)
[![License AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-555)

**English** · [简体中文](README.zh-Hans.md) · [हिन्दी](README.hi.md) · [Español](README.es.md) · [العربية](README.ar.md) · [Français](README.fr.md) · [বাংলা](README.bn.md) · [Português](README.md)

[Website](https://pedrovitor-dev.github.io/HOLO-Archiver/en/) · [Download](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest) · [Documentation](docs/README.md#english) · [Contributing](CONTRIBUTING.md)

</div>

> The project is developed in Brazilian Portuguese. The website, the command line, the Studio, the Explorer menu and the menus of recompiled games speak English and seven other languages; the technical documentation and the issue templates are in Portuguese. Code, commit messages and pull requests in English are welcome, and issues in English are answered. [Languages](docs/i18n.md)

## What it does

- **Damage recovery.** Every group of up to 2 MiB carries RaptorQ repair symbols. The default *normal* protection rebuilds about 10% of each group, and *high* about 33%. Metadata is stored twice. `heal` writes a repaired copy, and `salvage` exports every file that is still intact.
- **Verified integrity.** HOLO verifies every native archive chunk with BLAKE3. HOLO returns the original bytes or reports a problem. It never hands back corrupted data as if it were valid.
- **Browse without extracting.** The HOLO Studio for Windows shows an archive as a folder, with a tree, columns and previews of text, photos, video and audio. It reads only the chunks it needs.
- **Mount as a drive.** Open videos, documents and SQLite databases directly from a mounted archive. The Windows Studio uses WinFsp. The CLI provides [writable mounts](docs/cli.md#editar-pela-unidade) with WinFsp or FUSE.
- **Search inside archives.** Exact text search, plus offline semantic search with an optional index stored in the archive.
- **Adaptive compression.** Content-defined chunking (FastCDC), deduplication, deltas between similar chunks, Zstd with dictionaries and an arithmetic coder with a statistical predictor. The best route is chosen for each chunk.
- **External archives.** Browse, test and extract ZIP, 7z, RAR and TAR.GZ in Studio. The CLI exports ZIP and 7z, including split volumes. [Format coverage](docs/compatibilidade.md)
- **Incremental snapshots.** Keep a folder's history in one HOLO archive and restore earlier versions. [Snapshot guide](docs/snapshots.md)
- **Windows integration.** The HOLO submenu gives you a compression dialog and a quick action for the entire selection. On Windows 11, find it under **Show more options**.

**About size:** RAR still produces smaller archives in most of our benchmark families today. The goal is to be at least 25% smaller on text, code and logs with protection included. All measurements, including the losses, are public in [Desempenho contra o RAR](docs/desempenho-contra-rar.md).

## Quick start

Download `HOLO-Studio-Setup.exe` for Windows or the `holo` command-line package for Windows x64, Linux x64 or Apple Silicon. The 1.3.0 installer includes the GBA backend, the Nintendo 64 runtime and core, and N64Recomp. The release also provides `HOLO-Reverse-Sources.zip` with their sources and build scripts. [Website](https://pedrovitor-dev.github.io/HOLO-Archiver/#download) · [Latest release](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)

```sh
holo pack Documents documents.holo        # compress with normal protection
holo list documents.holo --long           # list without extracting
holo search documents.holo "invoice"      # search inside the archive
holo verify documents.holo                # check integrity
holo heal documents.holo repaired.holo    # write a repaired copy
holo compat test received.zip             # test an external archive
holo compat export zip Documents docs.zip # create an interoperable archive
holo language set en                      # CLI messages in English
```

To build from source, install [Rust](https://rustup.rs) and run `cargo build --locked --release`.

## Binary analysis and game ports

The Reverse Engine inspects binaries and game containers from the CLI or Windows Studio, including entries inside a `.holo` archive. Supported PowerPC64 and AArch64 routines can be translated to C and compiled to a host object. Program mode follows branches and calls in supported code, uses a checked guest stack and can emit C, LLVM IR or a host executable. [Compatibility and examples](docs/REVERSE_ENGINE.md)

On Windows x64, the **Recompile** wizard creates offline executables for **Game Boy Advance** and **Nintendo 64**. Personalize the launcher artwork and icon, then play with your original ROM. Both launchers have remappable keyboard and gamepad controls, FPS and VSync settings, 4× fast-forward with audio and 12 save slots. GBA requires a Windows x64 Clang toolchain. Nintendo 64 uses MIPS dynamic recompilation for gameplay and supports C source export through N64Recomp with a matching ELF or symbol table. [Game Boy Advance](docs/REVERSE_ENGINE.md#game-boy-advance) · [Nintendo 64](docs/REVERSE_ENGINE.md#nintendo-64)

## Contributing

Testing with your own folders and reporting size and speed is as valuable as code. Rust (engine), C#/WPF (Studio), documentation, translation and design are all welcome. Native speakers can review the [machine translations](docs/i18n.md). Start with the [contribution guide](CONTRIBUTING.md) and the [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue) label, and follow the [code of conduct](CODE_OF_CONDUCT.md). Report vulnerabilities privately as described in the [security policy](SECURITY.md).

## License

[GNU Affero General Public License v3.0 only](LICENSE). Modified versions that are distributed or offered to others over a network must keep the same license and publish their source. Versions up to 1.1.2 were released under GPL-3.0-only.
