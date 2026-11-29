<p align="center">
  <img src="../docs/branding/app-icon.png" alt="RTX Media Master" width="120" />
</p>

# RTX Media Master v4.1 — Novator Edition

Десктопная студия перекодирования видео на Tauri v2 + React + TypeScript. Тяжёлую работу выполняет headless-движок `rtx_engine` (Python/PyInstaller) вместе с `ffmpeg`, `ffprobe` и `rife-ncnn-vulkan`.

## Что внутри

- **Очередь** — Drag & Drop видеофайлов, метаданные из `ffprobe`, VFR-бейдж, обрезка, тест 5 секунд, последовательная обработка.
- **Сравнение** — два локальных видеопотока через встроенный HTTP-сервер с Range-запросами, шторка, зум, покадровая перемотка, SSIM/PSNR через `ffmpeg`.
- **Диагностика** — GPU-телеметрия из `nvidia-smi`, реальные null-тесты энкодеров, статус компонентов, паспорт системы (`sysinfo`).
- **Пресеты и Watch Folder** — пользовательские пресеты, импорт/экспорт JSON, авто-добавление новых файлов через `notify`.
- **Журнал** — поток stdout/stderr движка, фильтры, поиск, экспорт, CLI-команда с реальными путями.

## Разработка

```powershell
npm install
npm run tauri dev
```

## Сборка

```powershell
npm run build
npm run tauri build
```

Готовый установщик: `src-tauri/target/release/bundle/nsis/`.

## Runtime-раскладка

Рядом с `rtx-media-master.exe` установщик размещает:

```
bin/      ffmpeg.exe, ffprobe.exe, rife-ncnn-vulkan.exe, vcomp140.dll
engine/   rtx_engine.exe, _internal/
models/   rife-v4.6/
```

Rust ищет инструменты относительно каталога исполняемого файла.

## Ограничения

- `rtx_engine` всегда запускается с `--no-color-metadata`: встроенная zscale-цепочка падает на SDR-входе (`no path between colorspaces`).
- VVC кодируется программным `libvvenc`; AV1 на RTX 3050 — программным `libsvtav1` (аппаратный `av1_nvenc` недоступен).
- Сравнение в WebView2 надёжно для MP4/H.264; MKV/HEVC зависит от системных кодеков.
- Исходник движка `../src/rtx_media_master_v35.py` повреждён (код без переводов строк), поэтому движок используется как готовый sidecar.
