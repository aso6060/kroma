use crate::win32::*;
use std::collections::{BTreeMap, BTreeSet};
use std::mem::{size_of, zeroed};
use std::ptr;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

#[derive(Clone, Default)]
pub struct DisplayModesInfo {
    pub current: Option<DisplayMode>,
    pub max_native: Option<DisplayMode>,
    // (width, height) -> sorted refresh rates
    pub by_res: BTreeMap<(u32, u32), Vec<u32>>,
}

impl DisplayModesInfo {
    pub fn has_resolution(&self, w: u32, h: u32) -> bool {
        self.by_res.contains_key(&(w, h))
    }

    pub fn best_hz_for(&self, w: u32, h: u32, preferred_hz: u32) -> Option<u32> {
        let rates = self.by_res.get(&(w, h))?;
        if rates.contains(&preferred_hz) {
            return Some(preferred_hz);
        }
        rates.last().copied()
    }

    pub fn current_rates(&self) -> Vec<u32> {
        if let Some(cur) = self.current {
            if let Some(rates) = self.by_res.get(&(cur.width, cur.height)) {
                // Keep clean practical rates (dedup 59/60, 119/120 quirks cleanly)
                return rates.clone();
            }
        }
        Vec::new()
    }
}

fn device_ptr(device_name: &str) -> (Option<Vec<u16>>, *const u16) {
    if device_name.is_empty() {
        (None, ptr::null())
    } else {
        let w = to_wide(device_name);
        let p = w.as_ptr();
        (Some(w), p)
    }
}

pub fn query_display_modes(device_name: &str) -> DisplayModesInfo {
    let mut info = DisplayModesInfo::default();
    let (_hold, dev_p) = device_ptr(device_name);

    unsafe {
        let mut cur_dm: DEVMODEW = zeroed();
        cur_dm.dmSize = size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsExW(dev_p, ENUM_CURRENT_SETTINGS, &mut cur_dm, 0) != 0 {
            info.current = Some(DisplayMode {
                width: cur_dm.dmPelsWidth,
                height: cur_dm.dmPelsHeight,
                hz: cur_dm.dmDisplayFrequency,
            });
        }

        let mut map: BTreeMap<(u32, u32), BTreeSet<u32>> = BTreeMap::new();
        let mut max_area: u64 = 0;
        let mut max_mode: Option<DisplayMode> = None;

        let mut idx: u32 = 0;
        loop {
            let mut dm: DEVMODEW = zeroed();
            dm.dmSize = size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsExW(dev_p, idx, &mut dm, 0) == 0 {
                break;
            }
            idx += 1;
            if dm.dmBitsPerPel != 32 || dm.dmPelsWidth < 640 || dm.dmPelsHeight < 480 {
                continue;
            }
            map.entry((dm.dmPelsWidth, dm.dmPelsHeight))
                .or_default()
                .insert(dm.dmDisplayFrequency);

            let area = (dm.dmPelsWidth as u64) * (dm.dmPelsHeight as u64);
            let better = area > max_area
                || (area == max_area && max_mode.map(|m| dm.dmDisplayFrequency > m.hz).unwrap_or(true));
            if better {
                max_area = area;
                max_mode = Some(DisplayMode {
                    width: dm.dmPelsWidth,
                    height: dm.dmPelsHeight,
                    hz: dm.dmDisplayFrequency,
                });
            }
        }

        info.max_native = max_mode;
        for (k, v) in map {
            info.by_res.insert(k, v.into_iter().collect());
        }
    }

    info
}

pub fn change_display_mode(device_name: &str, mode: DisplayMode, persist: bool) -> Result<(), String> {
    let (_hold, dev_p) = device_ptr(device_name);
    unsafe {
        let mut dm: DEVMODEW = zeroed();
        dm.dmSize = size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsExW(dev_p, ENUM_CURRENT_SETTINGS, &mut dm, 0) == 0 {
            return Err("Mevcut ekran modu okunamadı.".into());
        }
        dm.dmPelsWidth = mode.width;
        dm.dmPelsHeight = mode.height;
        dm.dmBitsPerPel = 32;
        dm.dmDisplayFrequency = mode.hz;
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL | DM_DISPLAYFREQUENCY;

        let flags = if persist { CDS_UPDATEREGISTRY } else { 0 };
        let rc = ChangeDisplaySettingsExW(dev_p, &mut dm, ptr::null_mut(), flags, ptr::null_mut());
        if rc == DISP_CHANGE_SUCCESSFUL {
            Ok(())
        } else {
            Err(format!("Çözünürlük değiştirilemedi (kod: {}).", rc))
        }
    }
}

pub struct DdcBacklight {
    handle: HANDLE,
    pub supported: bool,
    pub min: u32,
    pub max: u32,
    pub current: u32,
}

impl DdcBacklight {
    pub fn new_closed() -> Self {
        Self {
            handle: ptr::null_mut(),
            supported: false,
            min: 0,
            max: 100,
            current: 100,
        }
    }

    pub fn open_and_read(&mut self) {
        self.close();
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            if hmon.is_null() {
                return;
            }
            let mut count: u32 = 0;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count) == 0 || count == 0 {
                return;
            }
            let mut arr: Vec<PHYSICAL_MONITOR> = vec![zeroed(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(hmon, count, arr.as_mut_ptr()) == 0 {
                return;
            }
            let mut found = false;
            for pm in &arr {
                let (mut mn, mut cur, mut mx) = (0, 0, 100);
                if GetMonitorBrightness(pm.hPhysicalMonitor, &mut mn, &mut cur, &mut mx) != 0 && mx > mn {
                    self.handle = pm.hPhysicalMonitor;
                    self.min = mn;
                    self.max = mx;
                    self.current = cur;
                    self.supported = true;
                    found = true;
                    // Destroy any other unused handles
                    for other in &arr {
                        if other.hPhysicalMonitor != self.handle {
                            DestroyPhysicalMonitors(1, other);
                        }
                    }
                    break;
                }
            }
            if !found {
                DestroyPhysicalMonitors(count, arr.as_ptr());
            }
        }
    }

    pub fn set_brightness(&mut self, value: u32) -> bool {
        if !self.supported {
            self.open_and_read();
        }
        if !self.supported || self.handle.is_null() {
            return false;
        }
        let clamped = value.clamp(self.min, self.max);
        unsafe {
            if SetMonitorBrightness(self.handle, clamped) != 0 {
                self.current = clamped;
                true
            } else {
                false
            }
        }
    }

    pub fn close(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                let pm = PHYSICAL_MONITOR {
                    hPhysicalMonitor: self.handle,
                    szPhysicalMonitorDescription: [0; 128],
                };
                DestroyPhysicalMonitors(1, &pm);
            }
            self.handle = ptr::null_mut();
        }
    }
}

impl Drop for DdcBacklight {
    fn drop(&mut self) {
        self.close();
    }
}
