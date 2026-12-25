#![allow(non_snake_case, dead_code)]

use crate::win32::{FreeLibrary, GetProcAddress, LoadLibraryA, LocalAlloc, LocalFree, HMODULE, LPTR};
use std::collections::HashSet;
use std::ffi::{c_char, c_int, c_short, c_void};
use std::mem::{size_of, transmute, zeroed};
use std::ptr;

const ADL_MAX_PATH: usize = 256;
pub const ADL_COLOR_BRIGHTNESS: c_int = 1 << 0;
pub const ADL_COLOR_CONTRAST: c_int = 1 << 1;
pub const ADL_COLOR_SATURATION: c_int = 1 << 2;
pub const ADL_COLOR_HUE: c_int = 1 << 3;
pub const ADL_COLOR_TEMPERATURE: c_int = 1 << 4;

const ADL_TEMP_SOURCE_USER: c_int = 1 << 6; // 64
const ADL_DISPLAY_CONNECTED: c_int = 0x0000_0001;
const ADL_DISPLAY_MAPPED: c_int = 0x0000_0002;

pub const ADL_TIMING_CVT: c_int = 0x0000_0001;
pub const ADL_TIMING_CVT_RB: c_int = 0x0000_0020;

type AdlAllocCallback = unsafe extern "system" fn(c_int) -> *mut c_void;

unsafe extern "system" fn adl_malloc(size: c_int) -> *mut c_void {
    LocalAlloc(LPTR, size.max(1) as usize)
}

#[repr(C)]
#[derive(Copy, Clone)]
struct AdapterInfo {
    iSize: c_int,
    iAdapterIndex: c_int,
    strUDID: [c_char; ADL_MAX_PATH],
    iBusNumber: c_int,
    iDeviceNumber: c_int,
    iFunctionNumber: c_int,
    iVendorID: c_int,
    strAdapterName: [c_char; ADL_MAX_PATH],
    strDisplayName: [c_char; ADL_MAX_PATH],
    iPresent: c_int,
    iExist: c_int,
    strDriverPath: [c_char; ADL_MAX_PATH],
    strDriverPathExt: [c_char; ADL_MAX_PATH],
    strPNPString: [c_char; ADL_MAX_PATH],
    iOSDisplayIndex: c_int,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct ADLDisplayID {
    pub iDisplayLogicalIndex: c_int,
    pub iDisplayPhysicalIndex: c_int,
    pub iDisplayLogicalAdapterIndex: c_int,
    pub iDisplayPhysicalAdapterIndex: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ADLDisplayInfo {
    displayID: ADLDisplayID,
    iDisplayControllerIndex: c_int,
    strDisplayName: [c_char; ADL_MAX_PATH],
    strDisplayManufacturerName: [c_char; ADL_MAX_PATH],
    iDisplayType: c_int,
    iDisplayOutputType: c_int,
    iDisplayConnector: c_int,
    iDisplayInfoMask: c_int,
    iDisplayInfoValue: c_int,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ADLDisplayModeX2 {
    iWidth: c_int,
    iHeight: c_int,
    iScanType: c_int,
    iRefreshRate: c_int,
    iTimingStandard: c_int,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ADLDetailedTiming {
    iSize: c_int,
    sTimingFlags: c_short,
    sHTotal: c_short,
    sHDisplay: c_short,
    sHSyncStart: c_short,
    sHSyncWidth: c_short,
    sVTotal: c_short,
    sVDisplay: c_short,
    sVSyncStart: c_short,
    sVSyncWidth: c_short,
    sPixelClock: c_short,
    sHOverscanRight: c_short,
    sHOverscanLeft: c_short,
    sVOverscanBottom: c_short,
    sVOverscanTop: c_short,
    sOverscan8B: c_short,
    sOverscanGR: c_short,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ADLDisplayModeInfo {
    iTimingStandard: c_int,
    iPossibleStandard: c_int,
    iRefreshRate: c_int,
    iPelsWidth: c_int,
    iPelsHeight: c_int,
    sDetailedTiming: ADLDetailedTiming,
}

const _: () = assert!(size_of::<AdapterInfo>() == 1572);
const _: () = assert!(size_of::<ADLDisplayInfo>() == 552);
const _: () = assert!(size_of::<ADLDetailedTiming>() == 36);
const _: () = assert!(size_of::<ADLDisplayModeInfo>() == 56);

type FnMainCreate = unsafe extern "C" fn(AdlAllocCallback, c_int) -> c_int;
type FnMainDestroy = unsafe extern "C" fn() -> c_int;
type FnNumAdapters = unsafe extern "C" fn(*mut c_int) -> c_int;
type FnAdapterInfoGet = unsafe extern "C" fn(*mut AdapterInfo, c_int) -> c_int;
type FnDisplayInfoGet = unsafe extern "C" fn(c_int, *mut c_int, *mut *mut ADLDisplayInfo, c_int) -> c_int;
type FnColorGet = unsafe extern "C" fn(
    c_int, c_int, c_int,
    *mut c_int, *mut c_int, *mut c_int, *mut c_int, *mut c_int,
) -> c_int;
type FnColorSet = unsafe extern "C" fn(c_int, c_int, c_int, c_int) -> c_int;
type FnTempSourceSet = unsafe extern "C" fn(c_int, c_int, c_int) -> c_int;
type FnScalingGet = unsafe extern "C" fn(c_int, c_int, *mut c_int, *mut c_int, *mut c_int) -> c_int;
type FnScalingSet = unsafe extern "C" fn(c_int, c_int, c_int) -> c_int;
type FnModeTimingX2Get = unsafe extern "C" fn(c_int, ADLDisplayID, *mut ADLDisplayModeX2, *mut ADLDisplayModeInfo) -> c_int;
type FnModeTimingSet = unsafe extern "C" fn(c_int, c_int, *mut ADLDisplayModeInfo, c_int) -> c_int;
type FnModeTimingDelete = unsafe extern "C" fn(c_int, ADLDisplayID, *mut ADLDisplayModeX2, c_int) -> c_int;
type FnModeTimingListX2Get = unsafe extern "C" fn(c_int, ADLDisplayID, *mut c_int, *mut *mut ADLDisplayModeInfo) -> c_int;

#[derive(Copy, Clone, Default)]
pub struct ColorChannel {
    pub supported: bool,
    pub current: i32,
    pub default: i32,
    pub min: i32,
    pub max: i32,
    pub step: i32,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum ColorKind {
    Saturation,
    Brightness,
    Contrast,
    Hue,
    Temperature,
}

impl ColorKind {
    pub fn adl_flag(self) -> c_int {
        match self {
            ColorKind::Brightness => ADL_COLOR_BRIGHTNESS,
            ColorKind::Contrast => ADL_COLOR_CONTRAST,
            ColorKind::Saturation => ADL_COLOR_SATURATION,
            ColorKind::Hue => ADL_COLOR_HUE,
            ColorKind::Temperature => ADL_COLOR_TEMPERATURE,
        }
    }
}

#[derive(Clone)]
pub struct CustomResEntry {
    pub width: i32,
    pub height: i32,
    pub refresh: i32,
    pub standard: i32,
}

#[derive(Clone)]
pub struct DisplayItem {
    pub display_id: ADLDisplayID,
    pub adapter_index: i32,
    pub display_index: i32,
    pub name: String,
    pub device_name: String,
    pub saturation: ColorChannel,
    pub brightness: ColorChannel,
    pub contrast: ColorChannel,
    pub hue: ColorChannel,
    pub temperature: ColorChannel,
    pub gpu_scaling_supported: bool,
    pub gpu_scaling_enabled: bool,
    pub aspect_supported: bool,
    pub preserve_aspect: bool, // false = Full Panel (Stretched), true = Preserve Aspect
}

impl DisplayItem {
    pub fn channel(&self, kind: ColorKind) -> &ColorChannel {
        match kind {
            ColorKind::Saturation => &self.saturation,
            ColorKind::Brightness => &self.brightness,
            ColorKind::Contrast => &self.contrast,
            ColorKind::Hue => &self.hue,
            ColorKind::Temperature => &self.temperature,
        }
    }

    pub fn channel_mut(&mut self, kind: ColorKind) -> &mut ColorChannel {
        match kind {
            ColorKind::Saturation => &mut self.saturation,
            ColorKind::Brightness => &mut self.brightness,
            ColorKind::Contrast => &mut self.contrast,
            ColorKind::Hue => &mut self.hue,
            ColorKind::Temperature => &mut self.temperature,
        }
    }
}

pub struct AdlController {
    module: HMODULE,
    initialized: bool,
    fn_create: Option<FnMainCreate>,
    fn_destroy: Option<FnMainDestroy>,
    fn_num_adapters: Option<FnNumAdapters>,
    fn_adapter_info: Option<FnAdapterInfoGet>,
    fn_display_info: Option<FnDisplayInfoGet>,
    fn_color_get: Option<FnColorGet>,
    fn_color_set: Option<FnColorSet>,
    fn_temp_source_set: Option<FnTempSourceSet>,
    fn_img_exp_get: Option<FnScalingGet>,
    fn_img_exp_set: Option<FnScalingSet>,
    fn_aspect_get: Option<FnScalingGet>,
    fn_aspect_set: Option<FnScalingSet>,
    fn_timing_x2_get: Option<FnModeTimingX2Get>,
    fn_timing_set: Option<FnModeTimingSet>,
    fn_timing_delete: Option<FnModeTimingDelete>,
    fn_timing_list_x2: Option<FnModeTimingListX2Get>,
    pub last_error: Option<String>,
}

fn cstr_buf_to_string(buf: &[c_char]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let bytes: Vec<u8> = buf[..end].iter().map(|&b| b as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

impl AdlController {
    pub fn new() -> Self {
        Self {
            module: ptr::null_mut(),
            initialized: false,
            fn_create: None,
            fn_destroy: None,
            fn_num_adapters: None,
            fn_adapter_info: None,
            fn_display_info: None,
            fn_color_get: None,
            fn_color_set: None,
            fn_temp_source_set: None,
            fn_img_exp_get: None,
            fn_img_exp_set: None,
            fn_aspect_get: None,
            fn_aspect_set: None,
            fn_timing_x2_get: None,
            fn_timing_set: None,
            fn_timing_delete: None,
            fn_timing_list_x2: None,
            last_error: None,
        }
    }

    pub fn initialize(&mut self) -> bool {
        if self.initialized {
            return true;
        }
        unsafe {
            if self.module.is_null() {
                self.module = LoadLibraryA(b"atiadlxx.dll\0".as_ptr());
                if self.module.is_null() {
                    self.last_error = Some("atiadlxx.dll bulunamadı (AMD sürücüsü yok).".into());
                    return false;
                }
            }

            let load = |name: &[u8]| -> *const c_void { GetProcAddress(self.module, name.as_ptr()) };

            let p_create = load(b"ADL_Main_Control_Create\0");
            let p_destroy = load(b"ADL_Main_Control_Destroy\0");
            let p_num = load(b"ADL_Adapter_NumberOfAdapters_Get\0");
            let p_ainfo = load(b"ADL_Adapter_AdapterInfo_Get\0");
            let p_dinfo = load(b"ADL_Display_DisplayInfo_Get\0");
            let p_cget = load(b"ADL_Display_Color_Get\0");
            let p_cset = load(b"ADL_Display_Color_Set\0");

            if p_create.is_null()
                || p_destroy.is_null()
                || p_num.is_null()
                || p_ainfo.is_null()
                || p_dinfo.is_null()
                || p_cget.is_null()
                || p_cset.is_null()
            {
                self.last_error = Some("AMD ADL fonksiyonları yüklenemedi.".into());
                return false;
            }

            self.fn_create = Some(transmute(p_create));
            self.fn_destroy = Some(transmute(p_destroy));
            self.fn_num_adapters = Some(transmute(p_num));
            self.fn_adapter_info = Some(transmute(p_ainfo));
            self.fn_display_info = Some(transmute(p_dinfo));
            self.fn_color_get = Some(transmute(p_cget));
            self.fn_color_set = Some(transmute(p_cset));

            let opt_load = |name: &[u8]| -> Option<*const c_void> {
                let p = load(name);
                if p.is_null() { None } else { Some(p) }
            };
            self.fn_temp_source_set = opt_load(b"ADL_Display_ColorTemperatureSource_Set\0").map(|p| transmute(p));
            self.fn_img_exp_get = opt_load(b"ADL_Display_ImageExpansion_Get\0").map(|p| transmute(p));
            self.fn_img_exp_set = opt_load(b"ADL_Display_ImageExpansion_Set\0").map(|p| transmute(p));
            self.fn_aspect_get = opt_load(b"ADL_Display_PreservedAspectRatio_Get\0").map(|p| transmute(p));
            self.fn_aspect_set = opt_load(b"ADL_Display_PreservedAspectRatio_Set\0").map(|p| transmute(p));
            self.fn_timing_x2_get = opt_load(b"ADL_Display_ModeTimingOverrideX2_Get\0").map(|p| transmute(p));
            self.fn_timing_set = opt_load(b"ADL_Display_ModeTimingOverride_Set\0").map(|p| transmute(p));
            self.fn_timing_delete = opt_load(b"ADL_Display_ModeTimingOverride_Delete\0").map(|p| transmute(p));
            self.fn_timing_list_x2 = opt_load(b"ADL_Display_ModeTimingOverrideListX2_Get\0").map(|p| transmute(p));

            let rc = (self.fn_create.unwrap())(adl_malloc, 1);
            if rc != 0 {
                self.last_error = Some(format!("AMD sürücüsü başlatılamadı (kod: {}).", rc));
                return false;
            }

            self.initialized = true;
            self.last_error = None;
            true
        }
    }

    unsafe fn query_color(&self, adp: i32, disp: i32, flag: c_int, fallback_min: i32, fallback_max: i32, fallback_def: i32) -> ColorChannel {
        let (mut cur, mut def, mut min, mut max, mut step) = (fallback_def, fallback_def, fallback_min, fallback_max, 1);
        let rc = (self.fn_color_get.unwrap())(adp, disp, flag, &mut cur, &mut def, &mut min, &mut max, &mut step);
        if rc == 0 || rc == 1 {
            ColorChannel {
                supported: true,
                current: cur,
                default: def,
                min,
                max,
                step: step.max(1),
            }
        } else {
            ColorChannel {
                supported: false,
                current: fallback_def,
                default: fallback_def,
                min: fallback_min,
                max: fallback_max,
                step: 1,
            }
        }
    }

    pub fn get_displays(&mut self) -> Vec<DisplayItem> {
        let mut out = Vec::new();
        if !self.initialized && !self.initialize() {
            return out;
        }

        unsafe {
            let mut num_adapters: c_int = 0;
            if (self.fn_num_adapters.unwrap())(&mut num_adapters) != 0 || num_adapters <= 0 {
                self.last_error = Some("AMD ekran kartı bulunamadı.".into());
                return out;
            }

            let count = num_adapters as usize;
            let mut adapters: Vec<AdapterInfo> = vec![zeroed(); count];
            let bytes = (count * size_of::<AdapterInfo>()) as c_int;
            if (self.fn_adapter_info.unwrap())(adapters.as_mut_ptr(), bytes) != 0 {
                self.last_error = Some("Adaptör bilgisi alınamadı.".into());
                return out;
            }

            let mut seen: HashSet<u64> = HashSet::new();

            for adapter in &adapters {
                if adapter.iPresent == 0 {
                    continue;
                }
                let dev_name = cstr_buf_to_string(&adapter.strDisplayName);
                let mut num_displays: c_int = 0;
                let mut disp_ptr: *mut ADLDisplayInfo = ptr::null_mut();
                let drc = (self.fn_display_info.unwrap())(
                    adapter.iAdapterIndex,
                    &mut num_displays,
                    &mut disp_ptr,
                    0,
                );
                if drc != 0 || disp_ptr.is_null() || num_displays <= 0 {
                    if !disp_ptr.is_null() {
                        LocalFree(disp_ptr as *mut c_void);
                    }
                    continue;
                }

                let slice = std::slice::from_raw_parts(disp_ptr, num_displays as usize);
                for di in slice {
                    let connected = (di.iDisplayInfoValue & ADL_DISPLAY_CONNECTED) != 0;
                    let mapped = (di.iDisplayInfoValue & ADL_DISPLAY_MAPPED) != 0;
                    if !connected || !mapped {
                        continue;
                    }
                    let adp_idx = di.displayID.iDisplayLogicalAdapterIndex;
                    let disp_idx = di.displayID.iDisplayLogicalIndex;
                    if adp_idx < 0 || disp_idx < 0 {
                        continue;
                    }
                    let key = ((adp_idx as u64) << 32) | (disp_idx as u32 as u64);
                    if !seen.insert(key) {
                        continue;
                    }

                    let sat = self.query_color(adp_idx, disp_idx, ADL_COLOR_SATURATION, 0, 200, 100);
                    let brt = self.query_color(adp_idx, disp_idx, ADL_COLOR_BRIGHTNESS, -100, 100, 0);
                    let cnt = self.query_color(adp_idx, disp_idx, ADL_COLOR_CONTRAST, 0, 200, 100);
                    let hue = self.query_color(adp_idx, disp_idx, ADL_COLOR_HUE, -30, 30, 0);
                    let tmp = self.query_color(adp_idx, disp_idx, ADL_COLOR_TEMPERATURE, 4000, 10000, 6500);

                    if !sat.supported && !brt.supported && !cnt.supported {
                        continue;
                    }

                    let (mut gpu_sup, mut gpu_cur) = (false, false);
                    if let Some(f) = self.fn_img_exp_get {
                        let (mut s, mut c, mut d) = (0, 0, 0);
                        if f(adp_idx, disp_idx, &mut s, &mut c, &mut d) == 0 && s != 0 {
                            gpu_sup = true;
                            gpu_cur = c != 0;
                        }
                    }

                    let (mut asp_sup, mut asp_cur) = (false, true);
                    if let Some(f) = self.fn_aspect_get {
                        let (mut s, mut c, mut d) = (0, 0, 0);
                        if f(adp_idx, disp_idx, &mut s, &mut c, &mut d) == 0 && s != 0 {
                            asp_sup = true;
                            asp_cur = c != 0;
                        }
                    }

                    let raw_name = cstr_buf_to_string(&di.strDisplayName);
                    let name = if raw_name.is_empty() {
                        format!("Ekran {}", out.len() + 1)
                    } else {
                        raw_name
                    };

                    out.push(DisplayItem {
                        display_id: di.displayID,
                        adapter_index: adp_idx,
                        display_index: disp_idx,
                        name,
                        device_name: dev_name.clone(),
                        saturation: sat,
                        brightness: brt,
                        contrast: cnt,
                        hue,
                        temperature: tmp,
                        gpu_scaling_supported: gpu_sup,
                        gpu_scaling_enabled: gpu_cur,
                        aspect_supported: asp_sup,
                        preserve_aspect: asp_cur,
                    });
                }

                LocalFree(disp_ptr as *mut c_void);
            }
        }

        if out.is_empty() {
            self.last_error = Some("AMD kontrolünde aktif ekran bulunamadı.".into());
        } else {
            self.last_error = None;
        }
        out
    }

    pub fn set_color(&mut self, item: &mut DisplayItem, kind: ColorKind, value: i32) -> bool {
        if !self.initialized {
            return false;
        }
        let ch = *item.channel(kind);
        if !ch.supported {
            return false;
        }
        let step = ch.step.max(1);
        let snapped = ch.min + ((value.clamp(ch.min, ch.max) - ch.min + step / 2) / step) * step;
        let clamped = snapped.clamp(ch.min, ch.max);

        unsafe {
            if kind == ColorKind::Temperature {
                if let Some(f_src) = self.fn_temp_source_set {
                    let _ = f_src(item.adapter_index, item.display_index, ADL_TEMP_SOURCE_USER);
                }
            }
            let rc = (self.fn_color_set.unwrap())(item.adapter_index, item.display_index, kind.adl_flag(), clamped);
            if rc == 0 || rc == 1 {
                item.channel_mut(kind).current = clamped;
                self.last_error = None;
                true
            } else {
                self.last_error = Some(format!("Renk ayarlanamadı (kod: {}).", rc));
                false
            }
        }
    }

    pub fn reset_all_colors(&mut self, item: &mut DisplayItem) -> bool {
        let mut ok = true;
        for kind in [
            ColorKind::Saturation,
            ColorKind::Brightness,
            ColorKind::Contrast,
            ColorKind::Hue,
            ColorKind::Temperature,
        ] {
            let def = item.channel(kind).default;
            if item.channel(kind).supported && !self.set_color(item, kind, def) {
                ok = false;
            }
        }
        ok
    }

    pub fn set_gpu_scaling(&mut self, item: &mut DisplayItem, enabled: bool) -> bool {
        if !self.initialized || !item.gpu_scaling_supported {
            return false;
        }
        if let Some(f) = self.fn_img_exp_set {
            let rc = unsafe { f(item.adapter_index, item.display_index, if enabled { 1 } else { 0 }) };
            if rc == 0 || rc == 1 {
                item.gpu_scaling_enabled = enabled;
                self.last_error = None;
                return true;
            }
            self.last_error = Some(format!("GPU ölçekleme ayarlanamadı (kod: {}).", rc));
        }
        false
    }

    pub fn set_stretched(&mut self, item: &mut DisplayItem, stretched: bool) -> bool {
        if !self.initialized || !item.aspect_supported {
            return false;
        }
        // Full-panel stretching works best with GPU scaling enabled.
        if stretched && item.gpu_scaling_supported && !item.gpu_scaling_enabled {
            let _ = self.set_gpu_scaling(item, true);
        }
        if let Some(f) = self.fn_aspect_set {
            // preserve_aspect = 0 -> Full Panel (Stretched), 1 -> Preserve Aspect Ratio
            let val = if stretched { 0 } else { 1 };
            let rc = unsafe { f(item.adapter_index, item.display_index, val) };
            if rc == 0 || rc == 1 {
                item.preserve_aspect = !stretched;
                self.last_error = None;
                return true;
            }
            self.last_error = Some(format!("Ölçekleme modu ayarlanamadı (kod: {}).", rc));
        }
        false
    }

    pub fn list_custom_resolutions(&mut self, item: &DisplayItem) -> Vec<CustomResEntry> {
        let mut out = Vec::new();
        if !self.initialized {
            return out;
        }
        let Some(f_list) = self.fn_timing_list_x2 else { return out };
        unsafe {
            let mut n: c_int = 0;
            let mut ptr_list: *mut ADLDisplayModeInfo = ptr::null_mut();
            let rc = f_list(item.adapter_index, item.display_id, &mut n, &mut ptr_list);
            if rc == 0 && !ptr_list.is_null() && n > 0 {
                let slice = std::slice::from_raw_parts(ptr_list, n as usize);
                for m in slice {
                    out.push(CustomResEntry {
                        width: m.iPelsWidth,
                        height: m.iPelsHeight,
                        refresh: m.iRefreshRate,
                        standard: m.iTimingStandard,
                    });
                }
            }
            if !ptr_list.is_null() {
                LocalFree(ptr_list as *mut c_void);
            }
        }
        out
    }

    pub fn add_custom_resolution(&mut self, item: &DisplayItem, width: i32, height: i32, refresh_hz: i32, prefer_cvt_rb: bool) -> Result<(), String> {
        if !self.initialized {
            return Err("AMD sürücüsü bağlı değil.".into());
        }
        let (Some(f_get), Some(f_set)) = (self.fn_timing_x2_get, self.fn_timing_set) else {
            return Err("Özel çözünürlük API'si desteklenmiyor.".into());
        };
        if width < 640 || height < 480 || width > 7680 || height > 4320 || refresh_hz < 24 || refresh_hz > 500 {
            return Err("Geçersiz çözünürlük veya Hz aralığı.".into());
        }

        let order = if prefer_cvt_rb {
            [ADL_TIMING_CVT_RB, ADL_TIMING_CVT]
        } else {
            [ADL_TIMING_CVT, ADL_TIMING_CVT_RB]
        };

        unsafe {
            let mut computed: Option<ADLDisplayModeInfo> = None;
            for std_flag in order {
                let mut mode_in = ADLDisplayModeX2 {
                    iWidth: width,
                    iHeight: height,
                    iScanType: 0, // Progressive
                    iRefreshRate: refresh_hz,
                    iTimingStandard: std_flag,
                };
                let mut mode_out: ADLDisplayModeInfo = zeroed();
                let grc = f_get(item.adapter_index, item.display_id, &mut mode_in, &mut mode_out);
                if grc == 0 && mode_out.iPelsWidth == width && mode_out.iPelsHeight == height {
                    computed = Some(mode_out);
                    break;
                }
            }

            let mut mode_info = computed.ok_or_else(|| {
                format!("{}x{}@{}Hz için zamanlama hesaplanamadı.", width, height, refresh_hz)
            })?;

            let src = f_set(item.adapter_index, item.display_index, &mut mode_info, 1);
            if src == 0 || src == 1 {
                self.last_error = None;
                Ok(())
            } else {
                let msg = format!("Özel çözünürlük eklenemedi (kod: {}).", src);
                self.last_error = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn delete_custom_resolution(&mut self, item: &DisplayItem, width: i32, height: i32, refresh_hz: i32, standard: i32) -> Result<(), String> {
        if !self.initialized {
            return Err("AMD sürücüsü bağlı değil.".into());
        }
        let Some(f_del) = self.fn_timing_delete else {
            return Err("Silme API'si desteklenmiyor.".into());
        };
        unsafe {
            let mut mode = ADLDisplayModeX2 {
                iWidth: width,
                iHeight: height,
                iScanType: 0,
                iRefreshRate: refresh_hz,
                iTimingStandard: if standard != 0 { standard } else { ADL_TIMING_CVT_RB },
            };
            let rc = f_del(item.adapter_index, item.display_id, &mut mode, 1);
            if rc == 0 || rc == 1 {
                self.last_error = None;
                Ok(())
            } else {
                let msg = format!("Özel çözünürlük silinemedi (kod: {}).", rc);
                self.last_error = Some(msg.clone());
                Err(msg)
            }
        }
    }
}

impl Drop for AdlController {
    fn drop(&mut self) {
        unsafe {
            if self.initialized {
                if let Some(f) = self.fn_destroy {
                    let _ = f();
                }
                self.initialized = false;
            }
            if !self.module.is_null() {
                FreeLibrary(self.module);
                self.module = ptr::null_mut();
            }
        }
    }
}
