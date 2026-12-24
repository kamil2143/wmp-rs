<div align="center">

# WMP-RS

### A native Windows media player built with Rust

A desktop media player focused on a clean Windows 11 experience, local media playback, library management and lightweight video editing.

<br />

![Platform](https://img.shields.io/badge/platform-Windows%2011-0078D4?style=flat-square&logo=windows11&logoColor=white)
![Language](https://img.shields.io/badge/language-Rust-000000?style=flat-square&logo=rust&logoColor=white)
![UI](https://img.shields.io/badge/UI-egui-6B4FBB?style=flat-square)
![Status](https://img.shields.io/badge/status-in%20development-orange?style=flat-square)

</div>

---

## Overview

**WMP-RS** is a Windows desktop media player written in Rust. It combines `libmpv` playback with an interface built using `egui`, with Windows-specific window styling and native file dialogs.

The project aims to bring together everyday audio and video playback, a browsable local media library, a playback queue and basic video editing/export tools in one application.

> **Project status:** WMP-RS is a work in progress. Features are under active development and have not yet been validated as a stable daily-driver replacement for established media players.

## Features

- **Audio and video playback** powered by `libmpv`.
- **Local media library** with scanning of configured Music and Videos folders, media thumbnails and search-oriented browsing.
- **Playback queue** for managing what plays next.
- **Video editor** with a timeline-based workflow for arranging media clips.
- **Export tools** powered by FFmpeg, including lossless stream copy, target-file-size export and manual quality/resolution settings.
- **Windows 11-oriented interface** with a custom title bar and native window styling through DWM.
- **Persistent app state** for settings and application data.

Supported library file extensions currently include: MP3, FLAC, WAV, OGG, M4A, AAC, Opus, WMA, MP4, MKV, AVI, MOV, WebM, WMV, M4V, TS and FLV. Actual playback support depends on the codecs and capabilities available in the bundled `libmpv` build.

## Tech stack

| Technology | Purpose |
| --- | --- |
| [Rust](https://www.rust-lang.org/) | Application logic |
| [egui](https://github.com/emilk/egui) / [eframe](https://github.com/emilk/egui) | Desktop user interface |
| [libmpv](https://mpv.io/) | Audio and video playback engine |
| [FFmpeg](https://ffmpeg.org/) / `ffprobe` | Media processing, thumbnails and export workflows |
| [windows-rs](https://github.com/microsoft/windows-rs) | Windows API integration |
| [rfd](https://github.com/PolyMeilex/rfd) | Native file dialogs |

## AI-Powered Development

WMP-RS was built entirely using **free AI-powered development tools**, with no manually written application code.

**Tools used:**
- **Google Antigravity** – primary development environment.
- **OpenAI Codex** – code generation and implementation.
- **Google Gemini** – improvements and refinements.
- **ChatGPT** – debugging, troubleshooting and further refinements.

My role was to oversee the entire development process, guide implementation, evaluate results and test the application.

**Built with AI. Directed, tested and supervised by a human.**

## Screenshots
### Video Playback
Smooth video playback powered by the mpv media engine.
<img width="1919" height="1034" alt="image" src="https://github.com/user-attachments/assets/f6bd2407-0172-40d4-9df1-822514f9db59" />
### Music Playback
A clean playback experience with album artwork and intuitive controls.
<img width="1919" height="1034" alt="image" src="https://github.com/user-attachments/assets/a7b4a59e-5d8b-49aa-85d8-4c536c13a7dd" />
### Video Editor
An integrated editing workspace with timeline-based media management.
<img width="1919" height="1035" alt="image" src="https://github.com/user-attachments/assets/30ca8a05-7859-4018-a530-beadc1297ee2" />

## Requirements

- Windows 10/11 (the application is designed primarily for Windows 11).
- Rust stable toolchain and Cargo.
- The native media runtime files expected by the project:
  - `libs/mpv-2.dll` for `libmpv` playback.
  - `libs/ffmpeg/ffmpeg.exe` and `libs/ffmpeg/ffprobe.exe` for media tools and export features.

The runtime libraries are separate from the Rust crates. Make sure you have the appropriate Windows x64 builds and comply with the licenses that apply to the binaries you distribute.

## Quick Installation

Latest release: [v0.1.0](https://github.com/kamil2143/wmp-rs/releases/latest)

1. Open the [Releases page](https://github.com/kamil2143/wmp-rs/releases).
2. Download `WMP-RS-Setup-0.1.0.exe`.
3. Run the installer and follow the instructions.
4. Launch WMP-RS from the Start Menu or Desktop.

That's it. No Rust toolchain, Cargo or separate FFmpeg installation required.

System: Windows 10/11 (64-bit).

## Build from source

1. Install the [Rust toolchain](https://www.rust-lang.org/tools/install) with the stable MSVC toolchain.
2. Clone the repository:

   ```powershell
   git clone https://github.com/kamil2143/wmp-rs.git
   cd wmp-rs
   ```

3. Place the required runtime files in the expected directories:

   ```text
   wmp-rs/
   ├── libs/
   │   ├── mpv-2.dll
   │   └── ffmpeg/
   │       ├── ffmpeg.exe
   │       └── ffprobe.exe
   ├── src/
   ├── Cargo.toml
   └── build.rs
   ```

4. Build and run the application:

   ```powershell
   cargo run --release
   ```

   Or build the executable without launching it:

   ```powershell
   cargo build --release
   ```

The build script copies `mpv-2.dll` and the FFmpeg executables next to the compiled application when the expected source files are present. Without `mpv-2.dll`, the application may compile, but video playback will not be available.

## Current limitations

WMP-RS is still evolving. In particular:

- Windows System Media Transport Controls (media keys / system media flyout integration) are not implemented yet.
- There is no installer, automatic updater or file-association registration at this stage.
- Runtime behavior and export workflows still need broader testing across different Windows systems and media files.
- The project has not yet been presented as a stable, production-ready release.

## Contributing

Issues, bug reports and suggestions are welcome. If you report a playback or export problem, please include your Windows version, the media format involved and the steps needed to reproduce it. Do not upload copyrighted media files; a short description or a legally shareable sample is usually enough.

## License

No project-level license has been specified yet. Until a license is added to this repository, all rights are reserved by the copyright holder. Third-party components and runtime binaries remain subject to their own licenses.

---

<div align="center">

Made with Rust · Built for Windows

</div>
