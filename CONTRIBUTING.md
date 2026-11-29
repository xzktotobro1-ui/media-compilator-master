# Как участвовать

Спасибо за интерес к RTX Media Master. Проект живёт на Windows и использует Tauri 2 + React 19 + TypeScript + Rust.

## Что нужно для разработки

- Windows 10/11 x64
- Node.js 22+
- Rust stable (cargo)
- WebView2 Runtime
- Git

Локальные бинарники и модели (`ffmpeg`, `ffprobe`, `rife-ncnn-vulkan`, `realesrgan-ncnn-vulkan`, `whisper-cli`, GGML/Real-ESRGAN/RIFE-модели, `rtx_engine`) должны лежать в `rtx-media-master/src-tauri/binaries/`. Они намеренно не хранятся в Git.

## Быстрый старт

```powershell
cd rtx-media-master
npm install
npm run tauri dev
```

## Проверки перед Pull Request

```powershell
cd rtx-media-master\src-tauri
cargo check
cd ..
npm.cmd run build
npm.cmd run tauri build
```

Дополнительно:

- не добавляйте мок-данные, фейковый прогресс или захардкоженную телеметрию;
- все внешние процессы должны запускаться с `CREATE_NO_WINDOW`;
- прогресс и логи должны приходить из реального stdout/stderr через Tauri-события;
- отмена должна завершать дерево процессов и очищать временные файлы;
- новые строки интерфейса добавляйте сразу в RU/EN-словарь `src/i18n.ts`.

## Pull Request

1. Создайте ветку от `main`.
2. Опишите проблему или feature в Issue.
3. Приложите скриншот и вывод `cargo check` / `npm.cmd run build`, если менялся код.
4. Убедитесь, что инсталлятор NSIS собирается и запускается.

## Сообщения об ошибках

Используйте шаблон Issue. Указывайте версию 4.2.0, тип установки (NSIS setup), ОС, GPU и содержимое вкладки «Журнал».
