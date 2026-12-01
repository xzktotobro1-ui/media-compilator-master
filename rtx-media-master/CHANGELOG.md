# RTX Media Master — Changelog

## v4.2.8 — Novator Edition (2026-12-01)

### Fixed (E2E Verified: 7/7 scenarios PASS)
- **RIFE / Real-ESRGAN JPG Frame-Assembly Bug** — Added `detect_frame_ext()` helper in `reassemble_frames()`. `rife-ncnn-vulkan.exe` and `realesrgan-ncnn-vulkan.exe` always emit `.png` frames (`interpolated/%08d.png` / `upscaled/%08d.png`) regardless of the input frame format, so the final FFmpeg assembly step now reads the real `.png` output frames instead of blindly reusing the user-selected input format (`JPG`). Fixes `Error opening input file ...\%08d.jpg: No such file or directory` during RIFE 2x JPG testing.

### Changed
- Bumped version to `4.2.8` across `Cargo.toml`, `tauri.conf.json`, `package.json`, `src/lib.rs` user-agent, README files.

### Technical Details
- `detect_frame_ext()` probes the output frames folder for `00000000/00000001` in `.png`/`.jpg` and falls back to `.png`.
- All 7 E2E scenarios passed: Cyrillic path transcode, target size compression, RIFE 2x interpolation, Real-ESRGAN 2x upscaling, Whisper + hardsub, trim + GIF export, batch queue + cleanup.

---

## v4.2.7 — Novator Edition (2025-12-01)

### Fixed (E2E Verified: 7/7 scenarios PASS)
- **NSIS Resource Directory Initialization** — `TAURI_RESOURCE_DIR` initialized once globally in Tauri's `.setup()` hook at startup. All command handlers reliably resolve `resources/bin/` and `resources/engine/` on clean NSIS installations.
- **Real-ESRGAN Model Directory Structure & Invocation** — Added `find_realesrgan_model_dir()` to locate model subdirectories containing `.bin`/`.param` pairs. The `-m` flag points directly to the model's exact directory, eliminating `unknown model dir type` errors.
- **FFmpeg `subtitles` Filter Path Escaping on Windows** — Added `escape_subtitles_path()` helper that wraps Windows paths in single quotes and properly escapes colons, backslashes, and single quotes for the `subtitles` filter (hardsub branch).
- **GIF Export Muxer & Output Path** — Added strict validation in `process_edit` ensuring GIF output paths are valid files ending with `.gif`. Explicit `-f gif` flag passed to FFmpeg to prevent `image2` sequence muxer errors.

### Changed
- Removed all `init_tauri_resource_dir(&app)` calls from 8 command handlers (now handled in setup hook).
- Updated user-agent string for model downloads to `RTX-Media-Master/4.2.7`.
- Updated product name to "RTX Media Master v4.2.7 — Novator Edition" in `tauri.conf.json` and `Cargo.toml`.

### Technical Details
- `TAURI_RESOURCE_DIR` uses `Mutex<Option<PathBuf>>` for thread-safe initialization at startup.
- Real-ESRGAN model scanning prefers subdirectory structure (`Models/<model-id>/<model-id>.bin/.param`).
- GIF export uses `-f gif` explicitly and validates output extension.
- All 7 E2E scenarios passed: Cyrillic path transcode, target size compression, RIFE 2x interpolation, Real-ESRGAN 2x upscaling, Whisper + hardsub, trim + GIF export, batch queue + cleanup.

---

## v4.2.6 — Novator Edition (2025-12-01)

### Fixed (E2E Verified: 7/7 scenarios PASS)
- **NSIS Resource Directory Initialization** — `TAURI_RESOURCE_DIR` initialized once globally in Tauri's `.setup()` hook at startup. All command handlers reliably resolve `resources/bin/` and `resources/engine/` on clean NSIS installations in `Program Files`.
- **Real-ESRGAN Model Directory Structure & Invocation** — Added `find_realesrgan_model_dir()` to locate model subdirectories containing `.bin`/`.param` pairs. The `-m` flag points directly to the model's exact directory, eliminating `unknown model dir type` errors from `realesrgan-ncnn-vulkan.exe`.
- **FFmpeg `subtitles` Filter Path Escaping on Windows** — Added `escape_subtitles_path()` helper that wraps Windows paths in single quotes and properly escapes colons, backslashes, and single quotes for the `subtitles` filter (hardsub branch).
- **GIF Export Muxer & Output Path** — Added strict validation in `process_edit` ensuring GIF output paths are valid files ending with `.gif`. Explicit `-f gif` flag passed to FFmpeg to prevent `image2` sequence muxer errors.

### Changed
- Removed all `init_tauri_resource_dir(&app)` calls from 8 command handlers (now handled in setup hook).
- Updated user-agent string for model downloads to `RTX-Media-Master/4.2.6`.
- Updated product name to "RTX Media Master v4.2.6 — Novator Edition" in `tauri.conf.json` and `Cargo.toml`.

### Technical Details
- `TAURI_RESOURCE_DIR` uses `Mutex<Option<PathBuf>>` for thread-safe initialization at startup.
- Real-ESRGAN model scanning prefers subdirectory structure (`Models/<model-id>/<model-id>.bin/.param`).
- GIF export uses `-f gif` explicitly and validates output extension.
- All 7 E2E scenarios passed: Cyrillic path transcode, target size compression, RIFE 2x interpolation, Real-ESRGAN 2x upscaling, Whisper + hardsub, trim + GIF export, batch queue + cleanup.

---

## v4.2.5 — Novator Edition
*Previous release*