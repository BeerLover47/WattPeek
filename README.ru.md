<div align="center">

<p align="center">
  <a href="README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/lang/en-inactive-dark.svg"><img src="docs/lang/en-inactive-light.svg" alt="English" height="28"></picture></a>
  <a href="#wattpeek"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/lang/ru-active-dark.svg"><img src="docs/lang/ru-active-light.svg" alt="Русский" height="28"></picture></a>
</p>

<img src="docs/logo-raiju.png" width="96" alt="Логотип WattPeek Raiju">

<h1 id="wattpeek">WattPeek</h1>

<p>Лёгкий кроссплатформенный монитор заряда беспроводных и USB-устройств — без тяжёлых G HUB, Synapse и SteelSeries GG.</p>

<p>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/v/release/BeerLover47/WattPeek?style=flat-square&color=0d9488" alt="Последний релиз"></a>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/downloads/BeerLover47/WattPeek/total?style=flat-square&color=3b82f6" alt="Загрузки"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-brightgreen.svg?style=flat-square" alt="Лицензия MIT"></a>
</p>

<p>
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-Setup.exe">Скачать для Windows (<code>WattPeek-Setup.exe</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip">Портативка (<code>WattPeek.zip</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb">Ubuntu / Debian (<code>WattPeek.deb</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases">Все релизы</a></strong>
</p>

</div>

> [!TIP]
> **Не нашлось устройство или что-то не отображается?** Откройте **Настройки → Расширенные → Диагностика → Запросить поддержку** — отчёт скопируется в буфер и откроется предзаполненная форма на GitHub.

<div align="center">

<p><strong>Виджет на панели задач (Windows)</strong></p>
<img src="docs/preview-taskbar.png" width="648" alt="Виджет батареи WattPeek на панели задач Windows">

<br><br>

<p><strong>Игровой оверлей (Windows)</strong></p>
<img src="docs/preview-overlay.png" width="400" alt="Игровой оверлей WattPeek">

<br><br>

<p><strong>Меню в системном трее (Windows)</strong></p>
<img src="docs/preview-tray.png" width="292" alt="Меню системного трея WattPeek в Windows">

<br><br>

<p><strong>Адаптивный HUD (Windows и Linux)</strong></p>
<img src="docs/preview-hud.png" width="340" alt="Адаптивный HUD WattPeek">

</div>

## Что умеет

- **Виджет на панели задач и игровой оверлей (Windows)** — прозрачная полоска заряда на панели задач (на основном, дополнительных или всех мониторах) и компактный оверлей поверх игр с привязкой к углу или ручным перетаскиванием.
- **Адаптивный HUD и темы** — изменяемый размер окна, настройка масштаба интерфейса, авто-тема «Как в системе» и 10 цветовых схем.
- **График разряда за 24 часа и 7 дней + меню по ПКМ** — клик по плитке открывает историю заряда и прогноз работы; ПКМ даёт переименовать устройство, сменить тип, убрать из таскбара/мини-бара или скрыть.
- **Умный трей и уведомления** — стилизованное меню по ПКМ с полосками заряда, логотип Райдзю становится зелёным при зарядке и красным при низком заряде любого активного устройства, отображаются спящие устройства, приходят уведомления о разряде и полной зарядке.
- **Хоткей и обновления в 1 клик** — открытие и скрытие по `Ctrl+Shift+B` (настраивается на Windows) или `Esc`, плюс обновление на Windows в один клик прямо из Настроек.

> [!NOTE]
> Игровой оверлей отображается в оконном режиме и режиме **без рамки (Borderless)**. В эксклюзивном полноэкранном режиме (**Exclusive Fullscreen**) Windows скрывает сторонние окна поверх игры.

## Поддерживаемые устройства

| Протокол / Бренд | Примеры |
| --- | --- |
| Bluetooth / BLE GATT | AirPods, Bose, Sony WH/WF, Keychron, Surface Pen и стандартные BLE-устройства |
| Logitech HID++ | G Pro X Superlight 1/2, G305, MX Master, ресиверы Bolt и Lightspeed |
| Razer HID | Viper, DeathAdder, Basilisk, Barracuda X (2.4 ГГц и USB) |
| SteelSeries HID | Arctis Nova 5 / 7 / Pro, Classic Arctis |
| LAMZU Aurora и CompX | LAMZU Maya X / Thorn / Atlantis (8K донгл), мыши и клавиатуры CompX 2.4G (AULA F75) |
| Rongyuan и SONiX 2.4G | AJAZZ (AJ159 / AJ179 / AK820 / AK980), Attack Shark, Akko, MonsGeek, Type 84 Magnetic Pro, AULA F87/F108 |
| Corsair, HyperX и геймпады | Corsair Void / Bragi, HyperX Cloud Flight / II / Alpha, Xbox (XInput / GIP), DualSense / DS4 |

> [!NOTE]
> **Геймпады**: Большинство сторонних геймпадов (8BitDo, Flydigi, GameSir и др.) не отдают уровень заряда в систему и, к сожалению, не поддерживаются. Xbox (XInput / GIP) отдаёт заряд грубыми шагами (~100 / 70 / 40 / 10%), а DualSense / DS4 — шагами по 10%. Проводные геймпады без аккумулятора процент заряда не показывают.

## Установка

- **Windows (WinGet)**:
  ```powershell
  winget install BeerLover47.WattPeek
  ```
- **Windows (Установщик)**: скачайте и запустите [`WattPeek-Setup.exe`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-Setup.exe) — ставится для вашего пользователя без прав админа, добавляет ярлык в Пуске и чисто удаляется.
- **Windows (Портативка)**: скачайте [`WattPeek.zip`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip), распакуйте и запустите `WattPeek.exe`.
- **Ubuntu / Debian**: скачайте [`WattPeek.deb`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb) и установите (внутри уже есть ярлык, иконки и права для USB-донглов):
  ```bash
  sudo apt install ./WattPeek.deb
  ```

<details>
<summary>Портативная версия для Linux, флаги CLI и сборка из исходников</summary>

**Портативный архив Linux** ([`WattPeek-linux-x64.tar.gz`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-linux-x64.tar.gz)): распакуйте и запустите `./start.sh`. Если USB-донглам нужны права доступа к `/dev/hidraw*` без root, установите [60-wattpeek-hid.rules](linux/60-wattpeek-hid.rules):

```bash
sudo cp 60-wattpeek-hid.rules /etc/udev/rules.d/ && sudo udevadm control --reload-rules && sudo udevadm trigger
```

**Флаги CLI**: `--tray` (запуск в трей), `--toggle` (показать/скрыть HUD запущенного демона — удобно для хоткеев в Linux / Wayland), `--status` (JSON со статусом заряда), `--waybar` (JSON для модуля Waybar), `--polybar` (компактная строка для Polybar), `--diag` (вывести JSON-диагностику), `--test-notify` (тестовое уведомление).

**Сборка и тесты из исходников** (Rust edition 2021):

```bash
git clone https://github.com/BeerLover47/WattPeek.git
cd WattPeek
cargo build --release -p wattpeek
cargo test --workspace
```

</details>

[История изменений (RU)](CHANGELOG.ru.md) · [Changelog (EN)](CHANGELOG.md) · [Конфиденциальность](PRIVACY.md) · [Лицензия MIT](LICENSE)
