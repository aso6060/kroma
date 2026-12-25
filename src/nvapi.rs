#![allow(non_snake_case, dead_code)]

use crate::win32::{FreeLibrary, GetProcAddress, LoadLibraryA, HMODULE};
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::mem::{size_of, transmute};
use std::ptr;

type NvDisplayHandle = *mut c_void;
type FnQueryInterface = unsafe extern "C" fn(u32) -> *const c_void;
type FnInit = unsafe extern "C" fn() -> c_int;
type FnUnload = unsafe extern "C" fn() -> c_int;
type FnEnumDisplay = unsafe extern "C" fn(c_uint, *mut NvDisplayHandle) -> c_int;
type FnGetDisplayName = unsafe extern "C" fn(NvDisplayHandle, *mut c_char) -> c_int;
type FnGetDvcEx = unsafe extern "C" fn(NvDisplayHandle, c_uint, *mut NvDisplayDvcInfoEx) -> c_int;
type FnSetDvcEx = unsafe extern "C" fn(NvDisplayHandle, c_uint, *mut NvDisplayDvcInfoEx) -> c_int;

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct NvDisplayDvcInfoEx {
    version: u32,
    current_level: i32,
    min_level: i32,
    max_level: i32,
    default_level: i32,
}

const NV_DVC_INFO_EX_VER: u32 = (1 << 16) | (size_of::<NvDisplayDvcInfoEx>() as u32);

#[derive(Clone)]
pub struct NvDisplayInfo {
    pub handle: usize,
    pub device_name: String,
    pub min_level: i32,
    pub max_level: i32,
    pub default_level: i32,
    pub current_level: i32,
}

impl NvDisplayInfo {
    /// Convert NVIDIA native DVC range (typically 0..63, default 0) to unified 0..200 scale (default 100).
    pub fn to_unified_sat(&self) -> i32 {
        let span_up = (self.max_level - self.default_level).max(1) as f32;
        if self.current_level >= self.default_level {
            100 + (((self.current_level - self.default_level) as f32 / span_up) * 100.0).round() as i32
        } else {
            let span_dn = (self.default_level - self.min_level).max(1) as f32;
            100 - (((self.default_level - self.current_level) as f32 / span_dn) * 100.0).round() as i32
        }
    }

    /// Convert unified 0..200 scale (default 100) to NVIDIA native DVC level.
    pub fn from_unified_sat(&self, sat: i32) -> i32 {
        let s = sat.clamp(0, 200);
        if s >= 100 {
            let t = (s - 100) as f32 / 100.0;
            self.default_level + (t * (self.max_level - self.default_level) as f32).round() as i32
        } else {
            let t = (100 - s) as f32 / 100.0;
            self.default_level - (t * (self.default_level - self.min_level) as f32).round() as i32
        }
    }
}

pub struct NvApiController {
    module: HMODULE,
    initialized: bool,
    fn_unload: Option<FnUnload>,
    fn_enum: Option<FnEnumDisplay>,
    fn_name: Option<FnGetDisplayName>,
    fn_get_dvc: Option<FnGetDvcEx>,
    fn_set_dvc: Option<FnSetDvcEx>,
}

impl NvApiController {
    pub fn new() -> Self {
        Self {
            module: ptr::null_mut(),
            initialized: false,
            fn_unload: None,
            fn_enum: None,
            fn_name: None,
            fn_get_dvc: None,
            fn_set_dvc: None,
        }
    }

    pub fn initialize(&mut self) -> bool {
        if self.initialized {
            return true;
        }
        unsafe {
            if self.module.is_null() {
                self.module = LoadLibraryA(b"nvapi64.dll\0".as_ptr());
                if self.module.is_null() {
                    return false;
                }
            }
            let qi_ptr = GetProcAddress(self.module, b"nvapi_QueryInterface\0".as_ptr());
            if qi_ptr.is_null() {
                return false;
            }
            let qi: FnQueryInterface = transmute(qi_ptr);
            let p_init = qi(0x0150_E828);
            let p_unload = qi(0xD22B_DD7E);
            let p_enum = qi(0x9ABD_D40D);
            let p_name = qi(0x22A7_8B05);
            let p_get = qi(0x0E45_002D);
            let p_set = qi(0x4A82_C2B1);

            if p_init.is_null() || p_enum.is_null() || p_name.is_null() || p_get.is_null() || p_set.is_null() {
                return false;
            }
            let f_init: FnInit = transmute(p_init);
            if f_init() != 0 {
                return false;
            }
            self.fn_unload = if p_unload.is_null() { None } else { Some(transmute(p_unload)) };
            self.fn_enum = Some(transmute(p_enum));
            self.fn_name = Some(transmute(p_name));
            self.fn_get_dvc = Some(transmute(p_get));
            self.fn_set_dvc = Some(transmute(p_set));
            self.initialized = true;
            true
        }
    }

    pub fn get_displays(&mut self) -> Vec<NvDisplayInfo> {
        let mut out = Vec::new();
        if !self.initialized && !self.initialize() {
            return out;
        }
        unsafe {
            let f_enum = self.fn_enum.unwrap();
            let f_name = self.fn_name.unwrap();
            let f_get = self.fn_get_dvc.unwrap();

            for i in 0..16u32 {
                let mut h: NvDisplayHandle = ptr::null_mut();
                if f_enum(i, &mut h) != 0 || h.is_null() {
                    break;
                }
                let mut name_buf = [0 as c_char; 64];
                if f_name(h, name_buf.as_mut_ptr()) != 0 {
                    continue;
                }
                let end = name_buf.iter().position(|&b| b == 0).unwrap_or(name_buf.len());
                let bytes: Vec<u8> = name_buf[..end].iter().map(|&b| b as u8).collect();
                let dev_name = String::from_utf8_lossy(&bytes).trim().to_string();

                let mut info = NvDisplayDvcInfoEx {
                    version: NV_DVC_INFO_EX_VER,
                    ..Default::default()
                };
                if f_get(h, 0, &mut info) != 0 {
                    continue;
                }
                out.push(NvDisplayInfo {
                    handle: h as usize,
                    device_name: dev_name,
                    min_level: info.min_level,
                    max_level: info.max_level,
                    default_level: info.default_level,
                    current_level: info.current_level,
                });
            }
        }
        out
    }

    pub fn set_saturation(&mut self, item: &mut NvDisplayInfo, unified_sat: i32) -> bool {
        if !self.initialized {
            return false;
        }
        let target = item.from_unified_sat(unified_sat).clamp(item.min_level, item.max_level);
        let mut info = NvDisplayDvcInfoEx {
            version: NV_DVC_INFO_EX_VER,
            current_level: target,
            min_level: item.min_level,
            max_level: item.max_level,
            default_level: item.default_level,
        };
        let rc = unsafe { (self.fn_set_dvc.unwrap())(item.handle as NvDisplayHandle, 0, &mut info) };
        if rc == 0 {
            item.current_level = target;
            true
        } else {
            false
        }
    }
}

impl Drop for NvApiController {
    fn drop(&mut self) {
        unsafe {
            if self.initialized {
                if let Some(f) = self.fn_unload {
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
