<div align="center">

<p align="center">
  <a href="README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/lang/en-inactive-dark.svg"><img src="docs/lang/en-inactive-light.svg" alt="English" height="28"></picture></a>
  <a href="#wattpeek"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/lang/ru-active-dark.svg"><img src="docs/lang/ru-active-light.svg" alt="Русский" height="28"></picture></a>
</p>

<img src="docs/logo-raiju.png" width="96" alt="Логотип WattPeek Raiju" />

<h1 id="wattpeek">WattPeek</h1>

<p>Лёгкий кроссплатформенный монитор заряда беспроводных и USB-устройств — без тяжёлых G HUB, Synapse и SteelSeries GG.</p>

<p>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/v/release/BeerLover47/WattPeek?include_prereleases&style=flat-square&color=0d9488" alt="Последний релиз" /></a>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/downloads/BeerLover47/WattPeek/total?style=flat-square&color=3b82f6" alt="Загрузки" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20Ubuntu%20Linux-6366f1?style=flat-square" alt="Платформы" />
  <img src="https://img.shields.io/badge/built%20with-Rust-f97316?style=flat-square" alt="Написано на Rust" />
  <a href="LICENSE"><img src="https://img.shields.io/github/license/BeerLover47/WattPeek?style=flat-square" alt="Лицензия" /></a>
</p>

<p>
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-Setup.exe">⬇ Скачать установщик для Windows (<code>WattPeek-Setup.exe</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip">Портативка (<code>WattPeek.zip</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb">Ubuntu (<code>WattPeek.deb</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases">Все релизы</a></strong>
</p>

</div>

---

<div align="center">

<p><strong>Виджет батареи на панели задач (Windows)</strong></p>
<img src="docs/preview-taskbar.png" alt="Виджет WattPeek на панели задач" />

<br /><br />

<p><strong>Компактный игровой оверлей (пропускает клики, Windows)</strong></p>
<img src="docs/preview-overlay.png" width="460" alt="Игровой оверлей WattPeek" />

<br /><br />

<p><strong>Адаптивный HUD с кольцами заряда (Windows и Linux)</strong></p>
<img src="docs/preview-hud.png" width="340" alt="HUD WattPeek" />

</div>

---

## Возможности

- **Виджет на панели задач и игровой оверлей (Windows)** — нативный прозрачный виджет у трея + компактная `30px` полоска поверх игр (пропускает клики) с выбором угла прямо из шапки (`↖ ↑ ↗` / `↙ ↓ ↘` / вручную).
- **Адаптивный HUD** — ресайз окна за любой край или угол (`2` или `3` колонки), масштаб интерфейса (`100% / 110% / 125%`), авто-тема «Как в системе» и 10 цветовых тем прямо в Настройках.
- **График разряда `24ч / 7д`** — клик по плитке открывает сохранённую на диске 7-дневную историю (`history.json`) с наведением (`% · сколько назад`) и честной скоростью разряда (`-%/ч · ≈ X ч`).
- **Умный трей и уведомления** — логотип Райдзю в трее краснеет при низком заряде, тёмное/светлое меню трея под тему приложения, спящие устройства (`Last Seen`) и алерт при 100%.
- **Хоткей и обновления в 1 клик** — запись горячей клавиши нажатием на Windows (`Ctrl+Shift+B`), `wattpeek --toggle` на Linux/Wayland, скрытие по `Esc` и авто-обновление с GitHub Releases.

<details>
<summary>Быстрый гайд — где что находится</summary>

- **Шапка окна**: перетаскивается за любую точку сверху; кнопки слева направо: **Обновить**, **Мини-полоска** + выбор угла `▾` (Windows), **Настройки**, **Свернуть / закрыть**.
- **Плитки устройств**: ЛКМ раскрывает/сворачивает график разряда `24ч / 7д` (наведите курсор на график для точного `%` и времени); ПКМ скрывает устройство.
- **Настройки**: Язык (`EN / RU`), Масштаб, 10 цветовых тем, Запуск при входе, Уведомления и спящие устройства, Виджет на панели задач, Хоткей и обновления, а также **Расширенные** (Демо-режим, порог уведомлений, быстрый опрос, диагностика + **Запросить поддержку**).

</details>

---

## Поддерживаемые устройства

| Протокол / Бренд | Примеры |
|---|---|
| **Bluetooth / BLE GATT** | AirPods, Bose, Sony WH/WF, Keychron, Surface Pen и стандартные BLE-устройства |
| **Logitech HID++** | G Pro X Superlight 1/2, G305, MX Master, ресиверы Bolt / Lightspeed |
| **Razer HID** | Viper, DeathAdder, Basilisk, Barracuda X (2.4GHz и USB) |
| **SteelSeries HID** | Arctis Nova 5 / 7 / Pro, Classic Arctis |
| **LAMZU Aurora и Compx** | LAMZU Maya X / Thorn / Atlantis (8K донгл), мыши и клавиатуры Compx 2.4G (AULA F75) |
| **Rongyuan и SONiX 2.4G** | AJAZZ (AJ159 / AJ179 / AK820 / AK980), Attack Shark, Akko, MonsGeek, Type 84 Magnetic Pro, AULA F87/F108 |
| **Corsair, HyperX и геймпады** | Corsair Void/Bragi, HyperX Cloud Flight/II/Alpha, Xbox (XInput/GIP), DualSense / DS4 |

Не нашлось устройство? Откройте **Настройки → Расширенные → Диагностика → Запросить поддержку** — отчёт скопируется в буфер и откроется готовая форма на GitHub.

---

## Установка

- **Windows (Установщик)**: Скачайте и запустите [`WattPeek-Setup.exe`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-Setup.exe) — ставится в `%LocalAppData%\Programs\WattPeek` без прав админа, с ярлыком в Пуске и нормальным удалением.
- **Windows (Портативка)**: Скачайте [`WattPeek.zip`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip), распакуйте и запустите `WattPeek.exe`.
- **Ubuntu / Debian**: Скачайте [`WattPeek.deb`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb) и выполните:
  ```bash
  sudo apt install ./WattPeek.deb
  ```

<details>
<summary>Сборка из исходников</summary>

```bash
git clone https://github.com/BeerLover47/WattPeek.git
cd WattPeek
cargo build --release -p wattpeek
```

</details>

---

[История изменений (RU)](CHANGELOG.ru.md) · [Changelog (EN)](CHANGELOG.md) · [Конфиденциальность](PRIVACY.md) · [Лицензия MIT](LICENSE)
