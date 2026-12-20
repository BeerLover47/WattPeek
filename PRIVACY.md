# Privacy Policy · Политика конфиденциальности

[English](#english) · [Русский](#russian)

<a id="english"></a>

## English

WattPeek is designed to run locally with **zero telemetry**.

### What stays on your machine
- **Settings** (`config.json`), **7-day battery history** (`history.json`), and **diagnostic logs** (`wattpeek.log`) are stored locally in your user configuration folder (`%AppData%\WattPeek` on Windows, `~/.config/wattpeek` on Linux).
- Nothing from these files is ever sent automatically.

### Network requests
WattPeek makes network requests **only** in the following cases:
1. **Update checks** (enabled by default, can be disabled in **Settings → Check for updates automatically**):
   - Sends a `HEAD`/`GET` request to `https://github.com/BeerLover47/WattPeek/releases/latest` to detect the latest version tag.
   - If a newer version exists, fetches the matching section of `CHANGELOG.md` / `CHANGELOG.ru.md` from `raw.githubusercontent.com` to display what's new.
   - When you explicitly click **Install**, downloads `WattPeek.zip` from GitHub Releases.
2. **Manual actions**:
   - Clicking **Request device** opens a pre-filled `github.com/BeerLover47/WattPeek/issues/new` form in your default browser (with Bluetooth MAC addresses automatically redacted) and copies the full redacted report to your clipboard so you can review or edit it before submitting.

### What WattPeek does NOT do
- No analytics, usage tracking, ads, or background crash uploads.
- No third-party servers — only official GitHub endpoints when checking/downloading updates.

---

<a id="russian"></a>

## Русский

WattPeek работает полностью локально и **не собирает телеметрию**.

### Что хранится на вашем компьютере
- **Настройки** (`config.json`), **7-дневная история заряда** (`history.json`) и **логи** (`wattpeek.log`) лежат только локально в вашей пользовательской папке (`%AppData%\WattPeek` на Windows, `~/.config/wattpeek` на Linux).
- Никакие данные из этих файлов автоматически никуда не отправляются.

### Сетевые запросы
WattPeek обращается к сети **только** в двух случаях:
1. **Проверка обновлений** (включена по умолчанию, отключается в **Настройках → Проверять обновления автоматически**):
   - Делает запрос к `https://github.com/BeerLover47/WattPeek/releases/latest`, чтобы узнать номер последней версии.
   - Если вышла новая версия, загружает блок изменений из `CHANGELOG.ru.md` / `CHANGELOG.md` на `raw.githubusercontent.com`.
   - По нажатию **«Установить»** скачивает `WattPeek.zip` с GitHub Releases.
2. **Действия по вашему клику**:
   - Кнопка **«Запросить поддержку»** открывает в браузере предзаполненную форму создания Issue на GitHub (Bluetooth MAC-адреса при этом автоматически скрываются) и копирует полный отчёт в буфер обмена — вы сами проверяете и редактируете текст перед отправкой.

### Чего WattPeek НЕ делает
- Никакой аналитики, трекинга, рекламы и скрытой отправки крэш-логов.
- Никаких сторонних серверов — только официальный GitHub при проверке и скачивании обновлений.
