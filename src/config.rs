use crate::win32::*;
use std::fs;
use std::path::PathBuf;
use std::ptr;

#[derive(Clone)]
pub struct Profile {
    pub name: String,
    pub saturation: i32,
    pub brightness: i32,
    pub contrast: i32,
    pub hue: i32,
    pub temperature: i32,
    pub ddc_brightness: Option<u32>,
    pub apply_res: bool,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub stretched: bool,
}

#[derive(Clone)]
pub struct AppConfig {
    pub hotkeys_enabled: bool,
    pub force_universal_color: bool,
    pub profiles: [Profile; 4],
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkeys_enabled: true,
            force_universal_color: false,
            profiles: [
                Profile {
                    name: "Masaüstü (Normal)".into(),
                    saturation: 100,
                    brightness: 0,
                    contrast: 100,
                    hue: 0,
                    temperature: 6500,
                    ddc_brightness: Some(90),
                    apply_res: true,
                    width: 1920,
                    height: 1080,
                    hz: 165,
                    stretched: false,
                },
                Profile {
                    name: "Oyun 4:3 Stretched".into(),
                    saturation: 180,
                    brightness: 4,
                    contrast: 112,
                    hue: 0,
                    temperature: 6500,
                    ddc_brightness: Some(100),
                    apply_res: true,
                    width: 1280,
                    height: 960,
                    hz: 165,
                    stretched: true,
                },
                Profile {
                    name: "Canlı FPS (16:9)".into(),
                    saturation: 175,
                    brightness: 2,
                    contrast: 110,
                    hue: 0,
                    temperature: 6500,
                    ddc_brightness: Some(100),
                    apply_res: true,
                    width: 1920,
                    height: 1080,
                    hz: 165,
                    stretched: false,
                },
                Profile {
                    name: "Gece / Göz Koruma".into(),
                    saturation: 95,
                    brightness: -6,
                    contrast: 96,
                    hue: 0,
                    temperature: 4800,
                    ddc_brightness: Some(45),
                    apply_res: false,
                    width: 1920,
                    height: 1080,
                    hz: 165,
                    stretched: false,
                },
            ],
        }
    }
}

fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    let dir = PathBuf::from(base).join("Kroma");
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("config.ini"))
}

pub fn load_config() -> AppConfig {
    let mut cfg = AppConfig::default();
    let Some(path) = config_path() else { return cfg };
    let Ok(text) = fs::read_to_string(path) else { return cfg };

    let mut cur_profile: Option<usize> = None;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = &line[1..line.len() - 1];
            cur_profile = match sec {
                "profile0" => Some(0),
                "profile1" => Some(1),
                "profile2" => Some(2),
                "profile3" => Some(3),
                _ => None,
            };
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim();
        let v = v.trim();
        if let Some(idx) = cur_profile {
            let p = &mut cfg.profiles[idx];
            match k {
                "name" => if !v.is_empty() { p.name = v.to_string(); },
                "saturation" => if let Ok(n) = v.parse() { p.saturation = n; },
                "brightness" => if let Ok(n) = v.parse() { p.brightness = n; },
                "contrast" => if let Ok(n) = v.parse() { p.contrast = n; },
                "hue" => if let Ok(n) = v.parse() { p.hue = n; },
                "temperature" => if let Ok(n) = v.parse() { p.temperature = n; },
                "ddc" => p.ddc_brightness = v.parse().ok(),
                "apply_res" => p.apply_res = v == "1" || v.eq_ignore_ascii_case("true"),
                "width" => if let Ok(n) = v.parse() { p.width = n; },
                "height" => if let Ok(n) = v.parse() { p.height = n; },
                "hz" => if let Ok(n) = v.parse() { p.hz = n; },
                "stretched" => p.stretched = v == "1" || v.eq_ignore_ascii_case("true"),
                _ => {}
            }
        } else {
            match k {
                "hotkeys" => cfg.hotkeys_enabled = v == "1" || v.eq_ignore_ascii_case("true"),
                "universal_color" => cfg.force_universal_color = v == "1" || v.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
    }
    cfg
}

pub fn save_config(cfg: &AppConfig) {
    let Some(path) = config_path() else { return };
    let mut s = String::with_capacity(800);
    s.push_str("[general]\n");
    s.push_str(&format!("hotkeys={}\n", if cfg.hotkeys_enabled { 1 } else { 0 }));
    s.push_str(&format!("universal_color={}\n\n", if cfg.force_universal_color { 1 } else { 0 }));
    for (i, p) in cfg.profiles.iter().enumerate() {
        s.push_str(&format!("[profile{}]\n", i));
        s.push_str(&format!("name={}\n", p.name));
        s.push_str(&format!("saturation={}\n", p.saturation));
        s.push_str(&format!("brightness={}\n", p.brightness));
        s.push_str(&format!("contrast={}\n", p.contrast));
        s.push_str(&format!("hue={}\n", p.hue));
        s.push_str(&format!("temperature={}\n", p.temperature));
        if let Some(d) = p.ddc_brightness {
            s.push_str(&format!("ddc={}\n", d));
        } else {
            s.push_str("ddc=\n");
        }
        s.push_str(&format!("apply_res={}\n", if p.apply_res { 1 } else { 0 }));
        s.push_str(&format!("width={}\n", p.width));
        s.push_str(&format!("height={}\n", p.height));
        s.push_str(&format!("hz={}\n", p.hz));
        s.push_str(&format!("stretched={}\n\n", if p.stretched { 1 } else { 0 }));
    }
    let _ = fs::write(path, s);
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "Kroma";

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey: HKEY = ptr::null_mut();
        let sub = to_wide(RUN_SUBKEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let val = to_wide(RUN_VALUE);
        let mut ty: u32 = 0;
        let mut sz: u32 = 0;
        let ok = RegQueryValueExW(hkey, val.as_ptr(), ptr::null_mut(), &mut ty, ptr::null_mut(), &mut sz) == 0 && sz > 2;
        RegCloseKey(hkey);
        ok
    }
}

pub fn set_autostart(enabled: bool) -> bool {
    unsafe {
        let mut hkey: HKEY = ptr::null_mut();
        let sub = to_wide(RUN_SUBKEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_WRITE, &mut hkey) != 0 {
            return false;
        }
        let val = to_wide(RUN_VALUE);
        let ok = if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --tray", exe.display());
                let wcmd = to_wide(&cmd);
                RegSetValueExW(
                    hkey,
                    val.as_ptr(),
                    0,
                    REG_SZ,
                    wcmd.as_ptr() as *const u8,
                    (wcmd.len() * 2) as u32,
                ) == 0
            } else {
                false
            }
        } else {
            let rc = RegDeleteValueW(hkey, val.as_ptr());
            rc == 0 || rc == 2
        };
        RegCloseKey(hkey);
        ok
    }
}
