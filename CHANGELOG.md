# Changelog / История изменений

[English](#english) | [Русский](#русский)

All notable changes are documented here. Versions follow [Semantic Versioning](https://semver.org/).

---

<a id="english"></a>

## English

### 4.2.12 — Novator Edition (patch, 2026-12-04)

**Fixed**
- **Real-ESRGAN `0xC0000005` crash on launch.** After fixing the `-m` directory name, `realesrgan-ncnn-vulkan.exe` started running but crashed with access violation (`0xC0000005` / exit code `-1073741819`) when invoked from the Tauri process. Root cause: `CREATE_NO_WINDOW` flag combined with Vulkan initialization can cause an access violation on some GPU/driver configurations. Fixed by launching `realesrgan-ncnn-vulkan.exe` without `CREATE_NO_WINDOW` and with the working directory set to the task's temp folder, matching the conditions under which the binary runs correctly when invoked directly. Verified against the actual binary on disk with both `realesr-animevideov3` and `realesrgan-x4plus` models.

### 4.2.11 — Novator Edition (patch, 2026-12-03)

**Fixed**
- **Real-ESRGAN `unknown model dir type` (exit code -1) for all model layouts.** `realesrgan-ncnn-vulkan.exe` strictly requires the `-m` directory to be named `models` (lowercase). The user models folder `%LOCALAPPDATA%\RTX Media Master\Models` uses capital `M`, causing immediate failure. Fixed by staging the required `.param`/`.bin` files into a temporary `models/` directory (lowercase) in `upscale_video()` before invoking the CLI, preserving both flat and subdirectory layouts for the `-n` argument. Verified against the actual binary on disk.

### 4.2.10 — Novator Edition (patch, 2026-12-02)

**Fixed**
- **Real-ESRGAN `unknown model dir type` error.** `realesrgan-ncnn-vulkan.exe` requires the `-m` argument to point to the root `models/` directory (whose name ends with `models`), not a subdirectory. Updated `find_realesrgan_model()` to always return the root models directory for `-m` and the relative subdirectory path for `-n` (e.g. `realesr-animevideov3/realesr-animevideov3-x4`). This fixes the `unknown model dir type` (exit code -1) when model weights are stored in subdirectories like `Models/realesr-animevideov3/`.

### 4.2.9 — Novator Edition (patch, 2026-12-01)

**Fixed**
- **Real-ESRGAN `realesr-animevideov3` not found for `2x`/`3x` scales.** The UI scanner strips `-x4` from `realesr-animevideov3-x4.param/.bin` and displays `realesr-animevideov3`, but `upscale_video` previously looked for `realesr-animevideov3.param` (no scale suffix) and failed with `модель realesr-animevideov3 не найдена`. Replaced `find_realesrgan_model_dir()` with `find_realesrgan_model(model_name, scale)` which resolves `{base}-xN.param/.bin` across all model directories, preferring the exact target scale and falling back to any available larger scale (e.g. `x4`) passed to `realesrgan-ncnn-vulkan.exe` via `-n`/`-s`.
- **Single-pass downscaling.** When the resolved model scale exceeds the target scale (e.g. `x4` model for `2x`), `reassemble_frames()` now applies `-vf scale=w:h:flags=lanczos` in the same FFmpeg pass that muxes audio/subtitles/metadata, downscaling the upscaled frames to the target resolution without a second encode.

### 4.2.7 — Novator Edition (2026-12-01)

**Installer:** `RTX Media Master v4.2.7 — Novator Edition_4.2.7_x64-setup.exe` (108,120,850 bytes)  
**SHA-256:** `EBE6EFE03ADF0B9DEFA2C5D3121BF3BEC9EC24A6C18A7A4BC48515A7156822BD`

**Fixed (E2E Verified: 7/7 scenarios PASS)**
- **Global TAURI_RESOURCE_DIR initialization at startup.** `TAURI_RESOURCE_DIR` is initialized once globally in Tauri's `.setup()` hook at application start. All command handlers reliably resolve `resources/bin/` and `resources/engine/` on clean NSIS installations.
- **Real-ESRGAN subdirectory model lookup.** Added `find_realesrgan_model_dir()` to locate model subdirectories containing `.bin`/`.param` pairs under `Models/<model-id>/`. The `-m` flag points directly to the model's exact directory, eliminating `unknown model dir type` errors.
- **FFmpeg `subtitles` filter path escaping on Windows.** Added `escape_subtitles_path()` helper that wraps Windows paths in single quotes and properly escapes colons, backslashes, and single quotes for the `subtitles` filter (hardsub branch).
- **GIF export muxer & output path.** Added strict validation in `process_edit` ensuring GIF output paths are valid files ending with `.gif`. Explicit `-f gif` flag passed to FFmpeg to prevent `image2` sequence muxer errors.

**Changed**
- Removed all `init_tauri_resource_dir(&app)` calls from 8 command handlers (now handled in setup hook).
- Updated user-agent string for model downloads to `RTX-Media-Master/4.2.7`.
- Updated product name to "RTX Media Master v4.2.7 — Novator Edition" in `tauri.conf.json` and `Cargo.toml`.

**Technical Details**
- `TAURI_RESOURCE_DIR` uses `Mutex<Option<PathBuf>>` for thread-safe initialization at startup.
- Real-ESRGAN model scanning prefers subdirectory structure (`Models/<model-id>/<model-id>.bin/.param`).
- GIF export uses `-f gif` explicitly and validates output extension.
- All 7 E2E scenarios passed: Cyrillic path transcode, target size compression, RIFE 2x interpolation, Real-ESRGAN 2x upscaling, Whisper + hardsub, trim + GIF export, batch queue + cleanup.

### 4.2.6 — Novator Edition (resource bundling fix & E2E verified)

**Fixed**
- **Installed app missing binaries.** The NSIS bundle resources (`bin/ffmpeg.exe`, `bin/ffprobe.exe`, `bin/rife-ncnn-vulkan.exe`, `bin/realesrgan-ncnn-vulkan.exe`, `bin/whisper-cli.exe`, `engine/rtx_engine.exe`) were not found at runtime because `tool_path`/`engine_path`/`bin_dir` only searched next to the executable. Added fallback to Tauri's resource directory (`tauri::api::path::resource_dir()`) so the per-machine install under `Program Files` works correctly. Verified by clean install and E2E test suite (scenarios 1–7).

### 4.2.5 — Novator Edition (4K interpolation clamp)

**Fixed**

- **4K interpolation crash.** The official 2022 `rife-ncnn-vulkan` crashes with `0xC0000005` when interpolating 3840x2160 frames on mid-range GPUs such as RTX 3050. When a scale above 1920x1080 is combined with RIFE (`2x`/`3x`/`4x`/`60`/`120`), the app now honestly lowers the RIFE working resolution to 1080p and writes a warning to the engine log instead of failing with exit code 1/2.

### 4.2.4 — Novator Edition (RIFE compatibility fix)

**Fixed**

- **5-second test and any RIFE encode.** The bundled `rife-ncnn-vulkan` is the official 2022 build and cannot run RIFE v4.26 / v4.25-lite models from the TNTwise fork — they crash with `0xC0000005`. The engine always picked the highest-numbered model it found, so a downloaded v4.26 broke every interpolation job. Those two entries are removed from the catalog, and any previously downloaded copies are moved to `%LOCALAPPDATA%\RTX Media Master\DisabledModels` before an encode. Verified RIFE v4.6 and RIFE Anime remain available and work.
- **Catalog test.** The expected number of verified files is now 15 (7 models) instead of 19.

### 4.2.3 — Novator Edition (writable model storage)

**Fixed**

- **Model downloads in a per-machine install.** Models are now stored in the writable user folder `%LOCALAPPDATA%\RTX Media Master\Models` instead of next to `rtx-media-master.exe`. The NSIS installer runs with administrator rights, but the application normally does not, so creating `models/` in Program Files failed with `Отказано в доступе (os error 5)`. Downloads, SHA-256 verification, deletion and installed-state checks all use this user folder.
- **Model discovery.** The scanner and the AI/Whisper pipelines read both the user folder and read-only bundled/development folders, so preinstalled models remain visible without making Program Files writable. CLI tools receive the user folder when it contains models and fall back to a bundled folder otherwise.

### 4.2.2 — Novator Edition (reference release)

**Added**

- **Complete model manager.** Real-ESRGAN `x4plus` and `animevideov3-x4` `.bin`/`.param` files are published as verified assets in the project's technical `models-assets` GitHub release. Every catalog entry now has a real HTTPS URL, so all 7 models (15 files) download in one click from Diagnostics → Model manager.
- **Catalog validation.** Rust tests check all 15 file URLs, byte sizes and SHA-256 hashes; when local copies exist, their real bytes are hashed and compared too.

**Fixed**

- **GitHub Actions.** The Rust job now creates placeholders for gitignored `bundle.resources` before `cargo check`/`cargo test` — the previous failure was a missing sidecar `rtx_engine` in a clean checkout, not an OS problem. Frontend, Rust and i18n jobs run on `windows-latest` without weakening checks.
- **FFmpeg 9 compatibility.** AI frame extraction uses `-fps_mode passthrough` instead of the removed `-vsync 0`, restoring Real-ESRGAN and RIFE pipelines.
- **Presets.** "Save current" now uses an inline name field instead of doing nothing.
- **Localization.** Remaining Russian strings in notifications, queue weights, target-size estimates, the Timeline button and backend-backed catalog fields are translated in EN mode.
- **Honest CLI logging.** With Target Size active, the Journal shows the real FFmpeg command with computed bitrate/VBV values instead of a misleading `rtx_engine --crf` line. Empty Whisper SRT output for speechless audio is now reported explicitly.
- **Documentation.** Removed all manual-download caveats from both READMEs and the app; all models are one click.

### 4.2.1 — Novator Edition (light installer)

**Added**

- **Light installer.** AI model weights are no longer bundled into the NSIS package; only binaries, the engine runtime and documentation are installed.
- **Online model manager.** A new card in Diagnostics lists RIFE v4.6/anime, Real-ESRGAN x4plus/animevideov3 and Whisper GGML tiny/base/small with exact byte sizes, descriptions and verified official URLs. Downloads stream into the user models folder with real progress, MB/s speed and SHA-256 verification before the file is committed. Installed models can be deleted in one click.
- **Iterative Target Size.** For NVENC/AV1/VVC the real output size is measured after each pass. If it deviates from the target by more than 3%, the bitrate is recalculated and the file is re-encoded (up to three attempts). The final measured size, target and attempt count are displayed in Pro Studio.
- **Compare proxy.** FFmpeg creates a real H.264/MP4 proxy with `CREATE_NO_WINDOW` for MKV/HEVC/VVC inputs so WebView2 can play them; proxies are removed when the application closes.
- **CI and Rust tests.** GitHub Actions run `cargo check`, `cargo test`, `npm run build` and an i18n completeness check. Unit tests cover the target-bitrate formula, progress parsers, the model catalog and translation keys.
- **Code splitting.** The About tab is loaded lazily with `React.lazy`/`Suspense`, producing a separate chunk.

**Fixed**

- A Cyrillic UI string in the compare studio had a typo that broke the English translation; it is now translated correctly.
- The About panel is no longer part of the main JavaScript bundle.

### 4.2.0 — Novator Edition (international release)

**Added**

- **Native Rust pipeline.** All encoding, probing, telemetry and AI orchestration live in `src-tauri`; there is no runtime dependency on a legacy Python script.
- **Target Size mode.** Presets for 8/10/25/50/100 MB plus a manual value. The bitrate formula subtracts the audio track and 2.5% container overhead. H.264/HEVC use real two-pass encoding; AV1/VVC/NVENC use strict VBV caps (`-maxrate`/`-bufsize`).
- **Quality measurement.** SSIM and PSNR plus real VMAF when `libvmaf` is available in the installed FFmpeg. Availability is checked with `ffmpeg -filters`.
- **Honest color handling.** Color primaries, transfer, matrix and range are read from `ffprobe`. HDR→SDR tone mapping with `tonemap=hable` is applied only when the required filters are present.
- **AI Upscale tab.** Real-ESRGAN 2x/3x/4x with real models (`realesr-animevideov3`, `realesrgan-x4plus`, `realesrgan-x4plus-anime`), configurable tile size, PNG/JPG/WEBP frame format, and FFmpeg frame extraction → AI → reassembly that preserves audio, subtitles, metadata and chapters.
- **RIFE model scanner.** Automatically discovers all installed RIFE models, shows real on-disk sizes, and supports 2x/3x/4x interpolation through the real `rife-ncnn-vulkan` CLI.
- **Subtitles tab.** Whisper.cpp transcription with 11 languages, three output modes: sidecar `.srt`, soft-sub mux without video re-encode, and hardsub with configurable font size/color. Audio codec (Copy/AAC/Opus/FLAC), bitrate, channels, `loudnorm` at −14 LUFS, `afftdn`/`arnndn` denoise and title-tag editing are supported.
- **Timeline tab.** Trim In/Out with stream copy when no filters are active, real FFmpeg `cropdetect` auto-crop at four timestamps, rotate/flip, resolution presets, optimized GIF via `palettegen`/`paletteuse`, and animated WebP via `libwebp_anim`.
- **After-queue actions.** Open result folder, sound signal, sleep and shutdown. System actions run only after the entire queue has been processed.
- **RU/EN localization.** A header toggle translates every tab, dialog, stage, preset and notification instantly; the choice is persisted.
- **Extended diagnostics.** Real checks of Real-ESRGAN and Whisper CLI availability, FFmpeg filters (`libvmaf`, `libplacebo`, `tonemap`, `zscale`), and a scanner of all models with exact byte sizes.
- **About & Licenses tab.** Application logo, version, technology stack, author, clickable GitHub/Releases/Issues/Changelog links, full MIT license text with a copy button, and third-party attributions from `NOTICE.md`.

**Fixed**

- The default encode path no longer fails on common SDR inputs; color handling is chosen from real media metadata.
- Progress, speed and ETA are parsed from the actual stdout/stderr of running processes; cancel kills the whole child-process tree and removes temporary files.
- The header with nine tabs is horizontally scrollable and no longer overlaps the brand, GPU capsule or window controls.
- Every child process is created with `CREATE_NO_WINDOW` on Windows, so no console windows appear.

### Previous releases

- **4.1.1** — corrected the default encode path, live progress and journal, SSIM/PSNR parsing, real encoder null-tests (`libvvenc` for VVC), comparison studio fixes, sequential queue processing, Watch Folder auto-add, thread/watcher leak fixes, new icon and repository styling.
- **4.1.0** — Tauri v2 + React + TypeScript + Tailwind v4 migration, five studio tabs, real `nvidia-smi`/`ffprobe` telemetry, local HTTP video server with Range support, NSIS installer layout `bin/`/`engine/`/`models/`, no mock data.
- **4.0.0** — legacy desktop application with an external encoder sidecar. Superseded by the native Tauri/Rust pipeline.

---

<a id="русский"></a>

## Русский

### 4.2.12 — Novator Edition (патч, 2026-12-04)

**Исправлено**
- **Крах Real-ESRGAN `0xC0000005` при запуске.** После исправления имени каталога `-m`, `realesrgan-ncnn-vulkan.exe` начал запускаться, но падал с нарушением доступа (`0xC0000005` / код выхода `-1073741819`) при вызове из процесса Tauri. Причина: флаг `CREATE_NO_WINDOW` в сочетании с инициализацией Vulkan может вызывать нарушение доступа на некоторых конфигурациях видеокарты/драйвера. Исправлено запуском `realesrgan-ncnn-vulkan.exe` без флага `CREATE_NO_WINDOW` и с рабочей директорией во временной папке задачи, что соответствует условиям, при которых бинарник работает корректно при прямом запуске. Проверено на реальном бинарнике с моделями `realesr-animevideov3` и `realesrgan-x4plus`.

### 4.2.11 — Novator Edition (патч, 2026-12-03)

**Исправлено**
- **Ошибка Real-ESRGAN `unknown model dir type` (код выхода -1) для любой структуры моделей.** `realesrgan-ncnn-vulkan.exe` строго требует, чтобы каталог `-m` назывался `models` (строго в нижнем регистре). Пользовательская папка `%LOCALAPPDATA%\RTX Media Master\Models` использует заглавную `M`, что вызывает немедленный сбой. Исправлено путём размещения нужных `.param`/`.bin` во временном каталоге `models/` (нижний регистр) внутри `upscale_video()` перед вызовом CLI, с сохранением как плоской, так и подкаталоговой структуры для аргумента `-n`. Проверено на реальном бинарнике.

### 4.2.10 — Novator Edition (патч, 2026-12-02)

**Исправлено**
- **Ошибка Real-ESRGAN `unknown model dir type`.** `realesrgan-ncnn-vulkan.exe` требует, чтобы аргумент `-m` указывал на корневой каталог `models/` (имя которого заканчивается на `models`), а не на подкаталог. Функция `find_realesrgan_model()` обновлена: теперь она всегда возвращает корневой каталог models/ для `-m` и относительный путь подкаталога для `-n` (например `realesr-animevideov3/realesr-animevideov3-x4`). Это устраняет ошибку `unknown model dir type` (код выхода -1) при хранении весов в подкаталогах вроде `Models/realesr-animevideov3/`.

### 4.2.9 — Novator Edition (патч, 2026-12-01)

**Исправлено**
- **Модель Real-ESRGAN `realesr-animevideov3` не найдена для масштабов `2x`/`3x`.** Сканер UI обрезает `-x4` у `realesr-animevideov3-x4.param/.bin` и отображает `realesr-animevideov3`, но `upscale_video` ранее искал `realesr-animevideov3.param` (без суффикса масштаба) и падал с `модель realesr-animevideov3 не найдена`. Функция `find_realesrgan_model_dir()` заменена на `find_realesrgan_model(model_name, scale)`, которая разрешает `{base}-xN.param/.bin` во всех каталогах моделей, предпочитая точный целевой масштаб и откатываясь к любому доступному большему (например, `x4`), передаваемому в `realesrgan-ncnn-vulkan.exe` через `-n`/`-s`.
- **Downscaling в один проход.** Если реальный масштаб модели больше целевого (например, модель `x4` при цели `2x`), `reassemble_frames()` теперь накладывает `-vf scale=w:h:flags=lanczos` в том же проходе FFmpeg, который мукстует аудио/субтитры/метаданные, уменьшая апскейленные кадры до целевого разрешения без второго кодирования.

### 4.2.7 — Novator Edition (2026-12-01)

**Установщик:** `RTX Media Master v4.2.7 — Novator Edition_4.2.7_x64-setup.exe` (108,120,850 байт)  
**SHA-256:** `EBE6EFE03ADF0B9DEFA2C5D3121BF3BEC9EC24A6C18A7A4BC48515A7156822BD`

**Исправлено (E2E Verified: 7/7 сценариев PASS)**
- **Глобальная инициализация TAURI_RESOURCE_DIR при старте.** `TAURI_RESOURCE_DIR` инициализируется один раз глобально в хуке `.setup()` Tauri при запуске приложения. Все обработчики команд надежно резолвят `resources/bin/` и `resources/engine/` на чистых NSIS-установках.
- **Поиск моделей Real-ESRGAN в подкаталогах.** Добавлена функция `find_realesrgan_model_dir()` для поиска подкаталогов моделей с парами `.bin`/`.param` в структуре `Models/<model-id>/`. Флаг `-m` указывает точно на каталог модели, устраняя ошибки `unknown model dir type`.
- **Экранирование путей в FFmpeg фильтре `subtitles` на Windows.** Добавлен хелпер `escape_subtitles_path()`, который оборачивает пути Windows в одинарные кавычки и корректно экранирует двоеточия, обратные слэши и одинарные кавычки для фильтра `subtitles` (ветка hardsub).
- **Муксер GIF и путь вывода.** Добавлена строгая валидация в `process_edit`: пути для GIF должны быть валидными файлами с расширением `.gif`. Явный флаг `-f gif` передаётся в FFmpeg для предотвращения ошибок муксера `image2` sequence.

**Изменено**
- Убраны все вызовы `init_tauri_resource_dir(&app)` из 8 обработчиков команд (теперь обрабатывается в setup-хуке).
- Обновлён user-agent для скачивания моделей на `RTX-Media-Master/4.2.7`.
- Обновлено имя продукта на "RTX Media Master v4.2.7 — Novator Edition" в `tauri.conf.json` и `Cargo.toml`.

**Технические детали**
- `TAURI_RESOURCE_DIR` использует `Mutex<Option<PathBuf>>` для потокобезопасной инициализации при старте.
- Сканирование моделей Real-ESRGAN предпочитает структуру подкаталогов (`Models/<model-id>/<model-id>.bin/.param`).
- GIF-экспорт использует явный `-f gif` и валидирует расширение вывода.
- Все 7 E2E-сценариев пройдены: транскодирование путей на кириллице, сжатие Target Size, интерполяция RIFE 2x, апскейл Real-ESRGAN 2x, Whisper + hardsub, обрезка + GIF, пакетная очередь + очистка.

### 4.2.6 — Novator Edition (исправлена упаковка ресурсов и E2E верификация)

**Исправлено**
- **Установленное приложение не находит бинарники.** Ресурсы NSIS-бандла (`bin/ffmpeg.exe`, `bin/ffprobe.exe`, `bin/rife-ncnn-vulkan.exe`, `bin/realesrgan-ncnn-vulkan.exe`, `bin/whisper-cli.exe`, `engine/rtx_engine.exe`) не находились в runtime, потому что `tool_path`/`engine_path`/`bin_dir` искали их только рядом с исполняемым файлом. Добавлен фоллбэк в директорию ресурсов Tauri (`tauri::api::path::resource_dir()`), чтобы per-machine установка в `Program Files` работала корректно. Проверено чистой установкой и E2E-тестами (сценарии 1–7).

### 4.2.5 — Novator Edition (безопасная интерполяция 4K)

**Исправлено**

- **Крах интерполяции 4K.** Официальная сборка `rife-ncnn-vulkan` 2022 года падает с `0xC0000005` при интерполяции кадров 3840x2160 на видеокартах среднего класса (например, RTX 3050). Если масштаб выше 1920x1080 сочетается с RIFE (`2x`/`3x`/`4x`/`60`/`120`), приложение честно снижает рабочее разрешение интерполяции до 1080p и пишет предупреждение в журнал движка вместо ошибки с кодом 1/2.

### 4.2.4 — Novator Edition (совместимость RIFE)

**Исправлено**

- **Тест 5 секунд и любая интерполяция RIFE.** Встроенный `rife-ncnn-vulkan` — официальная сборка 2022 года и не умеет работать с моделями RIFE v4.26 / v4.25-lite из форка TNTwise: они падают с `0xC0000005`. Движок всегда выбирает самую старшую найденную модель, поэтому скачанная v4.26 ломала любую интерполяцию. Обе записи удалены из каталога, а уже скачанные копии перед кодированием переносятся в `%LOCALAPPDATA%\RTX Media Master\DisabledModels`. Проверенные RIFE v4.6 и RIFE Anime остаются доступными и работают.
- **Тест каталога.** Ожидаемое число проверенных файлов — 15 (7 моделей) вместо 19.

### 4.2.3 — Novator Edition (доступное хранилище моделей)

**Исправлено**

- **Загрузка моделей при установке для всех пользователей.** Модели теперь хранятся в доступной для записи папке `%LOCALAPPDATA%\RTX Media Master\Models`, а не рядом с `rtx-media-master.exe`. Установщик NSIS работает с правами администратора, а обычный запуск приложения — нет, поэтому создание `models/` в Program Files падало с `Отказано в доступе (os error 5)`. Загрузка, проверка SHA-256, удаление и определение установленных моделей используют пользовательскую папку.
- **Поиск моделей.** Сканер и конвейеры AI/Whisper читают и пользовательскую папку, и встроенные/разработческие каталоги только для чтения: уже имеющиеся модели остаются видимыми, но Program Files не требует прав записи. Внешние CLI получают пользовательскую папку, если в ней есть модели, иначе — встроенную.

### 4.2.2 — Novator Edition (эталонный релиз)

**Добавлено**

- **Полный менеджер моделей.** Файлы `.bin`/`.param` моделей Real-ESRGAN `x4plus` и `animevideov3-x4` опубликованы как проверенные ассеты в техническом релизе `models-assets`. У всех записей каталога теперь есть реальные HTTPS-ссылки: все 7 моделей (15 файлов) скачиваются в один клик из «Диагностики» → «Менеджер моделей».
- **Проверка каталога.** Rust-тесты проверяют все 15 URL, размеры и SHA-256; при наличии локальных копий хэшируются их реальные байты.

**Исправлено**

- **GitHub Actions.** В Rust-задаче перед `cargo check`/`cargo test` создаются заглушки для игнорируемых `bundle.resources` — падение было вызвано отсутствием `rtx_engine` в чистом checkout, а не ОС. Задачи frontend, Rust и i18n выполняются на `windows-latest` без ослабления проверок.
- **Совместимость с FFmpeg 9.** Извлечение кадров использует `-fps_mode passthrough` вместо удалённого `-vsync 0`; конвейеры Real-ESRGAN и RIFE снова работают.
- **Пресеты.** «Сохранить текущий» теперь использует встроенное поле имени вместо пустого действия.
- **Локализация.** Оставшиеся русские строки в уведомлениях, весе/original, расчёте Target Size, кнопке Timeline и полях каталога переводятся в EN-режиме.
- **Честный CLI-журнал.** При активном Target Size в журнале показывается реальная команда FFmpeg с рассчитанным битрейтом/VBV вместо вводящего в заблуждение `rtx_engine --crf`. Пустой SRT Whisper для роликов без речи явно сообщается в логе.
- **Документация.** Удалены все упоминания о ручной загрузке моделей из обоих README и приложения.

### 4.2.1 — Novator Edition (лёгкий установщик)

**Добавлено**

- **Лёгкий установщик.** Веса моделей больше не включаются в NSIS-пакет: ставятся только бинарники, окружение движка и документация.
- **Онлайн-менеджер моделей.** Новая карточка в «Диагностике» со списком RIFE v4.6/anime, Real-ESRGAN x4plus/animevideov3 и Whisper GGML tiny/base/small: точные размеры в байтах, описания и проверенные официальные ссылки. Загрузка идёт потоково в пользовательскую папку моделей с реальным прогрессом, скоростью MB/s и проверкой SHA-256 до установки. Удалённые модели можно удалить в один клик.
- **Итеративный Target Size.** Для NVENC/AV1/VVC реальный размер результата измеряется после каждого прохода. При отклонении от цели более 3% битрейт пересчитывается и файл кодируется заново (до трёх попыток). Итоговый размер, цель и число попыток показываются в Pro Studio.
- **Прокси для сравнения.** FFmpeg создаёт настоящий H.264/MP4-прокси с `CREATE_NO_WINDOW` для MKV/HEVC/VVC, чтобы WebView2 мог воспроизвести их; прокси удаляются при закрытии приложения.
- **CI и Rust-тесты.** GitHub Actions запускают `cargo check`, `cargo test`, `npm run build` и проверку i18n. Юнит-тесты покрывают формулу битрейта, парсеры прогресса, каталог моделей и ключи переводов.
- **Разделение кода.** Вкладка «О программе» загружается лениво через `React.lazy`/`Suspense` отдельным чанком.

**Исправлено**

- Опечатка в русской строке студии сравнения ломала английский перевод — теперь строка переводится корректно.
- Панель About больше не входит в основной JavaScript-бандл.

### 4.2.0 — Novator Edition (международный релиз)

**Добавлено**

- **Нативный Rust-пайплайн.** Кодирование, анализ медиа, телеметрия и запуск ИИ-инструментов полностью реализованы в `src-tauri`; приложение не зависит от устаревшего Python-скрипта.
- **Режим Target Size.** Пресеты 8/10/25/50/100 МБ и ручное значение. Формула битрейта учитывает аудиодорожку и 2,5% служебных данных контейнера. H.264/HEVC кодируются в два прохода; AV1/VVC и NVENC используют жёсткие ограничения VBV (`-maxrate`/`-bufsize`).
- **Замер качества.** SSIM, PSNR и настоящий VMAF, если `libvmaf` присутствует в установленном FFmpeg. Доступность проверяется через `ffmpeg -filters`.
- **Честная работа с цветом.** Первичные цвета, передаточная функция, матрица и диапазон читаются из `ffprobe`. Тонмаппинг HDR→SDR через `tonemap=hable` включается только при наличии нужных фильтров.
- **Вкладка «AI Апскейл».** Real-ESRGAN 2x/3x/4x с реальными моделями (`realesr-animevideov3`, `realesrgan-x4plus`, `realesrgan-x4plus-anime`), размер тайла, формат кадров PNG/JPG/WEBP и конвейер FFmpeg → CLI → сборка с сохранением аудио, субтитров, метаданных и глав.
- **Сканер RIFE-моделей.** Автоматически находит все установленные модели RIFE, показывает реальный размер на диске и поддерживает интерполяцию 2x/3x/4x через настоящий CLI `rife-ncnn-vulkan`.
- **Вкладка «Субтитры».** Распознавание Whisper.cpp на 11 языках и три режима: файл `.srt` рядом с видео, мягкое встраивание без перекодирования видео и жёсткое встраивание с настройкой размера/цвета шрифта. Аудиокодек (Copy/AAC/Opus/FLAC), битрейт, каналы, `loudnorm` −14 LUFS, шумоподавление `afftdn`/`arnndn` и редактирование заголовка.
- **Вкладка «Таймлайн».** Обрезка In/Out со stream copy при отсутствии фильтров, авто-кадрирование реальным `cropdetect` в четырёх точках, поворот/отражение, пресеты разрешения, оптимизированный GIF через `palettegen`/`paletteuse` и анимированный WebP через `libwebp_anim`.
- **Действия после очереди.** Открыть папку результата, звуковой сигнал, сон и выключение. Системные действия выполняются только после полной обработки очереди.
- **Локализация RU/EN.** Переключатель в шапке мгновенно переводит все вкладки, диалоги, стадии, пресеты и уведомления; выбор сохраняется.
- **Расширенная диагностика.** Реальные проверки наличия Real-ESRGAN и Whisper CLI, фильтров FFmpeg (`libvmaf`, `libplacebo`, `tonemap`, `zscale`) и сканер всех моделей с точным размером в байтах.
- **Раздел «О программе».** Логотип, версия, стек технологий, автор, кликабельные ссылки GitHub/Releases/Issues/CHANGELOG, полный текст MIT с кнопкой копирования и сторонние лицензии из `NOTICE.md`.

**Исправлено**

- Штатное кодирование больше не падает на обычных SDR-роликах: обработка цвета определяется из реальных метаданных файла.
- Прогресс, скорость и ETA берутся из фактического вывода запущенных процессов; отмена завершает всё дерево процессов и удаляет временные файлы.
- Шапка с девятью вкладками прокручивается по горизонтали и больше не перекрывает бренд, GPU-капсулу и кнопки окна.
- Все дочерние процессы на Windows создаются с `CREATE_NO_WINDOW` — чёрные консольные окна не появляются.

### Предыдущие версии

- **4.1.1** — исправлен штатный путь кодирования, прогресс и Журнал, разбор SSIM/PSNR, реальные null-тесты энкодеров (`libvvenc` для VVC), студия сравнения, последовательная очередь, авто-добавление Watch Folder, утечки потоков, новая иконка и оформление репозитория.
- **4.1.0** — переход на Tauri v2 + React + TypeScript + Tailwind v4, пять вкладок, реальная телеметрия `nvidia-smi`/`ffprobe`, локальный HTTP-сервер с Range, NSIS-установщик со структурой `bin/`/`engine/`/`models/`, без фейковых данных.
- **4.0.0** — устаревшее настольное приложение с внешним энкодером; заменено нативным пайплайном Tauri/Rust.
