use crate::adl::{AdlController, ColorKind, CustomResEntry, DisplayItem as AdlDisplay};
use crate::display::{
    enumerate_windows_displays, set_windows_fixed_output, DisplayModesInfo,
};
use crate::mag::UniversalColorEngine;
use crate::nvapi::{NvApiController, NvDisplayInfo};

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum ColorBackend {
    AmdHardware,
    NvidiaHardware,
    UniversalDwm,
}

impl ColorBackend {
    pub fn short_label(self) -> &'static str {
        match self {
            ColorBackend::AmdHardware => "AMD Donanım",
            ColorBackend::NvidiaHardware => "NVIDIA + DWM",
            ColorBackend::UniversalDwm => "Evrensel DWM",
        }
    }
}

#[derive(Copy, Clone)]
pub struct ColorState {
    pub saturation: i32,  // 0..200, def 100
    pub brightness: i32,  // -100..100, def 0
    pub contrast: i32,    // 0..200, def 100
    pub hue: i32,         // -30..30, def 0
    pub temperature: i32, // 4000..10000, def 6500
}

impl Default for ColorState {
    fn default() -> Self {
        Self {
            saturation: 100,
            brightness: 0,
            contrast: 100,
            hue: 0,
            temperature: 6500,
        }
    }
}

impl ColorState {
    pub fn get(&self, kind: ColorKind) -> i32 {
        match kind {
            ColorKind::Saturation => self.saturation,
            ColorKind::Brightness => self.brightness,
            ColorKind::Contrast => self.contrast,
            ColorKind::Hue => self.hue,
            ColorKind::Temperature => self.temperature,
        }
    }

    pub fn set(&mut self, kind: ColorKind, v: i32) {
        match kind {
            ColorKind::Saturation => self.saturation = v,
            ColorKind::Brightness => self.brightness = v,
            ColorKind::Contrast => self.contrast = v,
            ColorKind::Hue => self.hue = v,
            ColorKind::Temperature => self.temperature = v,
        }
    }

    pub fn bounds(kind: ColorKind) -> (i32, i32, i32, i32) {
        // (min, max, default, step)
        match kind {
            ColorKind::Saturation => (0, 200, 100, 1),
            ColorKind::Brightness => (-100, 100, 0, 1),
            ColorKind::Contrast => (0, 200, 100, 1),
            ColorKind::Hue => (-30, 30, 0, 1),
            ColorKind::Temperature => (4000, 10000, 6500, 100),
        }
    }
}

#[derive(Clone)]
pub struct UnifiedDisplay {
    pub device_name: String, // "\\.\DISPLAY1"
    pub name: String,        // "G24-20", "Ekran 1", etc.
    pub backend: ColorBackend,
    pub color: ColorState,
    pub amd_index: Option<usize>,
    pub nv_index: Option<usize>,
    pub gpu_scaling_supported: bool,
    pub gpu_scaling_enabled: bool,
    pub stretched: bool,
}

pub struct DisplayEngine {
    pub adl: AdlController,
    pub nvapi: NvApiController,
    pub mag: UniversalColorEngine,
    pub adl_displays: Vec<AdlDisplay>,
    pub nv_displays: Vec<NvDisplayInfo>,
    pub displays: Vec<UnifiedDisplay>,
    pub force_universal: bool,
    pub last_error: Option<String>,
}

impl DisplayEngine {
    pub fn new(force_universal: bool) -> Self {
        Self {
            adl: AdlController::new(),
            nvapi: NvApiController::new(),
            mag: UniversalColorEngine::new(),
            adl_displays: Vec::new(),
            nv_displays: Vec::new(),
            displays: Vec::new(),
            force_universal,
            last_error: None,
        }
    }

    pub fn refresh(&mut self, modes_hint: Option<&DisplayModesInfo>) {
        let win_displays = enumerate_windows_displays();
        self.adl_displays = self.adl.get_displays();
        self.nv_displays = self.nvapi.get_displays();

        // Preserve previous universal DWM color state if already active
        let prev_colors: Vec<(String, ColorState)> = self
            .displays
            .iter()
            .map(|d| (d.device_name.clone(), d.color))
            .collect();

        self.displays.clear();

        for wd in win_displays {
            let amd_idx = self
                .adl_displays
                .iter()
                .position(|a| a.device_name.eq_ignore_ascii_case(&wd.device_name))
                .or_else(|| {
                    if self.adl_displays.len() == 1 && wd.is_primary {
                        Some(0)
                    } else {
                        None
                    }
                });

            let nv_idx = self
                .nv_displays
                .iter()
                .position(|n| n.device_name.eq_ignore_ascii_case(&wd.device_name));

            let backend = if self.force_universal {
                ColorBackend::UniversalDwm
            } else if amd_idx.is_some() {
                ColorBackend::AmdHardware
            } else if nv_idx.is_some() {
                ColorBackend::NvidiaHardware
            } else {
                ColorBackend::UniversalDwm
            };

            let prev_c = prev_colors
                .iter()
                .find(|(dn, _)| dn.eq_ignore_ascii_case(&wd.device_name))
                .map(|(_, c)| *c)
                .unwrap_or_default();

            let mut name = wd.friendly_name.clone();
            let mut color = prev_c;
            let mut gpu_scaling_supported = false;
            let mut gpu_scaling_enabled = false;
            let mut stretched = modes_hint.map(|m| m.fixed_output == 1).unwrap_or(false);

            if let Some(ai) = amd_idx {
                let ad = &self.adl_displays[ai];
                if !ad.name.is_empty() && !ad.name.eq_ignore_ascii_case("DDC Display") {
                    name = ad.name.clone();
                }
                if backend == ColorBackend::AmdHardware {
                    color = ColorState {
                        saturation: ad.saturation.current,
                        brightness: ad.brightness.current,
                        contrast: ad.contrast.current,
                        hue: ad.hue.current,
                        temperature: ad.temperature.current,
                    };
                }
                gpu_scaling_supported = ad.gpu_scaling_supported;
                gpu_scaling_enabled = ad.gpu_scaling_enabled;
                if ad.aspect_supported {
                    stretched = !ad.preserve_aspect;
                }
            } else if let Some(ni) = nv_idx {
                if backend == ColorBackend::NvidiaHardware {
                    color.saturation = self.nv_displays[ni].to_unified_sat();
                }
            }

            self.displays.push(UnifiedDisplay {
                device_name: wd.device_name,
                name,
                backend,
                color,
                amd_index: amd_idx,
                nv_index: nv_idx,
                gpu_scaling_supported,
                gpu_scaling_enabled,
                stretched,
            });
        }

        // Ensure at least one fallback universal entry if EnumDisplayDevices returned nothing (rare)
        if self.displays.is_empty() {
            self.displays.push(UnifiedDisplay {
                device_name: String::new(),
                name: "Ana Ekran".into(),
                backend: ColorBackend::UniversalDwm,
                color: ColorState::default(),
                amd_index: None,
                nv_index: None,
                gpu_scaling_supported: false,
                gpu_scaling_enabled: false,
                stretched: false,
            });
        }
    }

    pub fn set_force_universal(&mut self, force: bool, modes_hint: Option<&DisplayModesInfo>) {
        if self.force_universal == force {
            return;
        }
        // Reset DWM overlay cleanly when switching back to hardware mode
        if !force {
            self.mag.reset();
        }
        self.force_universal = force;
        self.refresh(modes_hint);
    }

    pub fn set_color(&mut self, disp_idx: usize, kind: ColorKind, value: i32) -> bool {
        let (min, max, _def, step) = ColorState::bounds(kind);
        let snapped = (min + ((value.clamp(min, max) - min + step / 2) / step) * step).clamp(min, max);

        let Some(disp) = self.displays.get_mut(disp_idx) else {
            return false;
        };
        let backend = disp.backend;
        let amd_idx = disp.amd_index;
        let nv_idx = disp.nv_index;

        match backend {
            ColorBackend::AmdHardware => {
                if let Some(ai) = amd_idx {
                    if let Some(ad) = self.adl_displays.get_mut(ai) {
                        if self.adl.set_color(ad, kind, snapped) {
                            disp.color.set(kind, ad.channel(kind).current);
                            self.last_error = None;
                            return true;
                        }
                    }
                }
                // Seamless automatic fallback to Universal DWM if hardware call ever fails!
                disp.color.set(kind, snapped);
                let c = disp.color;
                self.mag.apply(c.saturation, c.brightness, c.contrast, c.hue, c.temperature)
            }
            ColorBackend::NvidiaHardware => {
                disp.color.set(kind, snapped);
                if kind == ColorKind::Saturation {
                    if let Some(ni) = nv_idx {
                        if let Some(nd) = self.nv_displays.get_mut(ni) {
                            if self.nvapi.set_saturation(nd, snapped) {
                                self.last_error = None;
                                return true;
                            }
                        }
                    }
                    // Fallback to DWM if NVAPI fails
                    let c = disp.color;
                    return self.mag.apply(c.saturation, c.brightness, c.contrast, c.hue, c.temperature);
                }
                // For NVIDIA: Brightness, Contrast, Hue, Temp via Windows DWM (keep saturation=100 in DWM since NVAPI handles DVC)
                let c = disp.color;
                let ok = self.mag.apply(100, c.brightness, c.contrast, c.hue, c.temperature);
                if !ok {
                    self.last_error = Some("Windows renk efekti uygulanamadı.".into());
                } else {
                    self.last_error = None;
                }
                ok
            }
            ColorBackend::UniversalDwm => {
                disp.color.set(kind, snapped);
                let c = disp.color;
                let ok = self.mag.apply(c.saturation, c.brightness, c.contrast, c.hue, c.temperature);
                if !ok {
                    self.last_error = Some("Windows DWM renk motoru başlatılamadı.".into());
                } else {
                    self.last_error = None;
                }
                ok
            }
        }
    }

    pub fn reset_all_colors(&mut self, disp_idx: usize) {
        for kind in [
            ColorKind::Saturation,
            ColorKind::Brightness,
            ColorKind::Contrast,
            ColorKind::Hue,
            ColorKind::Temperature,
        ] {
            let (_, _, def, _) = ColorState::bounds(kind);
            self.set_color(disp_idx, kind, def);
        }
        self.mag.reset();
    }

    pub fn supports_amd_custom_res(&self, disp_idx: usize) -> bool {
        self.displays.get(disp_idx).and_then(|d| d.amd_index).is_some()
    }

    pub fn list_custom_res(&mut self, disp_idx: usize) -> Vec<CustomResEntry> {
        if let Some(ai) = self.displays.get(disp_idx).and_then(|d| d.amd_index) {
            if let Some(ad) = self.adl_displays.get(ai).cloned() {
                return self.adl.list_custom_resolutions(&ad);
            }
        }
        Vec::new()
    }

    pub fn add_custom_res(&mut self, disp_idx: usize, w: i32, h: i32, hz: i32) -> Result<(), String> {
        if let Some(ai) = self.displays.get(disp_idx).and_then(|d| d.amd_index) {
            if let Some(ad) = self.adl_displays.get(ai).cloned() {
                return self.adl.add_custom_resolution(&ad, w, h, hz, true);
            }
        }
        Err("Bu GPU'da sürücü içi özel çözünürlük eklemek için NVIDIA Denetim Masası / Intel Grafik / CRU gerekir.".into())
    }

    pub fn delete_custom_res(&mut self, disp_idx: usize, entry: &CustomResEntry) -> Result<(), String> {
        if let Some(ai) = self.displays.get(disp_idx).and_then(|d| d.amd_index) {
            if let Some(ad) = self.adl_displays.get(ai).cloned() {
                return self
                    .adl
                    .delete_custom_resolution(&ad, entry.width, entry.height, entry.refresh, entry.standard);
            }
        }
        Err("Özel çözünürlük silme sadece AMD sürücü kayıtları için geçerlidir.".into())
    }

    pub fn toggle_gpu_scaling(&mut self, disp_idx: usize) -> Result<bool, String> {
        let Some(disp) = self.displays.get_mut(disp_idx) else {
            return Err("Ekran bulunamadı.".into());
        };
        if let Some(ai) = disp.amd_index {
            if let Some(ad) = self.adl_displays.get_mut(ai) {
                let next = !ad.gpu_scaling_enabled;
                if self.adl.set_gpu_scaling(ad, next) {
                    disp.gpu_scaling_enabled = next;
                    return Ok(next);
                }
                return Err(self.adl.last_error.clone().unwrap_or_else(|| "GPU ölçekleme değiştirilemedi.".into()));
            }
        }
        Err("GPU ölçekleme anahtarı bu sürücüde desteklenmiyor; Tam Panel / En-Boy Koru doğrudan Windows üzerinden çalışır.".into())
    }

    pub fn set_stretched(&mut self, disp_idx: usize, stretched: bool) -> Result<(), String> {
        let Some(disp) = self.displays.get_mut(disp_idx) else {
            return Err("Ekran bulunamadı.".into());
        };
        let dev = disp.device_name.clone();
        // If AMD ADL supports aspect control, apply via ADL first
        if let Some(ai) = disp.amd_index {
            if let Some(ad) = self.adl_displays.get_mut(ai) {
                if ad.aspect_supported && self.adl.set_stretched(ad, stretched) {
                    disp.stretched = stretched;
                    disp.gpu_scaling_enabled = ad.gpu_scaling_enabled;
                    let _ = set_windows_fixed_output(&dev, stretched);
                    return Ok(());
                }
            }
        }
        // Universal Windows WDDM scaling (works on NVIDIA, Intel, AMD, any GPU)
        set_windows_fixed_output(&dev, stretched)?;
        disp.stretched = stretched;
        Ok(())
    }
}
