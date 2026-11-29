<div align="center">
  <img src="docs/branding/app-icon.png" alt="RTX Media Master" width="180" />
  <h1>RTX Media Master</h1>
  <h3>v4.2 — Novator Edition</h3>
  <p>
    Локальная студия для интерполяции видео до 60/120 FPS, сжатия и реставрации.<br />
    Работает полностью офлайн: RIFE (ncnn-vulkan) + FFmpeg, без аккаунта и серверов.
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
    <img src="https://img.shields.io/badge/stack-Tauri%202%20%C2%B7%20React%20%C2%B7%20Rust-10B981?style=flat-square" alt="Stack" />
    <img src="https://img.shields.io/github/last-commit/xzktotobro1-ui/media-compilator-master?style=flat-square&color=6f42c1" alt="Last commit" />
  </p>
</div>

![Очередь и сжатие](docs/screenshots/01-queue.png)

## Что умеет

- Поднимать частоту кадров через **RIFE 2x/3x** (60/120 FPS) на Vulkan-видеокарте.
- Сжимать в H.264, HEVC, AV1 и VVC с аппаратными кодеками NVIDIA или программным фолбэком.
- Реставрировать видео цепочкой `bwdif → hqdn3d → CAS`.
- Сжимать под **точный целевой размер** (8/10/25/50/100 МБ или вручную): формула с учётом аудио и 2,5% оверхеда, двухпроходное кодирование или строгий VBV.
- Реально измерять качество: SSIM/PSNR и VMAF через `ffmpeg`, а не «на глаз».
- Передавать настоящие цветовые метаданные из `ffprobe`; при включённом HDR→SDR используется `tonemap=hable`, только если фильтр реально есть в сборке FFmpeg.
- Апскейлить через **Real-ESRGAN** (2x/3x/4x) и интерполировать через **RIFE** с реальным сканером моделей: движок показывает найденные `.bin/.param` и их размер на диске.
- Создавать субтитры через **whisper.cpp**: язык, три режима (`.srt`, мягкая встройка, жёсткая встройка), аудиокодек/битрейт/каналы, loudnorm и шумоподавление — всё через реальные процессы с честным прогрессом.
- Резать видео по In/Out с stream copy (если нет фильтров), автоматически находить поля через `cropdetect`, поворачивать/отражать, менять разрешение и делать GIF/WebP с настоящей палитрой.
- После очереди: открыть папку, звук, сон или выключение — системные команды выполняются только когда очередь полностью опустела.
- Переключать язык интерфейса RU/EN прямо в шапке — переведены все вкладки и диалоги.
- Показывать в диагностике реальные проверки инструментов, фильтров `libvmaf`/`libplacebo` и все модели из `models/` с точным размером на диске.
- Открывать раздел «О программе»: стек, автор, ссылки на GitHub, полный текст MIT и лицензии третьих лиц из `NOTICE.md`.
- Показывать только настоящие данные: `ffprobe`, `nvidia-smi`, `ffmpeg -encoders`, `sysinfo`.

<table>
  <tr>
    <td align="center"><b>Хорошо подходит</b></td>
    <td align="center"><b>Не подходит</b></td>
  </tr>
  <tr>
    <td>Долгие рендеры, архивация, подготовка видео для Telegram/Discord, пакетная обработка папки</td>
    <td>Онлайн-стриминг, полноценный монтаж таймлайна, работа без локального GPU</td>
  </tr>
</table>

## Screenshots

![Студия сравнения: original / result](docs/screenshots/02-compare.png)

![Диагностика: GPU, энкодеры, компоненты, паспорт системы](docs/screenshots/03-diagnostics.png)

![Пресеты и Watch Folder](docs/screenshots/04-presets.png)

![Журнал движка и CLI](docs/screenshots/05-journal.png)

## Принцип: только реальные данные

- Метаданные видео — реальный `ffprobe -v quiet -print_format json -show_format -show_streams`; при ошибке показывается причина.
- Телеметрия GPU — реальный опрос `nvidia-smi`; если датчика нет, честно выводится `N/A`.
- Матрица кодеков строится реальными null-тестами `ffmpeg`, а не списком «на всякий случай».
- Прогресс, скорость и ETA парсятся только из вывода запущенного `rtx_engine`.
- Никаких `Math.random()`, захардкоженных «RTX 4090 / 45°C» и симуляции прогресса.
- Все внешние процессы запускаются с `CREATE_NO_WINDOW`: чёрные консольные окна не появляются.
- Паспорт системы берётся нативным крейтом `sysinfo` и прямым `nvidia-smi`; `powershell.exe` на старте не используется.

## How it works

1. Добавьте видео — приложение читает метаданные через `ffprobe` и показывает длительность, разрешение, FPS, кодек, битрейт и размер.
2. Выберите пресет или настройте кодек/профиль/CRF в док-баре.
3. Нажмите **Старт** — GUI запускает sidecar `engine/rtx_engine.exe` с путями к `ffmpeg`, `ffprobe`, RIFE и моделям.
4. Прогресс идёт из stdout движка; по завершении файл убирается из очереди и запускается следующий.

## Install

1. Скачайте установщик из [последнего релиза](https://github.com/xzktotobro1-ui/media-compilator-master/releases/latest).
2. Запустите `setup.exe` — он предложит папку установки (нужны права администратора).
3. Рядом с `rtx-media-master.exe` будет аккуратная структура: `bin/`, `engine/`, `models/`.
4. Для RIFE нужен GPU с Vulkan и модель `rife-v4.6`; NVENC необязателен — есть программный фолбэк.

## Сборка из исходников

Нужны **Node.js 20+**, **Rust/Cargo**, **PyInstaller**, **NSIS** (устанавливается Tauri при первой сборке).

```powershell
cd rtx-media-master
npm install
npm run build
npm run tauri build
```

Готовый установщик появится в `src-tauri/target/release/bundle/nsis/`.

## Честные ограничения

- движок принудительно получает `--no-color-metadata` из-за бага `zscale` в исходнике v3.5; конвертация цветовых метаданных отключена;
- AV1 на RTX 3050 работает через `libsvtav1` (аппаратный `av1_nvenc` не проходит null-тест), VVC — программный `libvvenc`;
- WebView2 надёжно играет MP4/H.264; MKV/HEVC зависит от системных кодеков;
- в репозитории остались устаревшие WPF-исходники `src/Gui` и старый `build.ps1` под WiX MSI;
- `src/rtx_media_master_v35.py` повреждён (весь код в одной строке), поэтому пересобрать движок с исправлением `zscale` из него нельзя.

## Документация

- [История изменений](CHANGELOG.md)
- [Сборка](docs/BUILD.md)
- [План развития](docs/ROADMAP.md)
- [Как участвовать](CONTRIBUTING.md)
- [Политика безопасности](SECURITY.md)
- [Лицензия](LICENSE)
