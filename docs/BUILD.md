# Сборка из исходников (v4.2.10)

RTX Media Master — приложение на **Tauri 2 + React 19 + TypeScript + Rust**. Вся оркестрация обработки видео выполняется нативным Rust-кодом в `src-tauri`; внешние утилиты запускаются как дочерние процессы без консольных окон.

## Требования

- Windows 10/11 (x64).
- Node.js 22+ и npm.
- Rust toolchain (stable) через [rustup](https://rustup.rs/).
- WebView2 Runtime (обычно уже установлен в Windows 11).
- Git.
- Tauri самостоятельно подготовит makensis при первой сборке NSIS-бандла.

## Локальные ресурсы

Исполняемые файлы и модели не хранятся в Git. Перед сборкой положите их в `rtx-media-master/src-tauri/binaries/`:

- `ffmpeg-x86_64-pc-windows-msvc.exe`, `ffprobe-x86_64-pc-windows-msvc.exe`
- `rife-ncnn-vulkan-x86_64-pc-windows-msvc.exe`
- `realesrgan-ncnn-vulkan-x86_64-pc-windows-msvc.exe`
- `whisper-cli.exe` и DLL-библиотеки whisper.cpp
- `rtx_engine-x86_64-pc-windows-msvc.exe` и его `_internal/`

Начиная с v4.2.5 веса моделей **не включаются в установщик**: `models/` отсутствует в `bundle.resources`. Модели RIFE, Real-ESRGAN и Whisper GGML скачиваются пользователем через «Диагностика → Менеджер моделей» с проверкой SHA-256. Для локальной разработки модели можно положить в `rtx-media-master/src-tauri/binaries/models/` — сканер видит этот каталог только для чтения.

При сборке `tauri.conf.json` раскладывает бинарники по категориям `resources/bin/` и `resources/engine/` (внутри NSIS-бандла). Скачанные модели попадают в пользовательский каталог `%LOCALAPPDATA%\RTX Media Master\Models`, который создаётся менеджером моделей при первом скачивании. Установка в режиме **currentUser** не требует прав администратора.

## Разработка

```powershell
cd rtx-media-master
npm install
npm run tauri dev
```

## Продукционная сборка

```powershell
cd rtx-media-master
npm run build
npm run tauri build
```

Готовый установщик появится по пути:

```
rtx-media-master/src-tauri/target/release/bundle/nsis/RTX Media Master v4.2.10 — Novator Edition_4.2.10_x64-setup.exe
```

Проверка перед коммитом:

```powershell
cd rtx-media-master/src-tauri
cargo check
cd ..
npm run build
```

## Структура установки (currentUser / per-user)

```
rtx-media-master.exe
resources\bin\      ffmpeg.exe, ffprobe.exe, rife-ncnn-vulkan.exe, realesrgan-ncnn-vulkan.exe, whisper-cli.exe, DLL, vcomp140.dll
resources\engine\   rtx_engine.exe, _internal\
%LOCALAPPDATA%\RTX Media Master\Models\   RIFE, Real-ESRGAN, Whisper GGML (создаётся менеджером моделей)
```

Все проверки (GPU, энкодеры, модели, фильтры) выполняются реальными системными вызовами. Если компонент отсутствует, интерфейс честно показывает `N/A` или `не найден`.
