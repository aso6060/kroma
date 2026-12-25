# Doygunluk & Ekran (AMD Radeon Display Utility)

Ultra-lightweight, zero-dependency native Rust Win32 utility for controlling **AMD Radeon** display color, custom resolutions (such as `1280×960` / `1440×1080` 4:3 stretched), GPU scaling, DDC/CI monitor backlight, and quick profiles — without opening AMD Radeon Software.

## Features

- **Ultra-Low Footprint:** Single ~250 KB native executable, **~0.44 MB RAM** and **0% CPU** while minimized to the system tray (100% Win32 event-driven, no Electron/WebView/polling).
- **AMD Hardware Color Controls (`atiadlxx.dll`):**
  - Saturation / Vibrance (`0–200`, quick presets `100 / 130 / 155 / 180 / 200`)
  - Brightness (`-100 .. +100`)
  - Contrast (`0–200`)
  - Hue (`-30° .. +30°`)
  - Color Temperature (`4000K–10000K`) + 1-click Night Mode (`4800K`)
  - Double-click any slider to reset it to default.
- **Physical Monitor Backlight (`dxva2.dll` DDC/CI):** Direct hardware brightness control (`0–100%`) for DDC/CI-capable monitors.
- **Resolution, Refresh Rate & Custom Resolutions:**
  - Quick resolution switching + refresh rate selector.
  - **Automatic Custom Resolutions (no reboot / no admin needed):** Creates non-standard resolutions like `1280×960` or `1440×1080` (or any custom `W×H@Hz`) directly in the AMD driver via `ADL_Display_ModeTimingOverride_Set` with automatic CVT-RB / CVT timing calculation, plus custom resolution listing & deletion.
  - **12-second Safety Auto-Revert:** Automatically restores the previous working mode if you don't confirm.
- **AMD GPU Scaling & 4:3 Stretched:** Toggle GPU Scaling and switch between **Full Panel (Stretched)** and **Preserve Aspect Ratio** with one click.
- **Profiles, Global Hotkeys & System Tray:**
  - 4 editable profiles (`Desktop`, `Gaming 4:3 Stretched`, `Vibrant FPS`, `Night / Eye Care`) saved in `%APPDATA%\Doygunluk\config.ini`.
  - Global hotkeys `Ctrl+Alt+1..4` (OS kernel `RegisterHotKey`, zero idle CPU).
  - Minimizes cleanly to the bottom-right system tray with quick context menu and optional Windows autostart (`--tray`).

## Requirements

- Windows 10 / 11 (64-bit)
- AMD Radeon graphics driver (`atiadlxx.dll` in `System32`)

## Build from Source

Requires Rust (`x86_64-pc-windows-msvc`), Visual Studio C++ Build Tools, and Windows SDK (`rc.exe`):

```powershell
cargo build --release
```

Output binary: `target\release\Doygunluk.exe`

## License

MIT
