[English](README.md) | [Русский](README.ru.md)

<div align="center">
  <img src="docs/branding/app-icon.png" alt="RTX Media Master" width="180" />
  <h1>RTX Media Master</h1>
  <h3>v4.2.0 — Novator Edition</h3>
  <p>
    A local, native-Rust video studio: RIFE 60/120 FPS interpolation, exact-size compression,
    Real-ESRGAN AI upscaling, Whisper.cpp subtitles, timeline trimming and restoration.<br />
    Fully offline, no account, no servers. Every number comes from real processes and files.
  </p>
  <p>
    <a href="https://github.com/xzktotobro1-ui/media-compilator-master/releases/latest">Download</a> ·
    <a href="#install">Install</a> ·
    <a href="#how-it-works">How it works</a> ·
    <a href="#screenshots">Screenshots</a> ·
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="CONTRIBUTING.md">Contributing</a>
  </p>
  <p>
    <img src="https://img.shields.io/github/v/release/xzktotobro1-ui/media-compilator-master?style=flat-square&color=00A8E8" alt="Release" />
    <img src="https://img.shields.io/github/downloads/xzktotobro1-ui/media-compilator-master/total?style=flat-square&color=2ea043" alt="Downloads" />
    <img src="https://img.shields.io/badge/license-MIT-2ea043?style=flat-square" alt="License" />
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078d4?style=flat-square" alt="Platform" />
    <img src="https://img.shields.io/badge/stack-Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React-10B981?style=flat-square" alt="Stack" />
    <img src="https://img.shields.io/github/last-commit/xzktotobro1-ui/media-compilator-master?style=flat-square&color=6f42c1" alt="Last commit" />
  </p>
</div>

![Queue and Target Size](docs/screenshots/en/01-queue.png)

## Features

- **Native Rust pipeline.** `src-tauri` orchestrates FFmpeg, FFprobe, RIFE, Real-ESRGAN and Whisper.cpp directly. No Python layer is involved.
- **Interpolation and encoding.** RIFE 2x/3x for 60/120 FPS on Vulkan; H.264, HEVC, AV1 and VVC with NVIDIA hardware encoders and software fallbacks.
- **Exact Target Size.** Presets of 8/10/25/50/100 MB or a manual value; bitrate is computed in Rust with audio and 2.5% overhead; two-pass encoding for x264/x265 or strict VBV (`-maxrate`/`-bufsize`) for other encoders.
- **Objective quality.** SSIM/PSNR and VMAF are measured by real FFmpeg filters; `libvmaf` support is detected via `ffmpeg -filters`.
- **Color and HDR.** Real color tags from FFprobe; HDR→SDR tone mapping with `tonemap=hable` is applied only when the required filters exist.
- **AI upscaling.** Real-ESRGAN 2x/3x/4x with tile size and frame format control, RIFE 2x/3x/4x, and a real model scanner for `models/` with exact disk sizes.
- **Subtitles.** Whisper.cpp with 11 languages, `.srt`, soft-sub and hard-sub modes, audio codec/bitrate/channels, `loudnorm -14 LUFS`, `afftdn`/`arnndn`, title and font styling.
- **Timeline tools.** In/Out trimming with stream copy when no filters are active, Auto-Crop via real `cropdetect`, rotate/flip, resolution presets up to 4K, GIF via `palettegen`/`paletteuse` and animated WebP via `libwebp_anim`.
- **Real data only.** Metadata from FFprobe, GPU telemetry from `nvidia-smi`, encoder matrix from real null-tests, system info from `sysinfo`. No mocks, no fake progress, no hardcoded "RTX 4090 / 45°C".
- **RU/EN interface.** A language switch in the header translates every tab and dialog instantly and remembers the choice.
- **Diagnostics and About.** Real tool/filter checks, model scanner, technology stack, author, GitHub links, full MIT License and third-party licenses from `NOTICE.md`.
- **No console windows.** Every child process is spawned with `CREATE_NO_WINDOW` on Windows.

<table>
  <tr>
    <td align="center"><b>Good for</b></td>
    <td align="center"><b>Not for</b></td>
  </tr>
  <tr>
    <td>Batch jobs, archiving, preparing videos for Telegram/Discord, long offline renders</td>
    <td>Online streaming, full timeline editing, machines without a local GPU</td>
  </tr>
</table>

## Screenshots

![Compare studio](docs/screenshots/en/02-compare.png)

![Diagnostics](docs/screenshots/en/03-diagnostics.png)

![Presets](docs/screenshots/en/04-presets.png)

![AI Upscale](docs/screenshots/en/05-ai-upscale.png)

![Subtitles](docs/screenshots/en/06-subtitles.png)

![Timeline](docs/screenshots/en/07-timeline.png)

![About](docs/screenshots/en/08-about.png)

![Journal](docs/screenshots/en/09-journal.png)

## How it works

1. Add a video — FFprobe returns duration, resolution, FPS, codec, bitrate and file size.
2. Pick a preset or configure Target Size, codec, CRF, AI model, subtitles and timeline edits.
3. Press **Start** — Rust launches real tools with `CREATE_NO_WINDOW` and exact arguments.
4. Progress, speed and ETA are parsed from process output; completed files leave the queue and the next one starts.

## Install

1. Download the installer from the [latest release](https://github.com/xzktotobro1-ui/media-compilator-master/releases/latest).
2. Run `setup.exe` (administrator rights are required).
3. `bin/`, `engine/` and `models/` are placed next to `rtx-media-master.exe`.
4. RIFE and Real-ESRGAN need a Vulkan GPU; NVENC is optional because software fallbacks exist.

## Build from source

You need **Node.js 20+**, **Rust/Cargo** and **NSIS** (installed by Tauri on first build).

```powershell
cd rtx-media-master
npm install
npm run build
npm run tauri build
```

The installer appears in `src-tauri/target/release/bundle/nsis/`.

## Honest limitations

- AV1 on RTX 3050 uses `libsvtav1`: hardware `av1_nvenc` fails the null test. VVC is software-only via `libvvenc`.
- WebView2 reliably plays MP4/H.264; MKV/HEVC depend on system codecs.
- In/Out trimming and basic transforms are available, not a full multi-track video editor.
- Target Size uses VBV/two-pass bitrate targeting: simple test clips may end up smaller than requested because of content complexity.

## Documentation

- [Changelog](CHANGELOG.md)
- [Build guide](docs/BUILD.md)
- [Roadmap](docs/ROADMAP.md)
- [Contributing](CONTRIBUTING.md)
- [Security](SECURITY.md)
- [License](LICENSE)
