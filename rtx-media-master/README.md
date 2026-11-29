<p align="center">
  <img src="../docs/branding/app-icon.png" alt="RTX Media Master" width="120" />
</p>

# RTX Media Master v4.2.0 — Novator Edition

Десктопная студия видео на **Tauri 2 + React 19 + TypeScript + Rust**. Оркестрация процессов, мониторинг и вызовы инструментов реализованы нативно в `src-tauri` — без dependence on legacy Python-скриптов.

## Что внутри

- **Очередь** — drag & drop, метаданные из `ffprobe`, VFR-бейдж, Target Size (8/10/25/50/100 МБ или вручную), CRF/CQ, обрезка In/Out, последовательная обработка.
- **Сравнение** — два локальных видеопотока, шторка, зум, покадровая перемотка, SSIM/PSNR/VMAF через `ffmpeg`.
- **Диагностика** — GPU из `nvidia-smi`, реальные null-тесты энкодеров, проверки CLI/фильтров и сканер моделей с точным размером на диске.
- **Пресеты и Watch Folder** — пользовательские пресеты, импорт/экспорт JSON, авто-добавление файлов через `notify`.
- **AI Апскейл** — Real-ESRGAN 2x/3x/4x и интерполяция RIFE с реальными моделями из `models/`.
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

Инсталлятор: `src-tauri/target/release/bundle/nsis/RTX Media Master v4.2 — Novator Edition_4.2.0_x64-setup.exe`.

## Размещение файлов после установки

- `bin/` — `ffmpeg.exe`, `ffprobe.exe`, `rife-ncnn-vulkan.exe`, `realesrgan-ncnn-vulkan.exe`, `whisper-cli.exe`, DLL и `vcomp140.dll`;
- `engine/` — `rtx_engine.exe` и `_internal/`;
- `models/` — модели RIFE, Real-ESRGAN и GGML-модели Whisper.

Rust ищет инструменты относительно каталога исполняемого файла. Все дочерние процессы запускаются с `CREATE_NO_WINDOW`.

## Честные ограничения

- AV1 на RTX 3050 работает программно (`libsvtav1`), VVC — программный `libvvenc`;
- WebView2 надёжно воспроизводит MP4/H.264, MKV/HEVC зависят от системных кодеков;
- Target Size использует VBV/two-pass и может недобрать размер на простых сценах;
- таймлайн не заменяет полноценный видеомонтаж.
