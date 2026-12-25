use crate::win32::{FreeLibrary, GetProcAddress, LoadLibraryA, BOOL, HMODULE};
use std::mem::transmute;
use std::ptr;

type FnMagInit = unsafe extern "system" fn() -> BOOL;
type FnMagUninit = unsafe extern "system" fn() -> BOOL;
type FnMagSetEffect = unsafe extern "system" fn(*const [f32; 25]) -> BOOL;

const IDENTITY: [f32; 25] = [
    1.0, 0.0, 0.0, 0.0, 0.0,
    0.0, 1.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 1.0, 0.0,
    0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Universal Windows GPU color engine powered by Windows DWM Magnification API.
/// Works on ANY GPU (Intel, NVIDIA, AMD, laptops, hybrid graphics, VMs) with 0% idle CPU.
pub struct UniversalColorEngine {
    module: HMODULE,
    initialized: bool,
    active_non_identity: bool,
    fn_init: Option<FnMagInit>,
    fn_uninit: Option<FnMagUninit>,
    fn_set: Option<FnMagSetEffect>,
}

impl UniversalColorEngine {
    pub fn new() -> Self {
        Self {
            module: ptr::null_mut(),
            initialized: false,
            active_non_identity: false,
            fn_init: None,
            fn_uninit: None,
            fn_set: None,
        }
    }

    pub fn ensure_init(&mut self) -> bool {
        if self.initialized {
            return true;
        }
        unsafe {
            if self.module.is_null() {
                self.module = LoadLibraryA(b"Magnification.dll\0".as_ptr());
                if self.module.is_null() {
                    return false;
                }
            }
            let p_init = GetProcAddress(self.module, b"MagInitialize\0".as_ptr());
            let p_uninit = GetProcAddress(self.module, b"MagUninitialize\0".as_ptr());
            let p_set = GetProcAddress(self.module, b"MagSetFullscreenColorEffect\0".as_ptr());
            if p_init.is_null() || p_uninit.is_null() || p_set.is_null() {
                return false;
            }
            let f_init: FnMagInit = transmute(p_init);
            let f_uninit: FnMagUninit = transmute(p_uninit);
            let f_set: FnMagSetEffect = transmute(p_set);
            if f_init() == 0 {
                return false;
            }
            self.fn_init = Some(f_init);
            self.fn_uninit = Some(f_uninit);
            self.fn_set = Some(f_set);
            self.initialized = true;
            true
        }
    }

    pub fn apply(
        &mut self,
        saturation: i32,  // 0..200, def 100
        brightness: i32,  // -100..100, def 0
        contrast: i32,    // 0..200, def 100
        hue_deg: i32,     // -30..30, def 0
        temp_kelvin: i32, // 4000..10000, def 6500
    ) -> bool {
        let is_default = saturation == 100
            && brightness == 0
            && contrast == 100
            && hue_deg == 0
            && temp_kelvin == 6500;

        if is_default {
            if self.initialized && self.active_non_identity {
                let ok = unsafe { (self.fn_set.unwrap())(&IDENTITY) != 0 };
                self.active_non_identity = false;
                return ok;
            }
            return true;
        }

        if !self.ensure_init() {
            return false;
        }

        let mat = build_color_matrix(saturation, brightness, contrast, hue_deg, temp_kelvin);
        let ok = unsafe { (self.fn_set.unwrap())(&mat) != 0 };
        if ok {
            self.active_non_identity = true;
        }
        ok
    }

    pub fn reset(&mut self) {
        if self.initialized && self.active_non_identity {
            unsafe {
                if let Some(f) = self.fn_set {
                    let _ = f(&IDENTITY);
                }
            }
            self.active_non_identity = false;
        }
    }
}

impl Drop for UniversalColorEngine {
    fn drop(&mut self) {
        self.reset();
        unsafe {
            if self.initialized {
                if let Some(f) = self.fn_uninit {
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

/// Row-vector 5x5 matrix multiplication: result = a * b (applies `a` first, then `b`).
fn mul5(a: &[f32; 25], b: &[f32; 25]) -> [f32; 25] {
    let mut out = [0.0f32; 25];
    for r in 0..5 {
        for c in 0..5 {
            let mut sum = 0.0f32;
            for k in 0..5 {
                sum += a[r * 5 + k] * b[k * 5 + c];
            }
            out[r * 5 + c] = sum;
        }
    }
    out
}

/// Tanner Helland Planckian blackbody approximation normalized so 6500K == (1.0, 1.0, 1.0).
fn kelvin_rgb(kelvin: i32) -> (f32, f32, f32) {
    fn raw(k: f32) -> (f32, f32, f32) {
        let t = (k / 100.0).clamp(10.0, 400.0);
        let r = if t <= 66.0 {
            255.0
        } else {
            (329.69873 * (t - 60.0).powf(-0.13320476)).clamp(0.0, 255.0)
        };
        let g = if t <= 66.0 {
            (99.470802 * t.ln() - 161.11957).clamp(0.0, 255.0)
        } else {
            (288.12217 * (t - 60.0).powf(-0.07551485)).clamp(0.0, 255.0)
        };
        let b = if t >= 66.0 {
            255.0
        } else if t <= 19.0 {
            0.0
        } else {
            (138.51773 * (t - 10.0).ln() - 305.0448).clamp(0.0, 255.0)
        };
        (r / 255.0, g / 255.0, b / 255.0)
    }

    if kelvin == 6500 {
        return (1.0, 1.0, 1.0);
    }
    let (r, g, b) = raw(kelvin as f32);
    let (r0, g0, b0) = raw(6500.0);
    let rn = r / r0.max(0.01);
    let gn = g / g0.max(0.01);
    let bn = b / b0.max(0.01);
    let peak = rn.max(gn).max(bn).max(1.0);
    (rn / peak, gn / peak, bn / peak)
}

fn build_color_matrix(
    saturation: i32,
    brightness: i32,
    contrast: i32,
    hue_deg: i32,
    temp_kelvin: i32,
) -> [f32; 25] {
    // 1. Color Temperature white-point scaling
    let (tr, tg, tb) = kelvin_rgb(temp_kelvin);
    let m_temp = [
        tr,  0.0, 0.0, 0.0, 0.0,
        0.0, tg,  0.0, 0.0, 0.0,
        0.0, 0.0, tb,  0.0, 0.0,
        0.0, 0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 0.0, 1.0,
    ];

    // 2. Saturation / Vibrance (Rec.709 luminance weights)
    let s = (saturation as f32 / 100.0).clamp(0.0, 2.5);
    let inv = 1.0 - s;
    let rw = 0.2126 * inv;
    let gw = 0.7152 * inv;
    let bw = 0.0722 * inv;
    let m_sat = [
        rw + s, rw,     rw,     0.0, 0.0,
        gw,     gw + s, gw,     0.0, 0.0,
        bw,     bw,     bw + s, 0.0, 0.0,
        0.0,    0.0,    0.0,    1.0, 0.0,
        0.0,    0.0,    0.0,    0.0, 1.0,
    ];

    // 3. Hue rotation around (1, 1, 1) axis
    let rad = (hue_deg as f32).to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let one_third: f32 = 1.0 / 3.0;
    let sqrt_third = one_third.sqrt();
    let c00 = cos_a + one_third * (1.0 - cos_a);
    let c01 = one_third * (1.0 - cos_a) - sqrt_third * sin_a;
    let c02 = one_third * (1.0 - cos_a) + sqrt_third * sin_a;
    let m_hue = [
        c00, c01, c02, 0.0, 0.0,
        c02, c00, c01, 0.0, 0.0,
        c01, c02, c00, 0.0, 0.0,
        0.0, 0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 0.0, 1.0,
    ];

    // 4. Contrast & Brightness (row-vector translation lives in row 4)
    let c = (contrast as f32 / 100.0).clamp(0.1, 2.5);
    let b = (brightness as f32 / 220.0).clamp(-0.5, 0.5);
    let offset = 0.5 * (1.0 - c) + b;
    let m_cb = [
        c,      0.0,    0.0,    0.0, 0.0,
        0.0,    c,      0.0,    0.0, 0.0,
        0.0,    0.0,    c,      0.0, 0.0,
        0.0,    0.0,    0.0,    1.0, 0.0,
        offset, offset, offset, 0.0, 1.0,
    ];

    let mut m = mul5(&m_temp, &m_sat);
    if hue_deg != 0 {
        m = mul5(&m, &m_hue);
    }
    mul5(&m, &m_cb)
}
