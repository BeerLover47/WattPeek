# WattPeek

Кроссплатформенный монитор заряда беспроводных и USB-устройств (наушники, TWS, мыши, клавиатуры, геймпады) на Rust для **Ubuntu (Linux)** и **Windows**.

## Требования
- [Rust](https://rustup.rs/) (`cargo`, стабильная версия)
- На **Windows** дополнительно: MSVC Build Tools (устанавливаются через Visual Studio Installer или `rustup` при первой настройке)

## Запуск на Ubuntu (Linux)

```bash
git clone git@github.com:BeerLover47/WattPeek.git
cd WattPeek
cargo build --release -p wattpeek
```

Запуск:
```bash
./target/release/wattpeek
```

### Установка в систему (по желанию)
```bash
mkdir -p ~/.local/bin ~/.local/share/applications
cp target/release/wattpeek ~/.local/bin/wattpeek
cp packaging/linux/wattpeek.desktop ~/.local/share/applications/wattpeek.desktop
```

Если USB-донглы не отдают заряд без `root`, разрешите доступ к `hidraw`:
```bash
sudo cp packaging/linux/60-wattpeek-hid.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

## Запуск на Windows

```powershell
git clone git@github.com:BeerLover47/WattPeek.git
cd WattPeek
cargo build --release -p wattpeek
```

Готовый файл: `target\release\wattpeek.exe`  
Либо быстрый запуск без отдельного шага:
```powershell
cargo run --release -p wattpeek
```

## Полезные флаги
- `wattpeek` — запуск приложения и открытие окна (повторный запуск поднимает уже работающее окно из трея)
- `wattpeek --tray` — тихий запуск сразу в системный трей (используется автозапуском)
