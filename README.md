# Kroma

Ultra-lightweight, zero-dependency native Rust Win32 tray utility for **ALL Windows 10/11 PCs (NVIDIA, AMD, Intel & laptops)** — control digital vibrance, display colors, hardware monitor backlight (DDC/CI), resolution & refresh rate, 4:3 stretched scaling, and instant profiles without bloated vendor control panels.

## Why Kroma?

- **Works on Any GPU:** Automatically uses the best available backend on your PC:
  - **NVIDIA (`nvapi64.dll`):** Native hardware Digital Vibrance (DVC) + Windows DWM color matrix for Brightness / Contrast / Hue / Temperature
  - **AMD (`atiadlxx.dll`):** Full native hardware color pipeline + GPU Scaling + instant driver-level Custom Resolutions (`1280×960`, `1440×1080`, etc. with no reboot)
  - **Intel & Universal Fallback (`Magnification.dll`):** Hardware-accelerated Windows DWM 5×5 GPU color matrix (Saturation, Brightness, Contrast, Hue, Kelvin Temperature) — works on Intel UHD/Iris/Arc, hybrid laptops, and any Windows display!
  - One-click toggle between **Auto (Hardware)** and **Universal DWM** color mode.
- **Ultra-Low Footprint:** Single **~260 KB** native executable, **~0.5 MB RAM** and **0% CPU** while minimized to the system tray (100% OS event-driven Win32 loop — no Electron, no WebView, no background polling).

## Features

### 1. Color (`Renk`)
- **Saturation / Vibrance** (`0–200`, quick presets `100 / 130 / 155 / 180 / 200`)
- **Brightness** (`-100 .. +100`), **Contrast** (`0–200`), **Hue** (`-30° .. +30°`)
- **Color Temperature** (`4000K–10000K`) + 1-click **Night Mode** (`4800K`)
- **Physical Monitor Backlight (DDC/CI via `dxva2.dll`):** Direct hardware LED brightness (`0–100%`) for supported monitors
- Double-click any slider to reset it to default, or click **Reset All**.

### 2. Display & Resolution (`Ekran`)
- **Quick Resolution & Refresh Rate Switcher:** Instant switching across standard & 4:3 resolutions (`1920×1080`, `1680×1050`, `1600×900`, `1440×1080`, `1280×1024`, `1280×960`, `1280×720`, `1024×768`) + full list of all Windows modes & Hz rates.
- **12-Second Safety Auto-Revert:** Automatically restores your previous resolution if you don't click **Keep**.
- **Scaling Mode:** 1-click **Full Panel (4:3 Stretched)** vs **Preserve Aspect Ratio** via Windows WDDM `DM_DISPLAYFIXEDOUTPUT` (and native AMD GPU Scaling when available).
- **Custom Resolutions:** Instant creation & deletion of custom resolutions (`W×H@Hz` with automatic CVT-RB timing) on AMD drivers; universal mode switching on all GPUs.

### 3. Profiles, Hotkeys & System Tray (`Profiller`)
- **4 Customizable Profiles:** `Desktop (Normal)`, `Gaming 4:3 Stretched`, `Vibrant FPS`, `Night / Eye Care` saved in `%APPDATA%\Kroma\config.ini`.
- **Global Hotkeys (`Ctrl+Alt+1..4`):** Switch profiles anytime — even in-game or minimized to tray — with **0% idle CPU** (`RegisterHotKey`).
- **Minimize to System Tray:** Minimizing (`_`) or pressing `Esc` hides Kroma to the bottom-right notification area with a full right-click menu and optional Windows autostart (`--tray`).

## Download

Get the latest prebuilt **`Kroma.exe`** from [Releases](https://github.com/aso6060/kroma/releases).

## Build from Source

Requires Rust (`x86_64-pc-windows-msvc`), Visual Studio C++ Build Tools, and Windows SDK (`rc.exe`):

```powershell
cargo build --release
```

Output binary: `target\release\Kroma.exe`

## License

MIT
