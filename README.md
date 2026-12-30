# VASU+

[Русский](#что-умеет) · [English](#english)

Программа для Windows, которая ставит оптимизацию и моды для Deadlock.

*A Windows app that boosts FPS and installs mods for Deadlock. [Read in English](#english).*

## [⬇ СКАЧАТЬ VASU+.exe](https://github.com/emvasu377/vasuplus/releases/latest/download/VASU%2B.exe)

1. Скачайте `VASU+.exe` по ссылке выше.
2. Запустите его. Ничего дополнительно ставить не нужно.
3. Выберите папку, куда распаковать моды. Ярлык на рабочем столе появится сам. Там же отмечены мои моды (Better Builds, Deadlock PLUS, EMVASU outlines, VASU+ Hit Flash, Show Rank): снимите галочки с ненужных.
4. Папку Deadlock программа найдёт сама, а если не найдёт, спросит.
5. Закройте Deadlock, отметьте нужное и нажмите **Применить**. Новые моды включаются только вручную; при запуске программа сама лишь возвращает уже поставленное, если его стёрло обновление игры. Когда выходит новая версия VASU+, справа сверху появляется картинка **UPDATE**: нажмите на неё, программа скачает новую версию и перезапустится.

Если Windows покажет «Система Windows защитила ваш компьютер», нажмите **Подробнее → Выполнить в любом случае**. Так бывает с любой программой без платной цифровой подписи.

Все версии лежат на странице [релизов](https://github.com/emvasu377/vasuplus/releases).

## Что умеет

- **Оптимизация.** Настройки взяты из паков CompLock (deadlockconfig.com): исправления движка, урезанные эффекты и физика. Прирост FPS оценивается по данным того же сайта.
- **Удобства.** HUD++, угол обзора, миникарта, полоски здоровья, прицел и вспышка при попадании.
- **EMVASU mods.** Набор VASU+: скин, звуки и прицел Виндикты, AKella Vindicta (скин, винтовка, звуки, прицелы), скины Хейзы, Венатора и Виолет, Custom HUD colors, голосовые напоминания, EMVASU outlines, VASU+ Hit Flash, Better Builds, Deadlock PLUS, Show Rank.
- **Мои моды.** Всё, что вы скачали или добавили сами. Удалить мод можно корзиной на карточке. Моды из папки игры появляются здесь сами, а моды из Deadlock Mod Manager переносятся одной кнопкой; если им нужен фикс, программа об этом скажет.
- **3D-просмотр.** Если мод меняет модель персонажа, кнопка «3D-модель» покажет её до установки. Перекраску программа отличает от новой модели.
- **Меню в игре.** Закройте Deadlock, откройте «Удобства», включите HUD++ и нажмите «Применить». В игре нажмите **Esc → VASU+**. В одном окне собраны HUD++ от jcStani и HoppCX и [CustomLock](https://gamebanana.com/mods/753488) от 0ranges\_. Здесь можно настроить верхнюю панель, миникарту, прицел, урон, FOV, цвета, таймеры, голосовые напоминания и музыку.
  - Кнопки **−** и **+** меняют масштаб окна от 100 до 150%. Нажмите на процент, чтобы вернуть 100%. Кнопка **Двигать элементы** позволяет менять расположение элементов HUD.
  - Для изменения цвета сфер душ и вспышки на враге откройте **Цвета → Эффекты в мире**, выберите цвета и нажмите **Передать**. Выйдите из игры и нажмите **Применить** в VASU+. Для вспышки включите VASU+ Hit Flash.
- **Моды.** Каталог GameBanana: мод ставится в одно нажатие. Свои моды в формате `.vpk`, `.zip`, `.rar` или `.7z`: части мода включаются по отдельности, конфликты файлов программа разводит сама. Если включить скин или звук героя в одном моде, в других он выключится.
- **EMVASU cfg.** Все настройки автора одним нажатием; кнопка «Вернуть моё» возвращает ваши.
- **Графика.** Правка `video.txt` и готовые наборы настроек.
- Кнопка «Сбросить» возвращает все настройки к изначальным.

Внутри exe без изменений лежат чужие моды по лицензии CC BY-NC-ND 4.0: [Better Builds](https://gamebanana.com/mods/725437) (paul lock), [Deadlock PLUS](https://gamebanana.com/mods/746953) (landyyssy), [Show Rank](https://gamebanana.com/mods/681028) (Hanturaya).

## Скриншоты

**Оптимизация**

![Оптимизация](docs/screens/ru/1-optimization.png)

**EMVASU mods**

![EMVASU mods](docs/screens/ru/2-emvasu.png)

**Каталог модов**

![Каталог модов](docs/screens/ru/3-mods.png)

**Мои моды**

![Мои моды](docs/screens/ru/4-my-mods.png)

**Графика**

![Графика](docs/screens/ru/5-graphics.png)

## English

[Screenshots](#screenshots)

VASU+ is a Windows app that installs performance tweaks and mods for Deadlock.

### [⬇ DOWNLOAD VASU+.exe](https://github.com/emvasu377/vasuplus/releases/latest/download/VASU%2B.exe)

1. Download `VASU+.exe` from the link above.
2. Run it. Nothing else needs to be installed.
3. Choose a folder to unpack the mods into. A desktop shortcut is created for you. The same window has my mods ticked (Better Builds, Deadlock PLUS, EMVASU outlines, VASU+ Hit Flash, Show Rank): untick any you do not want.
4. The app finds your Deadlock folder on its own and asks you if it can't.
5. Close Deadlock, pick what you want, and press **Apply** («Применить»). The app creates the `addons` folder, updates `gameinfo.gi` (with a backup), and copies the mods. New mods are only switched on by you; on launch the app just puts back what you already installed if a game update wiped it. When a new VASU+ version is out, an **UPDATE** picture appears in the top right corner: click it and the app downloads the new version and restarts.

If Windows shows "Windows protected your PC", click **More info → Run anyway**. This happens with any app that has no paid code signature.

### What it does

- **Optimization.** Settings from the CompLock packs (deadlockconfig.com): the HUD++ interface, engine fixes, reduced effects and physics, field of view. FPS gain estimates come from the same site.
- **EMVASU mods.** The VASU+ set: Vindicta skin, sounds and crosshair, Haze, Venator and Violet skins, Custom HUD colors, voice reminders, EMVASU outlines, VASU+ Hit Flash, Better Builds, Deadlock PLUS, Show Rank.
- **My mods.** Everything you downloaded or added. The bin button on a card deletes a mod. Mods already in the game folder show up here on their own, mods from Deadlock Mod Manager move over with one button, and the app tells you if they need a fix.
- **3D preview.** If a mod changes a hero model, the «3D model» button shows it before you install it. A recolor is told apart from a new model.
- **In-game menu.** Close Deadlock, open Comfort, enable HUD++ and click Apply. In game, press **Esc → VASU+**. One menu combines HUD++ by jcStani and HoppCX with [CustomLock](https://gamebanana.com/mods/753488) by 0ranges\_. Adjust the top bar, minimap, crosshair, damage display, FOV, colors, timers, voice reminders and music.
  - Use **−** and **+** to resize the window from 100% to 150%. Click the percentage to return to 100%. Choose **Move elements** to reposition HUD elements.
  - To recolor soul orbs and enemy hit flashes, open **Colours → World effects**, pick colors and click **Send**. Exit Deadlock and click **Apply** in VASU+. Enable VASU+ Hit Flash for the flash effect.
- **Mods.** GameBanana catalog with one-click install. You can also add your own `.vpk`, `.zip`, `.rar` or `.7z` mods: parts of a mod can be toggled separately and file conflicts are fixed automatically.
- **EMVASU cfg.** All of the author's settings in one click; «Restore mine» brings yours back.
- **Graphics.** Edits `video.txt` and offers ready presets.
- **Reset** restores all settings to the defaults.

The exe includes these mods by other authors, unchanged, under CC BY-NC-ND 4.0: [Better Builds](https://gamebanana.com/mods/725437) (paul lock), [Deadlock PLUS](https://gamebanana.com/mods/746953) (landyyssy), [Show Rank](https://gamebanana.com/mods/681028) (Hanturaya).

### Screenshots

**Optimization**

![Optimization](docs/screens/en/1-optimization.png)

**EMVASU mods**

![EMVASU mods](docs/screens/en/2-emvasu.png)

**Mod catalog**

![Mod catalog](docs/screens/en/3-mods.png)

**My mods**

![My mods](docs/screens/en/4-my-mods.png)

**Graphics**

![Graphics](docs/screens/en/5-graphics.png)

## Сборка из исходников

Нужны Rust (stable) и папка `lib` с модами и данными рядом с `Cargo.toml`. Папки `lib` нет в репозитории, потому что в ней лежат чужие моды.

```powershell
.\build.ps1
```

Скрипт собирает программу и дописывает `lib` в конец exe в виде zip-архива. Для разработки удобно запускать `cargo run --release`, указав в переменной окружения `VASU_APP` папку с `lib`.

## Лицензия

VASU+ распространяется под [GPL-3.0](LICENSE).

3D-просмотр читает модели кодом из [Deadlock Mod Manager](https://github.com/deadlock-mod-manager/deadlock-mod-manager) (Stormix, GPL-3.0, коммит e941d48): `vendor/source2-model` и `vendor/vpk-parser`. В них добавлено чтение старого формата KV3, открыта одна функция и убрана сборка cdylib. `source2-model` основан на [ValveResourceFormat](https://github.com/ValveResourceFormat/ValveResourceFormat) (MIT).

Часть больших RAR-архивов Windows распаковывает с ошибками, для них используется [rar-codec](https://github.com/danalec/rgx) (Apache-2.0).

Вшитые чужие моды под GPL не переходят: у них остаются свои лицензии.
