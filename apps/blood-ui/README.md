# Окно TrollLauncher на языке Blood

Интерфейс TrollLauncher для Linux, написанный на [Blood](https://blood-lang.org/) 0.0.23. Сам лаунчер (аккаунты,
загрузки, моды, запуск игры, автообновление) — на Rust в `apps/app-native`; он запускает это окно и общается с ним.

- Движок → окно: строки JSON `{"e":"…"}` в stdin. Окно → движок: `{"do":"…"}` в stdout.
  Описание со стороны движка — `apps/app-native/src/bridge/`.
- Токены аккаунтов в окно не передаются.
- Если окно не открылось или упало, лаунчер открывает прежнее окно (egui). Вручную — `trolllauncher --classic`
  или переключатель в «Настройки → Внешний вид». На Windows всегда прежнее окно: там `ui` в Blood экспериментальный.

## Файлы
| Файл | Что в нём |
|---|---|
| `app/run.blood` | цикл окна: чтение движка, команды, картинки, шрифты, вращение скинов |
| `app/wire.blood` | разбор сообщений движка |
| `app/view.blood` | состояние, шапка и меню всех макетов |
| `app/pages.blood`, `prism.blood`, `settings.blood`, `editor.blood` | страницы |
| `app/sheet.blood` | диалоги, меню, списки и строки настроек, описанные движком |
| `app/kit.blood`, `themes.blood`, `art.blood` | кнопки и иконки, 27 тем, рисование скинов и аватарок |
| `app/host.blood` | фоновая подготовка картинок |
| `pkg/` | `ui`, `image`, `motion`, `abi` из Blood (MIT, `pkg/LICENSE-blood`) с правками, отмеченными «TrollLauncher» |

## Сборка
`packaging/blood-ui.sh` в репозитории лаунчера собирает окно и кладёт его в `apps/app-native/blood-ui.tar.zst`,
откуда `build.rs` вшивает его в исполняемый файл. Нужны Blood 0.0.23, clang и wgpu-native в `~/.local/wgpu-native`.
Только окно: `./build.sh` (сначала 6 тестов). Запустить с невшитым окном: `TL_BLOOD_UI=<папка> trolllauncher`.
