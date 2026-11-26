# Снежок — запуск по шагам

Коротко, с учётом уже пройденного опыта GitHub.

## 1. Создайте репозиторий

github.com → **+ → New repository** → имя `snezhok` → **Public** →
**Create repository**.

## 2. Загрузите исходники (важно: с папками!)

**Add file → Upload files** и **перетащите мышкой** из Проводника папки:

- `crates` — весь код (внутри `snow-core` и `snow-app` с иконками);
- `scripts` — вспомогательные скрипты (для сборки не нужны, но пусть
  будут);
- файлы `Cargo.toml`, `Cargo.lock`, `LICENSE`, `README.md`, `.gitignore`.

Затем нажмите **Commit changes**.

## 3. Создайте workflow прямо на сайте

Папка `.github` скрытая — перетаскиванием её не взять (проверено).
Проще создать файл в редакторе GitHub:

1. **Add file → Create new file**.
2. Имя файла (папки создадутся сами):
   ```
   .github/workflows/build.yml
   ```
3. Содержимое — скопируйте из локального файла
   `snezhok\.github\workflows\build.yml` (или возьмите из корня этого
   репозитория на GitHub после п. 4).
4. **Commit changes**.

```yaml
name: Build (Windows)

on:
  push:
    branches: [main, master]
  workflow_dispatch:

jobs:
  build:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4

      - uses: dtolnay/rust-toolchain@stable

      - uses: swatinem/rust-cache@v2

      - name: Tests (snow-core)
        run: cargo test -p snow-core

      - name: Build release exe
        run: cargo build --release -p snow-app

      - name: Collect artifacts
        shell: pwsh
        run: |
          New-Item -ItemType Directory -Force artifacts | Out-Null
          Copy-Item target/release/snezhok.exe artifacts/

      - uses: actions/upload-artifact@v4
        with:
          name: snezhok-windows
          path: artifacts/*
```

## 4. Дождитесь сборки и заберите exe

1. Вкладка **Actions** → **Build (Windows)** → зелёная галочка
   (~5–10 минут, снежок собирается быстрее MeowMate — без Node и Tauri).
2. Откройте запуск → внизу **Artifacts** → **snezhok-windows**
   (нужно быть залогиненным).
3. Внутри один файл `snezhok.exe` — положите куда угодно и запустите.
   Установщика нет: это один портативный файл меньше мегабайта.
4. SmartScreen: «Подробнее → Выполнить в любом случае».

## 5. Что дальше

- снег идёт сразу по всем мониторам;
- левый клик по иконке в трее — скрыть/вернуть, правый — все настройки;
- `Ctrl+Alt+S` — быстрый выключатель;
- в играх на весь экран снег прячется сам;
- хотите при старте Windows — галочка «Автозапуск с Windows».

## Локальная сборка (если захочется)

Нужен только Rust: `cargo build --release -p snow-app` →
`target\release\snezhok.exe`. Node.js не нужен.
