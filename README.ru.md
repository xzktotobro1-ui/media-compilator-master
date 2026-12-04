[English](README.md) | [Русский](README.ru.md)

<div align="center">
  <img src="docs/branding/app-icon.png" alt="RTX Media Master" width="180" />
  <h1>RTX Media Master</h1>
  <h3>v4.2.12 — Novator Edition</h3>
  <p>
    Локальная студия видео на нативном Rust: интерполяция RIFE 60/120 FPS, сжатие под точный размер,
    AI-апскейл Real-ESRGAN, субтитры Whisper.cpp, монтажная обрезка и реставрация.<br />
    Полностью офлайн, без аккаунтов и серверов. Только реальные данные из процессов и файлов.<br />
    В v4.2.8: исправлена сборка кадров RIFE/Real-ESRGAN с форматом JPG (`detect_frame_ext`) — FFmpeg
    теперь собирает видео из реальных `.png`-кадров вывода инструмента, а не предполагает формат
    входных кадров. Все 7 E2E-сценариев пройдены.
  </p>
  <p>
    <strong>v4.2.11 патч:</strong> исправление каталога Real-ESRGAN `-m` — `upscale_video()` теперь
    размещает веса модели во временном каталоге `models/` (строго в нижнем регистре, как требует
    `realesrgan-ncnn-vulkan.exe`) и передаёт правильный плоский или подкаталогический аргумент `-n`,
    устраняя ошибку `unknown model dir type` (код выхода -1) для любой структуры моделей.
  </p>
  <p>
    <strong>v4.2.12 патч:</strong> исправлен сбой Real-ESRGAN `0xC0000005` при запуске —
    `realesrgan-ncnn-vulkan.exe` теперь запускается без флага `CREATE_NO_WINDOW` (инициализация
    Vulkan может вызвать нарушение доступа при скрытом окне на некоторых конфигурациях GPU/драйвера)
    и работает из временной папки задачи, что соответствует условиям корректной работы при прямом
    запуске бинарника.
  </p>
  <p>
    <a href="https://github.com/xzktotobro1-ui/media-compilator-master/releases/latest">Скачать</a> ·
    <a href="#установка">Установка</a> ·
    <a href="#как-это-работает">Как это работает</a> ·
    <a href="#скриншоты">Скриншоты</a> ·
    <a href="CHANGELOG.md">История изменений</a> ·
    <a href="CONTRIBUTING.md">Участие</a>
  </p>
  <p>
    <img src="https://img.shields.io/github/v/release/xzktotobro1-ui/media-compilator-master?style=flat-square&color=00A8E8" alt="Релиз" />
    <img src="https://img.shields.io/github/downloads/xzktotobro1-ui/media-compilator-master/total?style=flat-square&color=2ea043" alt="Загрузки" />
    <img src="https://img.shields.io/badge/license-MIT-2ea043?style=flat-square" alt="Лицензия" />
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078d4?style=flat-square" alt="Платформа" />
    <img src="https://img.shields.io/badge/stack-Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React-10B981?style=flat-square" alt="Стек" />
    <img src="https://img.shields.io/github/last-commit/xzktotobro1-ui/media-compilator-master?style=flat-square&color=6f42c1" alt="Последний коммит" />
  </p>
</div>

![Очередь и Target Size](docs/screenshots/01-queue.png)

## Что умеет

- **Нативный конвейер Rust.** Оркестрация ffmpeg, ffprobe, RIFE, Real-ESRGAN и Whisper.cpp целиком в `src-tauri`; Python-слой больше не используется.
- **Интерполяция и сжатие.** RIFE 2x/3x (60/120 FPS) на Vulkan, кодеки H.264/HEVC/AV1/VVC с аппаратными вариантами и программным фолбэком.
- **Точный размер файла.** Пресеты 8/10/25/50/100 МБ или ручной ввод; битрейт считается в Rust с учётом аудио и 2,5% оверхеда; двухпроходное кодирование или строгий VBV (`-maxrate`/`-bufsize`). Размер реально измеряется и при отклонении более 3% выполняется повторное кодирование с пересчитанным битрейтом; итоговый размер показывается в интерфейсе.
- **Онлайн-менеджер моделей.** Лёгкий установщик больше не включает веса моделей. Модели RIFE, Real-ESRGAN и Whisper GGML скачиваются с проверенных официальных URL с реальным прогрессом, скоростью MB/s и проверкой SHA-256; для моделей без официальной ссылки это честно сообщается, удаление — в один клик.
- **Прокси для сравнения.** MKV/HEVC/VVC получают настоящий H.264/MP4-прокси через ffmpeg с `CREATE_NO_WINDOW`, чтобы WebView2 мог воспроизвести их; прокси удаляются при закрытии приложения.
- **Объективное качество.** SSIM/PSNR и VMAF измеряются реальными фильтрами `ffmpeg`; наличие `libvmaf` проверяется через `ffmpeg -filters`.
- **Цвет и HDR.** Настоящие теги из `ffprobe`; HDR→SDR через `tonemap=hable` применяется только если фильтры доступны в сборке FFmpeg.
- **AI-апскейл.** Real-ESRGAN 2x/3x/4x с tile-size и выбором формата кадров, RIFE 2x/3x/4x, сканер моделей в пользовательской папке `%LOCALAPPDATA%\RTX Media Master\Models` с точным размером на диске.
- **Субтитры.** whisper.cpp: 11 языков, `.srt`, мягкая и жёсткая встройка, аудиокодек/битрейт/каналы, `loudnorm -14 LUFS`, `afftdn`/`arnndn`, заголовок и шрифт.
- **Таймлайн.** Обрезка In/Out со stream copy при отсутствии фильтров, Auto-Crop через `cropdetect`, поворот/отражение, масштаб до 4K, GIF (`palettegen`/`paletteuse`) и анимированный WebP.
- **Реальные данные.** Метаданные из `ffprobe`, GPU из `nvidia-smi`, энкодеры из реальных null-тестов, система из `sysinfo`, размеры и хэши моделей из реальных файлов. Никаких моков и фейкового прогресса.
- **CI и тесты.** GitHub Actions запускают `cargo check`, `cargo test`, `npm run build` и проверку полноты i18n; Rust-тесты покрывают формулу битрейта, парсеры прогресса, каталог моделей и ключи переводов.
- **RU/EN.** Переключатель языка в шапке; все вкладки и диалоги переводятся мгновенно, выбор сохраняется.
- **Диагностика и About.** Проверки инструментов, фильтров и моделей; стек, автор, ссылки на GitHub, MIT License и лицензии третьих лиц из `NOTICE.md`.
- **Нет консольных окон.** Все дочерние процессы запускаются с `CREATE_NO_WINDOW`.
- **Исправления v4.2.8 (проверены E2E).** Сборка кадров RIFE/Real-ESRGAN с форматом JPG (`detect_frame_ext`) — FFmpeg читает реальные `.png`-кадра вывода вместо предполагаемого формата входа.

<table>
  <tr>
    <td align="center"><b>Подходит</b></td>
    <td align="center"><b>Не подходит</b></td>
  </tr>
  <tr>
    <td>Пакетная обработка, архивация, подготовка видео для Telegram/Discord, долгие офлайн-рендеры</td>
    <td>Онлайн-стриминг, полноценный монтаж таймлайна, работа без локального GPU</td>
  </tr>
</table>

## Скриншоты

![Студия сравнения](docs/screenshots/02-compare.png)

![Диагностика](docs/screenshots/03-diagnostics.png)

![Пресеты](docs/screenshots/04-presets.png)

![AI Апскейл](docs/screenshots/05-ai-upscale.png)

![Субтитры](docs/screenshots/06-subtitles.png)

![Таймлайн](docs/screenshots/07-timeline.png)

![О программе](docs/screenshots/08-about.png)

![Журнал](docs/screenshots/09-journal.png)

## Как это работает

1. Добавьте видео — `ffprobe` вернёт длительность, разрешение, FPS, кодек, битрейт и размер.
2. Выберите пресет или настройте Target Size, кодек, CRF, AI-модель, субтитры и таймлайн.
3. Нажмите **Старт** — Rust запускает реальные процессы с `CREATE_NO_WINDOW` и передаёт им аргументы.
4. Прогресс, скорость и ETA парсятся из stdout/stderr; по завершении файл убирается из очереди и запускается следующий.

## Установка

1. Скачайте установщик из [последнего релиза](https://github.com/xzktotobro1-ui/media-compilator-master/releases/latest).
2. Запустите `setup.exe` — **режим currentUser (per-user), права администратора не требуются**.
3. Бинарники располагаются в `resources/bin/` (`ffmpeg.exe`, `ffprobe.exe`, `rife-ncnn-vulkan.exe`, `realesrgan-ncnn-vulkan.exe`, `whisper-cli.exe`, DLL, `vcomp140.dll`) и `resources/engine/` (`rtx_engine.exe`, `_internal/`); установщик компактный, веса моделей не включаются.
4. Откройте **Диагностика → Менеджер моделей** и скачайте нужные модели RIFE, Real-ESRGAN или Whisper. Каждая загрузка проверяется по SHA-256 до установки. Модели хранятся в `%LOCALAPPDATA%\RTX Media Master\Models\`.
5. Для RIFE/Real-ESRGAN нужен GPU с Vulkan; NVENC необязателен — есть программный фолбэк.

## Сборка из исходников

Нужны **Node.js 20+**, **Rust/Cargo** и **NSIS** (устанавливается Tauri при первой сборке).

```powershell
cd rtx-media-master
npm install
npm run build
npm run tauri build
```

Готовый установщик: `src-tauri/target/release/bundle/nsis/`.

## Ограничения

- AV1 на RTX 3050 работает через `libsvtav1`: аппаратный `av1_nvenc` не проходит null-тест. VVC — программный `libvvenc`.
- WebView2 надёжно воспроизводит MP4/H.264; остальные кодеки для сравнения перекодируются в настоящий H.264-прокси — это занимает время и место на диске.
- Реализована обрезка и базовые трансформации, а не полноценный видеоредактор с таймлайном.
- Target Size использует VBV/двухпроходный битрейт с итеративным повтором: на простых клипах возможен недобор из-за сложности контента, но итоговый размер всегда измеряется и отображается.
- Все модели каталога, включая ncnn-веса Real-ESRGAN, опубликованы как проверенные ассеты в техническом релизе `models-assets` и скачиваются в один клик из «Диагностики» → «Менеджер моделей».

## Документация

- [История изменений](CHANGELOG.md)
- [Сборка](docs/BUILD.md)
- [План развития](docs/ROADMAP.md)
- [Участие](CONTRIBUTING.md)
- [Безопасность](SECURITY.md)
- [Лицензия](LICENSE)
