# VASU+

Программа для Windows, которая ставит оптимизацию и моды для Deadlock.

## [⬇ СКАЧАТЬ VASU+.exe](https://github.com/emvasu377/vasuplus/releases/latest/download/VASU%2B.exe)

1. Скачайте файл по ссылке выше (около 280 МБ).
2. Запустите его. Ничего дополнительно ставить не нужно.
3. Выберите папку, куда распаковать моды. Ярлык на рабочем столе появится сам.
4. Папку Deadlock программа найдёт сама, а если не найдёт, спросит.
5. Сам запуск ничего в игру не ставит: закройте Deadlock, отметьте нужное и нажмите **Применить**. Моды включаются только вручную.

Если Windows покажет «Система Windows защитила ваш компьютер», нажмите **Подробнее → Выполнить в любом случае**. Так бывает с любой программой без платной цифровой подписи.

Все версии лежат на странице [релизов](https://github.com/emvasu377/vasuplus/releases).

## Что умеет

- **Оптимизация.** Настройки взяты из паков CompLock (deadlockconfig.com): HUD++, исправления движка, урезанные эффекты и физика, угол обзора. Прирост FPS оценивается по данным того же сайта.
- **Мои моды.** Скин, звуки и прицел Виндикты, моды героев, розовая тема HUD, полоска HP, голосовые напоминания о таймерах.
- **База модов.** Каталог GameBanana: мод ставится в одно нажатие, вместе с ним подгружаются картинки-превью.
- **Установленные.** Свои моды в формате `.vpk`, `.zip`, `.rar` или `.7z`: части мода включаются по отдельности, конфликты файлов программа разводит сама.
- **Графика.** Правка `video.txt` и готовые наборы настроек.
- Кнопка «Сбросить» возвращает все настройки к изначальным.

## Скриншоты

![Оптимизация](docs/screens/1-optimization.png)

![Мои моды](docs/screens/2-my-mods.webp)

![База модов](docs/screens/3-mod-db.webp)

![Установленные моды](docs/screens/4-installed.png)

![Графика](docs/screens/5-graphics.png)

## English

VASU+ is a Windows app that installs performance tweaks and mods for Deadlock.

### [⬇ DOWNLOAD VASU+.exe](https://github.com/emvasu377/vasuplus/releases/latest/download/VASU%2B.exe)

1. Download the file above (about 280 MB).
2. Run it. Nothing else needs to be installed.
3. Choose a folder to unpack the mods into. A desktop shortcut is created for you.
4. The app finds your Deadlock folder on its own and asks you if it can't.
5. Close Deadlock, pick what you want, and press **Apply** («Применить»). The app creates the `addons` folder, updates `gameinfo.gi` (with a backup), and copies the mods.

If Windows shows "Windows protected your PC", click **More info → Run anyway**. This happens with any app that has no paid code signature.

**Features:** FPS optimization from the CompLock packs (deadlockconfig.com), custom mods (Vindicta skin and sounds, pink HUD, HP bar, voice timer reminders), one-click GameBanana mod browser, your own `.vpk`/`.zip`/`.rar`/`.7z` mods with automatic conflict fixing, graphics presets, and a Reset button that restores the defaults.

## Сборка из исходников

Нужны Rust (stable) и папка `lib` с модами и данными рядом с `Cargo.toml`. Папки `lib` нет в репозитории, потому что в ней лежат чужие моды.

```powershell
.\build.ps1
```

Скрипт собирает программу и дописывает `lib` в конец exe в виде zip-архива. Для разработки удобно запускать `cargo run --release`, указав в переменной окружения `VASU_APP` папку с `lib`.
