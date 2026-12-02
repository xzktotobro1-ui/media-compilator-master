# NOTICE — RTX Media Master v4.2.10

RTX Media Master is distributed as a Tauri 2 desktop application for Windows.
The repository contains source code only. Runtime binaries and model files are
prepared locally under `rtx-media-master/src-tauri/binaries/` and are bundled
into the NSIS installer at build time.

The application is released under the MIT License (see `LICENSE`). Third-party
components retain their own licenses.

| Component | License | Notes |
| --- | --- | --- |
| FFmpeg | LGPL 2.1+ / GPL 2+ | Build distributed with the installer; license depends on enabled components |
| libx264 | GPL v2+ | Software H.264 encoder |
| libx265 | GPL v2+ | Software HEVC encoder |
| libsvtav1 | BSD-2-Clause | Software AV1 encoder |
| libvvenc | BSD-2-Clause | Software VVC encoder |
| rife-ncnn-vulkan | MIT | RIFE frame interpolation CLI |
| ncnn | BSD-3-Clause | Vulkan inference runtime used by RIFE and Real-ESRGAN |
| Real-ESRGAN | BSD-3-Clause | AI upscaling CLI and models |
| whisper.cpp | MIT | Whisper.cpp CLI and GGML models |
| ggml | MIT | Tensor library used by whisper.cpp |
| Tauri 2 | MIT / Apache-2.0 | Desktop application framework |
| Rust standard library | MIT / Apache-2.0 | Native orchestration code |
| React | MIT | Frontend library |
| Tailwind CSS | MIT | Styling framework |

The NSIS installer (currentUser mode) places executables under `resources/bin/` and `resources/engine/`
next to `rtx-media-master.exe`. Models are stored in `%LOCALAPPDATA%\RTX Media Master\Models\`
and are not bundled. If you redistribute a build containing
GPL-licensed FFmpeg components, comply with their license terms and provide the
corresponding source offer.
