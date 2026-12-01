<p align="center">
  <img src="../docs/branding/app-icon.png" alt="RTX Media Master" width="120" />
</p>

# RTX Media Master v4.2.7 — Novator Edition

Десктопная студия видео на **Tauri 2 + React 19 + TypeScript + Rust**. Оркестрация процессов, мониторинг и вызовы инструментов реализованы нативно в `src-tauri`, без устаревшего Python-слоя.

## v4.2.7 — Новые исправления (E2E Verified: 7/7 PASS)
- **Глобальная инициализация `TAURI_RESOURCE_DIR`** — один раз в хуке `.setup()` при запуске; все хендлеры надежно резолвят `resources/bin/` и `resources/engine/` на чистых NSIS-установках.
- **Real-ESRGAN: поиск моделей в подкаталогах** — `find_realesrgan_model_dir()` находит модели в `Models/<model-id>/`; флаг `-m` указывает на точный каталог, устранена ошибка `unknown model dir type`.
- **FFmpeg `subtitles`: экранирование путей на Windows** — `escape_subtitles_path()` оборачивает пути в одинарные кавычки, экранирует `:`, `\`, `'`.
- **GIF-экспорт: явный муксер `-f gif`** — строгая валидация `.gif` пути + принудительный `-f gif`, предотвращаем ошибки `image2` sequence.

### E2E-верификация (7/7 PASS)
1. Cyrillic path transcode ✅
2. Target Size ≤8 MB ✅
3. RIFE 2× (30→60 FPS) ✅
4. Real-ESRGAN 2× (640×360→1280×720) ✅
5. Whisper + hardsub ✅
6. Trim 2s–7s + GIF ✅
7. Batch queue (3 files) + cleanup ✅

## Что внутри

- **Очередь** — drag & drop, метаданные из `ffprobe`, VFR-бейдж, Target Size (8/10/25/50/100 МБ или вручную), CRF/CQ, обрезка In/Out, последовательная обработка.
- **Сравнение** — два локальных видеопотока, шторка, зум, покадровая перемотка, SSIM/PSNR/VMAF через `ffmpeg`.
- **Диагностика** — GPU из `nvidia-smi`, реальные null-тесты энкодеров, проверки CLI/фильтров, сканер моделей с точным размером на диске и онлайн-менеджер моделей со скачиванием, скоростью и проверкой SHA-256.
- **Пресеты и Watch Folder** — пользовательские пресеты, импорт/экспорт JSON, авто-добавление файлов через `notify`.
- **AI Апскейл** — Real-ESRGAN 2x/3x/4x и интерполяция RIFE с реальными моделями из `%LOCALAPPDATA%\RTX Media Master\Models`.
- **Субтитры** — whisper.cpp, 11 языков, режимы `.srt` / софтсабы / хардсабы, аудио-кодеки и фильтры.
- **Таймлайн** — Trim со stream copy, Auto-Crop через `cropdetect`, поворот/масштаб, GIF и WebP.
- **О программе** — логотип, стек, автор, ссылки на GitHub, MIT-лицензия и NOTICE.
- RU/EN-переключатель в шапке переводит весь интерфейс мгновенно.

## Разработка

```powershell
npm install
npm run tauri dev
```

Проверки перед PR:

```powershell
cargo check --manifest-path src-tauri/Cargo.toml
npm.cmd run build
```

## Сборка

```powershell
npm.cmd run build
npm.cmd run tauri build
```

Инсталлятор: `src-tauri/target/release/bundle/nsis/RTX Media Master v4.2.7 — Novator Edition_4.2.7_x64-setup.exe` (лёгкий — без весов моделей).

## Установка

- Режим **currentUser** (per-user) — **не требует прав администратора**.
- Бинарники: `resources/bin/` (`ffmpeg.exe`, `ffprobe.exe`, `rife-ncnn-vulkan.exe`, `realesrgan-ncnn-vulkan.exe`, `whisper-cli.exe`, DLL, `vcomp140.dll`) и `resources/engine/` (`rtx_engine.exe`, `_internal/`).
- Модели: `%LOCALAPPDATA%\RTX Media Master\Models\` (RIFE, Real-ESRGAN, Whisper GGML) — скачиваются менеджером моделей.
- Тихая установка:
  ```powershell
  .\RTX_Media_Master_v4.2.7_setup.exe /S /D=%LOCALAPPDATA%\RTX_Media_Master
  ```
- Все дочерние процессы запускаются с `CREATE_NO_WINDOW`.

## Размещение файлов после установки (currentUser / per-user)

- `bin/` — `ffmpeg.exe`, `ffprobe.exe`, `rife-ncnn-vulkan.exe`, `realesrgan-ncnn-vulkan.exe`, `whisper-cli.exe`, DLL, `vcomp140.dll`;
- `engine/` — `rtx_engine.exe` и `_internal/`;
- `%LOCALAPPDATA%\RTX Media Master\Models\` — создаётся менеджером моделей (RIFE, Real-ESRGAN, Whisper GGML); в установщик не входит.

Rust ищет инструменты относительно каталога исполняемого файла, модели — в пользовательском каталоге. Установка **не требует прав администратора** (currentUser). Все дочерние процессы запускаются с `CREATE_NO_WINDOW`.

## Честные ограничения

- AV1 на RTX 3050 работает программно (`libsvtav1`), VVC — программный `libvvenc`;
- WebView2 надёжно воспроизводит MP4/H.264, остальные кодеки для сравнения получают реальный H.264-прокси;
- Target Size использует VBV/two-pass с итеративным повтором и может недобрать размер на простых сценах — итоговый размер измеряется и показывается;
- таймлайн не заменяет полноценный видеомонтаж.
