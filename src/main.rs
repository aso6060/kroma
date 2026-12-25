#![windows_subsystem = "windows"]

mod adl;
mod config;
mod custom_res_dlg;
mod display;
mod engine;
mod mag;
mod nvapi;
mod win32;

use adl::{ColorKind, CustomResEntry};
use config::{is_autostart_enabled, load_config, save_config, set_autostart, AppConfig};
use custom_res_dlg::show_custom_res_dialog;
use display::{change_display_mode, query_display_modes, DdcBacklight, DisplayMode, DisplayModesInfo};
use engine::{ColorState, DisplayEngine, UnifiedDisplay};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr;
use std::time::Instant;
use win32::*;

const CLASS_NAME: &str = "KromaRustWnd";
const MUTEX_NAME: &str = "Local\\KromaAppV2";

const WM_TRAY: u32 = WM_USER + 1;
const WM_SHOW_EXISTING: u32 = WM_USER + 2;
const TRAY_UID: u32 = 1;
const TIMER_REVERT: usize = 1;

const IDM_TOGGLE: usize = 1001;
const IDM_REFRESH: usize = 1002;
const IDM_STRETCHED: usize = 1003;
const IDM_UNIVERSAL: usize = 1004;
const IDM_EXIT: usize = 1005;
const IDM_PRESET_BASE: usize = 1100;
const IDM_DISPLAY_BASE: usize = 1200;
const IDM_PROFILE_BASE: usize = 1300;
const IDM_RES_BASE: usize = 1400;
const IDM_ALLMODES_BASE: usize = 1500;
const IDM_CUSTOM_APPLY_BASE: usize = 1700;
const IDM_CUSTOM_DEL_BASE: usize = 1800;

const HOTKEY_BASE: i32 = 100;
const SAT_PRESETS: [i32; 5] = [100, 130, 155, 180, 200];

const QUICK_RES: [(u32, u32, bool); 8] = [
    (1920, 1080, false),
    (1680, 1050, false),
    (1600, 900, false),
    (1440, 1080, true),
    (1280, 1024, false),
    (1280, 960, true),
    (1280, 720, false),
    (1024, 768, false),
];

// Palette
const COL_BG: COLORREF = rgb(17, 18, 23);
const COL_CARD: COLORREF = rgb(25, 27, 34);
const COL_SURFACE: COLORREF = rgb(34, 37, 46);
const COL_SURFACE_HOVER: COLORREF = rgb(48, 52, 65);
const COL_BORDER: COLORREF = rgb(52, 56, 70);
const COL_BORDER_HOVER: COLORREF = rgb(86, 92, 112);
const COL_ACCENT: COLORREF = rgb(224, 58, 58);
const COL_ACCENT_LIGHT: COLORREF = rgb(255, 104, 78);
const COL_AMBER: COLORREF = rgb(214, 138, 36);
const COL_AMBER_BG: COLORREF = rgb(52, 38, 18);
const COL_TRACK_BG: COLORREF = rgb(46, 49, 60);
const COL_TICK: COLORREF = rgb(128, 134, 154);
const COL_TEXT: COLORREF = rgb(242, 244, 250);
const COL_TEXT_SUB: COLORREF = rgb(182, 188, 204);
const COL_TEXT_DIM: COLORREF = rgb(124, 130, 148);
const COL_DISABLED_BG: COLORREF = rgb(26, 28, 35);
const COL_DISABLED_FG: COLORREF = rgb(90, 94, 108);
const COL_ERR: COLORREF = rgb(242, 100, 100);

#[derive(Copy, Clone, PartialEq, Eq)]
enum Tab {
    Color,
    Display,
    Profiles,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum SliderId {
    Saturation,
    Brightness,
    Contrast,
    Hue,
    Temperature,
    DdcBacklight,
}

impl SliderId {
    const ALL: [SliderId; 6] = [
        SliderId::Saturation,
        SliderId::Brightness,
        SliderId::Contrast,
        SliderId::Hue,
        SliderId::Temperature,
        SliderId::DdcBacklight,
    ];

    fn color_kind(self) -> Option<ColorKind> {
        match self {
            SliderId::Saturation => Some(ColorKind::Saturation),
            SliderId::Brightness => Some(ColorKind::Brightness),
            SliderId::Contrast => Some(ColorKind::Contrast),
            SliderId::Hue => Some(ColorKind::Hue),
            SliderId::Temperature => Some(ColorKind::Temperature),
            SliderId::DdcBacklight => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            SliderId::Saturation => "Doygunluk (Vibrance)",
            SliderId::Brightness => "Parlaklık",
            SliderId::Contrast => "Kontrast",
            SliderId::Hue => "Renk Tonu (Hue)",
            SliderId::Temperature => "Renk Sıcaklığı",
            SliderId::DdcBacklight => "Monitör Işığı (DDC)",
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum HitTarget {
    None,
    DisplaySelect,
    EngineToggle,
    Pin,
    Refresh,
    Tab(Tab),
    // Color tab
    Slider(SliderId),
    SatPreset(usize),
    ResetColors,
    NightToggle,
    // Display tab
    RevertKeep,
    RevertUndo,
    QuickRes(usize),
    HzBtn(usize),
    GpuScaleToggle,
    ModeStretched,
    ModeAspect,
    AddCustomRes,
    CustomResList,
    AllModesMenu,
    // Profiles tab
    ProfileApply(usize),
    ProfileSave(usize),
    HotkeysToggle,
    AutostartToggle,
}

struct PendingRevert {
    prev_mode: DisplayMode,
    new_mode: DisplayMode,
    seconds_left: u32,
}

struct Layout {
    client_w: i32,
    client_h: i32,
    display_rect: RECT,
    engine_rect: RECT,
    pin_rect: RECT,
    refresh_rect: RECT,
    tab_bar: RECT,
    tab_rects: [RECT; 3],
    // Color tab
    slider_rows: [(RECT, RECT); 6],
    sat_presets: [RECT; 5],
    reset_colors_rect: RECT,
    night_toggle_rect: RECT,
    // Display tab
    mode_card: RECT,
    revert_keep_rect: RECT,
    revert_undo_rect: RECT,
    quick_res_rects: [RECT; 8],
    hz_rects: [RECT; 6],
    gpu_scale_rect: RECT,
    stretched_rect: RECT,
    aspect_rect: RECT,
    add_custom_rect: RECT,
    custom_list_rect: RECT,
    all_modes_rect: RECT,
    // Profiles tab
    profile_cards: [RECT; 4],
    profile_apply_rects: [RECT; 4],
    profile_save_rects: [RECT; 4],
    hotkeys_rect: RECT,
    autostart_rect: RECT,
    // Footer
    status_rect: RECT,
}

struct Fonts {
    header: HFONT,
    small: HFONT,
    tiny: HFONT,
    section: HFONT,
    big: HFONT,
    button: HFONT,
    icon_btn: HFONT,
    status: HFONT,
}

impl Fonts {
    unsafe fn create(scale: f32) -> Self {
        let mk = |pt: f32, weight: i32, face: &str| -> HFONT {
            let h = -((pt * scale * 96.0 / 72.0).round() as i32);
            let wface = to_wide(face);
            CreateFontW(
                h,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                DEFAULT_PITCH,
                wface.as_ptr(),
            )
        };
        Self {
            header: mk(9.3, 600, "Segoe UI"),
            small: mk(8.2, 600, "Segoe UI"),
            tiny: mk(7.7, 400, "Segoe UI"),
            section: mk(7.8, 700, "Segoe UI"),
            big: mk(15.5, 700, "Segoe UI"),
            button: mk(8.8, 600, "Segoe UI"),
            icon_btn: mk(10.5, 700, "Segoe UI Symbol"),
            status: mk(8.0, 400, "Segoe UI"),
        }
    }

    unsafe fn destroy(&mut self) {
        for f in [
            self.header,
            self.small,
            self.tiny,
            self.section,
            self.big,
            self.button,
            self.icon_btn,
            self.status,
        ] {
            if !f.is_null() {
                DeleteObject(f as HGDIOBJ);
            }
        }
    }
}

struct AppState {
    hwnd: HWND,
    tray_icon: HICON,
    taskbar_created_msg: u32,
    scale: f32,
    layout: Layout,
    fonts: Fonts,
    tab: Tab,
    engine: DisplayEngine,
    selected_display: usize, // index into engine.displays
    modes: DisplayModesInfo,
    shown_hz: Vec<u32>,
    custom_res_list: Vec<CustomResEntry>,
    all_modes_cache: Vec<(u32, u32, u32)>,
    ddc: DdcBacklight,
    ddc_preview: u32,
    last_ddc_send: Instant,
    config: AppConfig,
    autostart: bool,
    top_most: bool,
    hover: HitTarget,
    dragging_slider: Option<SliderId>,
    tracking_mouse: bool,
    pending_revert: Option<PendingRevert>,
    status_text: String,
    status_is_error: bool,
    tray_added: bool,
}

impl AppState {
    fn s(&self, px: i32) -> i32 {
        (px as f32 * self.scale).round() as i32
    }

    fn compute_layout(scale: f32) -> Layout {
        let sc = |px: i32| (px as f32 * scale).round() as i32;
        let client_w = sc(424);
        let client_h = sc(480);
        let pad = sc(16);
        let inner_w = client_w - pad * 2;

        // Top header: Display name | Engine badge | Pin | Refresh
        let top_y = sc(12);
        let top_h = sc(26);
        let refresh_w = sc(28);
        let pin_w = sc(48);
        let eng_w = sc(96);
        let refresh_rect = RECT::new(client_w - pad - refresh_w, top_y, client_w - pad, top_y + top_h);
        let pin_rect = RECT::new(refresh_rect.left - sc(5) - pin_w, top_y, refresh_rect.left - sc(5), top_y + top_h);
        let engine_rect = RECT::new(pin_rect.left - sc(5) - eng_w, top_y, pin_rect.left - sc(5), top_y + top_h);
        let display_rect = RECT::new(pad, top_y, engine_rect.left - sc(6), top_y + top_h);

        // Tab bar
        let tab_bar = RECT::new(pad, sc(46), client_w - pad, sc(76));
        let tab_pad = sc(3);
        let tab_w = (tab_bar.width() - tab_pad * 4) / 3;
        let mut tab_rects = [RECT::default(); 3];
        for i in 0..3 {
            let x = tab_bar.left + tab_pad + (i as i32) * (tab_w + tab_pad);
            let r = if i == 2 { tab_bar.right - tab_pad } else { x + tab_w };
            tab_rects[i] = RECT::new(x, tab_bar.top + tab_pad, r, tab_bar.bottom - tab_pad);
        }

        // TAB 1: COLOR
        let mut slider_rows = [(RECT::default(), RECT::default()); 6];
        let y0 = sc(88);
        slider_rows[0] = (
            RECT::new(pad, y0, client_w - pad, y0 + sc(18)),
            RECT::new(pad, y0 + sc(18), client_w - pad, y0 + sc(42)),
        );
        let py = y0 + sc(45);
        let ph = sc(24);
        let pgap = sc(6);
        let pw = (inner_w - pgap * 4) / 5;
        let mut sat_presets = [RECT::default(); 5];
        for i in 0..5 {
            let x = pad + (i as i32) * (pw + pgap);
            let r = if i == 4 { client_w - pad } else { x + pw };
            sat_presets[i] = RECT::new(x, py, r, py + ph);
        }

        let mut cy = py + ph + sc(12);
        let row_step = sc(45);
        for idx in 1..6 {
            slider_rows[idx] = (
                RECT::new(pad, cy, client_w - pad, cy + sc(17)),
                RECT::new(pad, cy + sc(17), client_w - pad, cy + sc(40)),
            );
            cy += row_step;
        }

        let btn_row_y = sc(408);
        let half_gap = sc(8);
        let half_w = (inner_w - half_gap) / 2;
        let reset_colors_rect = RECT::new(pad, btn_row_y, pad + half_w, btn_row_y + sc(30));
        let night_toggle_rect = RECT::new(pad + half_w + half_gap, btn_row_y, client_w - pad, btn_row_y + sc(30));

        // TAB 2: DISPLAY
        let mode_card = RECT::new(pad, sc(88), client_w - pad, sc(136));
        let revert_undo_rect = RECT::new(mode_card.right - sc(74), mode_card.top + sc(10), mode_card.right - sc(10), mode_card.bottom - sc(10));
        let revert_keep_rect = RECT::new(revert_undo_rect.left - sc(68), mode_card.top + sc(10), revert_undo_rect.left - sc(6), mode_card.bottom - sc(10));

        let qy = sc(164);
        let qh = sc(34);
        let qgap_x = sc(6);
        let qgap_y = sc(6);
        let qw = (inner_w - qgap_x * 3) / 4;
        let mut quick_res_rects = [RECT::default(); 8];
        for i in 0..8 {
            let col = (i % 4) as i32;
            let row = (i / 4) as i32;
            let x = pad + col * (qw + qgap_x);
            let r = if col == 3 { client_w - pad } else { x + qw };
            let y = qy + row * (qh + qgap_y);
            quick_res_rects[i] = RECT::new(x, y, r, y + qh);
        }

        let hzy = sc(266);
        let hzh = sc(30);
        let hz_gap = sc(6);
        let hz_w = (inner_w - hz_gap * 5) / 6;
        let mut hz_rects = [RECT::default(); 6];
        for i in 0..6 {
            let x = pad + (i as i32) * (hz_w + hz_gap);
            let r = if i == 5 { client_w - pad } else { x + hz_w };
            hz_rects[i] = RECT::new(x, hzy, r, hzy + hzh);
        }

        let scy = sc(326);
        let sch = sc(32);
        let sc_gap = sc(6);
        let sc_w1 = sc(116);
        let sc_w2 = sc(152);
        let gpu_scale_rect = RECT::new(pad, scy, pad + sc_w1, scy + sch);
        let stretched_rect = RECT::new(gpu_scale_rect.right + sc_gap, scy, gpu_scale_rect.right + sc_gap + sc_w2, scy + sch);
        let aspect_rect = RECT::new(stretched_rect.right + sc_gap, scy, client_w - pad, scy + sch);

        let cusy = sc(388);
        let cush = sc(34);
        let cgap = sc(6);
        let cw1 = sc(156);
        let cw2 = sc(122);
        let add_custom_rect = RECT::new(pad, cusy, pad + cw1, cusy + cush);
        let custom_list_rect = RECT::new(add_custom_rect.right + cgap, cusy, add_custom_rect.right + cgap + cw2, cusy + cush);
        let all_modes_rect = RECT::new(custom_list_rect.right + cgap, cusy, client_w - pad, cusy + cush);

        // TAB 3: PROFILES
        let mut profile_cards = [RECT::default(); 4];
        let mut profile_apply_rects = [RECT::default(); 4];
        let mut profile_save_rects = [RECT::default(); 4];
        let card_h = sc(66);
        let card_gap = sc(8);
        for i in 0..4 {
            let y = sc(88) + (i as i32) * (card_h + card_gap);
            let card = RECT::new(pad, y, client_w - pad, y + card_h);
            profile_cards[i] = card;
            let save_r = RECT::new(card.right - sc(64), y + sc(18), card.right - sc(10), y + sc(48));
            let apply_r = RECT::new(save_r.left - sc(66), y + sc(18), save_r.left - sc(6), y + sc(48));
            profile_save_rects[i] = save_r;
            profile_apply_rects[i] = apply_r;
        }

        let set_y = sc(390);
        let hotkeys_rect = RECT::new(pad, set_y, pad + half_w, set_y + sc(34));
        let autostart_rect = RECT::new(pad + half_w + half_gap, set_y, client_w - pad, set_y + sc(34));

        let status_rect = RECT::new(pad, sc(448), client_w - pad, sc(472));

        Layout {
            client_w,
            client_h,
            display_rect,
            engine_rect,
            pin_rect,
            refresh_rect,
            tab_bar,
            tab_rects,
            slider_rows,
            sat_presets,
            reset_colors_rect,
            night_toggle_rect,
            mode_card,
            revert_keep_rect,
            revert_undo_rect,
            quick_res_rects,
            hz_rects,
            gpu_scale_rect,
            stretched_rect,
            aspect_rect,
            add_custom_rect,
            custom_list_rect,
            all_modes_rect,
            profile_cards,
            profile_apply_rects,
            profile_save_rects,
            hotkeys_rect,
            autostart_rect,
            status_rect,
        }
    }

    fn current_display(&self) -> Option<&UnifiedDisplay> {
        self.engine
            .displays
            .get(self.selected_display)
            .or_else(|| self.engine.displays.first())
    }

    fn active_device_name(&self) -> String {
        self.current_display()
            .map(|d| d.device_name.clone())
            .unwrap_or_default()
    }

    fn current_sat(&self) -> i32 {
        self.current_display().map(|d| d.color.saturation).unwrap_or(100)
    }

    fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status_text = msg.into();
        self.status_is_error = is_err;
    }

    fn refresh_modes_and_custom(&mut self) {
        let dev = self.active_device_name();
        self.modes = query_display_modes(&dev);

        let all_rates = self.modes.current_rates();
        let mut rates = all_rates.clone();
        rates.retain(|&hz| !(hz == 59 && all_rates.contains(&60)) && !(hz == 119 && all_rates.contains(&120)));
        if rates.len() > 6 {
            rates = rates[rates.len() - 6..].to_vec();
        }
        self.shown_hz = rates;
        self.custom_res_list = self.engine.list_custom_res(self.selected_display);
    }

    fn load_all(&mut self, open_ddc: bool) {
        let primary_modes = query_display_modes("");
        self.engine.refresh(Some(&primary_modes));
        if self.selected_display >= self.engine.displays.len() {
            self.selected_display = 0;
        }
        self.refresh_modes_and_custom();

        if open_ddc {
            let dev = self.active_device_name();
            self.ddc.open_for_device(&dev);
            self.ddc_preview = self.ddc.current;
            // Enrich generic display name using DDC/CI physical monitor description if available
            if let Some(ref ddc_name) = self.ddc.monitor_name {
                if let Some(disp) = self.engine.displays.get_mut(self.selected_display) {
                    if disp.name.starts_with("Ekran ") {
                        disp.name = ddc_name.clone();
                    }
                }
            }
        }

        let backend_lbl = self
            .current_display()
            .map(|d| d.backend.short_label())
            .unwrap_or("Evrensel DWM");
        self.set_status(
            format!("{} · Alta alınca sağ alt tepsiye gizlenir", backend_lbl),
            false,
        );
        self.update_tray_tooltip();
        self.redraw();
    }

    fn register_hotkeys(&self) {
        unsafe {
            for i in 0..4 {
                UnregisterHotKey(self.hwnd, HOTKEY_BASE + i);
            }
            if self.config.hotkeys_enabled {
                for i in 0..4 {
                    RegisterHotKey(
                        self.hwnd,
                        HOTKEY_BASE + i,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        0x31 + i as u32,
                    );
                }
            }
        }
    }

    fn slider_info(&self, id: SliderId) -> (bool, i32, i32, i32, i32, i32) {
        if let Some(kind) = id.color_kind() {
            let (min, max, def, step) = ColorState::bounds(kind);
            let cur = self.current_display().map(|d| d.color.get(kind)).unwrap_or(def);
            return (true, cur, def, min, max, step);
        }
        (
            self.ddc.supported,
            self.ddc_preview as i32,
            100,
            self.ddc.min as i32,
            self.ddc.max as i32,
            1,
        )
    }

    fn format_slider_val(&self, id: SliderId, val: i32) -> String {
        match id {
            SliderId::Saturation => format!("{}", val),
            SliderId::Brightness => if val > 0 { format!("+{}", val) } else { format!("{}", val) },
            SliderId::Contrast => format!("{}", val),
            SliderId::Hue => if val > 0 { format!("+{}°", val) } else { format!("{}°", val) },
            SliderId::Temperature => format!("{}K", val),
            SliderId::DdcBacklight => format!("{}%", val),
        }
    }

    fn apply_color_kind(&mut self, kind: ColorKind, value: i32) {
        let ok = self.engine.set_color(self.selected_display, kind, value);
        if !ok {
            let err = self.engine.last_error.clone().unwrap_or_else(|| "Renk ayarlanamadı.".into());
            self.set_status(err, true);
        } else {
            let lbl = self
                .current_display()
                .map(|d| d.backend.short_label())
                .unwrap_or("Kroma");
            self.set_status(format!("{} · Anında uygulandı", lbl), false);
        }
        if kind == ColorKind::Saturation {
            self.update_tray_tooltip();
        }
        self.redraw();
    }

    fn apply_slider(&mut self, id: SliderId, value: i32, force_ddc: bool) {
        if let Some(kind) = id.color_kind() {
            self.apply_color_kind(kind, value);
        } else if self.ddc.supported {
            let v = value.clamp(self.ddc.min as i32, self.ddc.max as i32) as u32;
            self.ddc_preview = v;
            let now = Instant::now();
            if force_ddc || now.duration_since(self.last_ddc_send).as_millis() >= 65 {
                self.last_ddc_send = now;
                let dev = self.active_device_name();
                if self.ddc.set_brightness(v, &dev) {
                    self.set_status(format!("Monitör ışığı: {}%", v), false);
                }
            }
            self.redraw();
        }
    }

    fn reset_all_colors(&mut self) {
        self.engine.reset_all_colors(self.selected_display);
        self.set_status("Tüm renk ayarları varsayılana sıfırlandı.", false);
        self.update_tray_tooltip();
        self.redraw();
    }

    fn toggle_night_mode(&mut self) {
        let cur_temp = self.current_display().map(|d| d.color.temperature).unwrap_or(6500);
        let is_warm = cur_temp <= 5200;
        let target = if is_warm { 6500 } else { 4800 };
        self.apply_color_kind(ColorKind::Temperature, target);
        self.set_status(
            if is_warm { "Gece ışığı kapatıldı (6500K)" } else { "Gece ışığı açıldı (4800K)" },
            false,
        );
        self.redraw();
    }

    fn toggle_engine_mode(&mut self) {
        let next = !self.config.force_universal_color;
        self.config.force_universal_color = next;
        save_config(&self.config);
        let m = self.modes.clone();
        self.engine.set_force_universal(next, Some(&m));
        let lbl = self
            .current_display()
            .map(|d| d.backend.short_label())
            .unwrap_or("Evrensel DWM");
        self.set_status(
            if next {
                "Renk motoru: Evrensel DWM (tüm GPU'larla uyumlu)".into()
            } else {
                format!("Renk motoru: Otomatik ({})", lbl)
            },
            false,
        );
        self.update_tray_tooltip();
        self.redraw();
    }

    fn toggle_gpu_scaling(&mut self) {
        match self.engine.toggle_gpu_scaling(self.selected_display) {
            Ok(on) => self.set_status(
                if on { "GPU Ölçekleme açıldı." } else { "GPU Ölçekleme kapatıldı." },
                false,
            ),
            Err(e) => self.set_status(e, true),
        }
        self.redraw();
    }

    fn set_stretched_mode(&mut self, stretched: bool) {
        match self.engine.set_stretched(self.selected_display, stretched) {
            Ok(()) => self.set_status(
                if stretched {
                    "Ölçekleme: Tam Panel (4:3 Stretched)"
                } else {
                    "Ölçekleme: En-Boy Oranı Korunuyor"
                },
                false,
            ),
            Err(e) => self.set_status(e, true),
        }
        self.redraw();
    }

    fn switch_resolution(&mut self, width: u32, height: u32, req_hz: Option<u32>, auto_create_custom: bool, confirm_safety: bool) {
        let dev = self.active_device_name();
        let prev_mode = self.modes.current.unwrap_or(DisplayMode {
            width: 1920,
            height: 1080,
            hz: 60,
        });
        let target_hz = req_hz.unwrap_or(prev_mode.hz);

        if !self.modes.has_resolution(width, height) {
            if auto_create_custom && self.engine.supports_amd_custom_res(self.selected_display) {
                if let Err(err) = self.engine.add_custom_res(
                    self.selected_display,
                    width as i32,
                    height as i32,
                    target_hz as i32,
                ) {
                    self.set_status(err, true);
                    self.redraw();
                    return;
                }
                self.refresh_modes_and_custom();
            } else {
                self.set_status(
                    format!(
                        "{}×{} Windows modlarında yok (GPU sürücüsünden veya CRU ile eklenebilir).",
                        width, height
                    ),
                    true,
                );
                self.redraw();
                return;
            }
        }

        let hz = self
            .modes
            .best_hz_for(width, height, target_hz)
            .unwrap_or(target_hz);
        let new_mode = DisplayMode { width, height, hz };

        if new_mode == prev_mode {
            self.set_status(format!("Zaten {}×{} @ {}Hz aktif.", width, height, hz), false);
            self.redraw();
            return;
        }

        let stretched_opt = self.current_display().map(|d| d.stretched);
        match change_display_mode(&dev, new_mode, stretched_opt, !confirm_safety) {
            Ok(()) => {
                self.refresh_modes_and_custom();
                if confirm_safety {
                    self.pending_revert = Some(PendingRevert {
                        prev_mode,
                        new_mode,
                        seconds_left: 12,
                    });
                    unsafe { SetTimer(self.hwnd, TIMER_REVERT, 1000, ptr::null()); }
                    self.set_status(
                        format!("{}×{} @ {}Hz uygulandı — onaylamak için 'Koru'ya tıkla.", width, height, hz),
                        false,
                    );
                } else {
                    self.cancel_revert_timer();
                    self.set_status(format!("{}×{} @ {}Hz uygulandı.", width, height, hz), false);
                }
                self.update_tray_tooltip();
            }
            Err(e) => self.set_status(e, true),
        }
        self.redraw();
    }

    fn cancel_revert_timer(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_REVERT); }
        self.pending_revert = None;
    }

    fn keep_resolution(&mut self) {
        if let Some(pr) = self.pending_revert.take() {
            unsafe { KillTimer(self.hwnd, TIMER_REVERT); }
            let dev = self.active_device_name();
            let stretched = self.current_display().map(|d| d.stretched);
            let _ = change_display_mode(&dev, pr.new_mode, stretched, true);
            self.set_status(
                format!("{}×{} @ {}Hz kalıcı olarak kaydedildi.", pr.new_mode.width, pr.new_mode.height, pr.new_mode.hz),
                false,
            );
            self.redraw();
        }
    }

    fn undo_resolution(&mut self) {
        if let Some(pr) = self.pending_revert.take() {
            unsafe { KillTimer(self.hwnd, TIMER_REVERT); }
            let dev = self.active_device_name();
            let _ = change_display_mode(&dev, pr.prev_mode, None, true);
            self.refresh_modes_and_custom();
            self.set_status(
                format!("Eski çözünürlüğe dönüldü ({}×{} @ {}Hz).", pr.prev_mode.width, pr.prev_mode.height, pr.prev_mode.hz),
                false,
            );
            self.update_tray_tooltip();
            self.redraw();
        }
    }

    fn apply_profile(&mut self, idx: usize) {
        if idx >= self.config.profiles.len() {
            return;
        }
        let p = self.config.profiles[idx].clone();
        self.apply_color_kind(ColorKind::Saturation, p.saturation);
        self.apply_color_kind(ColorKind::Brightness, p.brightness);
        self.apply_color_kind(ColorKind::Contrast, p.contrast);
        self.apply_color_kind(ColorKind::Hue, p.hue);
        self.apply_color_kind(ColorKind::Temperature, p.temperature);
        if let Some(ddc_val) = p.ddc_brightness {
            self.ddc_preview = ddc_val;
            let dev = self.active_device_name();
            let _ = self.ddc.set_brightness(ddc_val, &dev);
        }
        if p.apply_res {
            let _ = self.engine.set_stretched(self.selected_display, p.stretched);
            self.switch_resolution(p.width, p.height, Some(p.hz), true, false);
        }
        self.set_status(format!("Profil uygulandı: {}", p.name), false);
        self.update_tray_tooltip();
        self.redraw();
    }

    fn save_current_to_profile(&mut self, idx: usize) {
        if idx >= self.config.profiles.len() {
            return;
        }
        let Some(d) = self.current_display().cloned() else { return };
        let cur_mode = self.modes.current.unwrap_or(DisplayMode {
            width: 1920,
            height: 1080,
            hz: 60,
        });
        let p = &mut self.config.profiles[idx];
        p.saturation = d.color.saturation;
        p.brightness = d.color.brightness;
        p.contrast = d.color.contrast;
        p.hue = d.color.hue;
        p.temperature = d.color.temperature;
        p.ddc_brightness = if self.ddc.supported { Some(self.ddc_preview) } else { None };
        p.width = cur_mode.width;
        p.height = cur_mode.height;
        p.hz = cur_mode.hz;
        p.stretched = d.stretched;
        let name = p.name.clone();
        save_config(&self.config);
        self.set_status(format!("Mevcut ayarlar '{}' profiline kaydedildi.", name), false);
        self.redraw();
    }

    fn slider_metrics(&self, id: SliderId) -> (i32, i32, i32) {
        let idx = SliderId::ALL.iter().position(|&s| s == id).unwrap_or(0);
        let r = self.layout.slider_rows[idx].1;
        let pad = self.s(8);
        let left = r.left + pad;
        let right = (r.right - pad).max(left + 10);
        let cy = (r.top + r.bottom) / 2;
        (left, right, cy)
    }

    fn update_slider_from_x(&mut self, id: SliderId, x: i32, force_ddc: bool) {
        let (enabled, cur, _def, min, max, step) = self.slider_info(id);
        if !enabled || max <= min {
            return;
        }
        let (left, right, _) = self.slider_metrics(id);
        let t = ((x - left) as f32 / (right - left) as f32).clamp(0.0, 1.0);
        let raw = min + (t * (max - min) as f32).round() as i32;
        let snapped = (min + ((raw - min + step / 2) / step) * step).clamp(min, max);
        if snapped != cur || force_ddc {
            self.apply_slider(id, snapped, force_ddc);
        }
    }

    fn hit_test(&self, x: i32, y: i32) -> HitTarget {
        if self.layout.pin_rect.contains(x, y) {
            return HitTarget::Pin;
        }
        if self.layout.refresh_rect.contains(x, y) {
            return HitTarget::Refresh;
        }
        if self.layout.engine_rect.contains(x, y) {
            return HitTarget::EngineToggle;
        }
        if self.engine.displays.len() > 1 && self.layout.display_rect.contains(x, y) {
            return HitTarget::DisplaySelect;
        }
        if self.layout.tab_rects[0].contains(x, y) {
            return HitTarget::Tab(Tab::Color);
        }
        if self.layout.tab_rects[1].contains(x, y) {
            return HitTarget::Tab(Tab::Display);
        }
        if self.layout.tab_rects[2].contains(x, y) {
            return HitTarget::Tab(Tab::Profiles);
        }

        match self.tab {
            Tab::Color => {
                for (i, &sid) in SliderId::ALL.iter().enumerate() {
                    let (enabled, ..) = self.slider_info(sid);
                    if enabled && self.layout.slider_rows[i].1.contains(x, y) {
                        return HitTarget::Slider(sid);
                    }
                }
                for (i, r) in self.layout.sat_presets.iter().enumerate() {
                    if r.contains(x, y) {
                        return HitTarget::SatPreset(i);
                    }
                }
                if self.layout.reset_colors_rect.contains(x, y) {
                    return HitTarget::ResetColors;
                }
                if self.layout.night_toggle_rect.contains(x, y) {
                    return HitTarget::NightToggle;
                }
            }
            Tab::Display => {
                if self.pending_revert.is_some() {
                    if self.layout.revert_keep_rect.contains(x, y) {
                        return HitTarget::RevertKeep;
                    }
                    if self.layout.revert_undo_rect.contains(x, y) {
                        return HitTarget::RevertUndo;
                    }
                }
                for (i, r) in self.layout.quick_res_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        return HitTarget::QuickRes(i);
                    }
                }
                for (i, r) in self.layout.hz_rects.iter().enumerate() {
                    if i < self.shown_hz.len() && r.contains(x, y) {
                        return HitTarget::HzBtn(i);
                    }
                }
                if self.current_display().map(|d| d.gpu_scaling_supported).unwrap_or(false)
                    && self.layout.gpu_scale_rect.contains(x, y)
                {
                    return HitTarget::GpuScaleToggle;
                }
                if self.layout.stretched_rect.contains(x, y) {
                    return HitTarget::ModeStretched;
                }
                if self.layout.aspect_rect.contains(x, y) {
                    return HitTarget::ModeAspect;
                }
                if self.engine.supports_amd_custom_res(self.selected_display) {
                    if self.layout.add_custom_rect.contains(x, y) {
                        return HitTarget::AddCustomRes;
                    }
                    if self.layout.custom_list_rect.contains(x, y) {
                        return HitTarget::CustomResList;
                    }
                }
                if self.layout.all_modes_rect.contains(x, y) {
                    return HitTarget::AllModesMenu;
                }
            }
            Tab::Profiles => {
                for i in 0..4 {
                    if self.layout.profile_apply_rects[i].contains(x, y) {
                        return HitTarget::ProfileApply(i);
                    }
                    if self.layout.profile_save_rects[i].contains(x, y) {
                        return HitTarget::ProfileSave(i);
                    }
                }
                if self.layout.hotkeys_rect.contains(x, y) {
                    return HitTarget::HotkeysToggle;
                }
                if self.layout.autostart_rect.contains(x, y) {
                    return HitTarget::AutostartToggle;
                }
            }
        }
        HitTarget::None
    }

    fn redraw(&self) {
        unsafe { InvalidateRect(self.hwnd, ptr::null(), 0); }
    }

    fn tooltip_string(&self) -> String {
        let mode_s = self
            .modes
            .current
            .map(|m| format!("{}x{}@{}Hz", m.width, m.height, m.hz))
            .unwrap_or_default();
        if let Some(d) = self.current_display() {
            format!("Kroma · Doyg {} · {} ({})", d.color.saturation, mode_s, d.name)
        } else {
            "Kroma".into()
        }
    }

    fn add_tray_icon(&mut self) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = zeroed();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = TRAY_UID;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = self.tray_icon;
            copy_wide(&mut nid.szTip, &self.tooltip_string());
            if Shell_NotifyIconW(NIM_ADD, &mut nid) != 0 {
                self.tray_added = true;
            }
        }
    }

    fn update_tray_tooltip(&self) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid: NOTIFYICONDATAW = zeroed();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = TRAY_UID;
            nid.uFlags = NIF_TIP;
            copy_wide(&mut nid.szTip, &self.tooltip_string());
            Shell_NotifyIconW(NIM_MODIFY, &mut nid);
        }
    }

    fn remove_tray_icon(&mut self) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid: NOTIFYICONDATAW = zeroed();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = TRAY_UID;
            Shell_NotifyIconW(NIM_DELETE, &mut nid);
            self.tray_added = false;
        }
    }

    fn hide_to_tray(&mut self) {
        self.ddc.close();
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
            SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
    }

    fn show_from_tray(&mut self) {
        self.refresh_modes_and_custom();
        let dev = self.active_device_name();
        self.ddc.open_for_device(&dev);
        self.ddc_preview = self.ddc.current;
        unsafe {
            ShowWindow(self.hwnd, SW_SHOW);
            ShowWindow(self.hwnd, SW_RESTORE);
            SetForegroundWindow(self.hwnd);
        }
        self.redraw();
    }

    fn toggle_visibility(&mut self) {
        unsafe {
            if IsWindowVisible(self.hwnd) != 0 {
                self.hide_to_tray();
            } else {
                self.show_from_tray();
            }
        }
    }

    fn toggle_topmost(&mut self) {
        self.top_most = !self.top_most;
        unsafe {
            SetWindowPos(
                self.hwnd,
                if self.top_most { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        self.redraw();
    }

    fn show_tray_menu(&self) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let visible = IsWindowVisible(self.hwnd) != 0;
            let toggle_txt = to_wide(if visible { "Tepsiye Gizle" } else { "Pencereyi Göster" });
            AppendMenuW(menu, MF_STRING, IDM_TOGGLE, toggle_txt.as_ptr());
            SetMenuDefaultItem(menu, IDM_TOGGLE as u32, 0);
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

            // Profiller
            let prof_menu = CreatePopupMenu();
            for (i, p) in self.config.profiles.iter().enumerate() {
                let lbl = to_wide(&format!("{}  (Ctrl+Alt+{})", p.name, i + 1));
                AppendMenuW(prof_menu, MF_STRING, IDM_PROFILE_BASE + i, lbl.as_ptr());
            }
            let prof_lbl = to_wide("Profiller");
            AppendMenuW(menu, MF_POPUP, prof_menu as usize, prof_lbl.as_ptr());

            // Doygunluk
            let sat_menu = CreatePopupMenu();
            let cur_sat = self.current_sat();
            for (i, &val) in SAT_PRESETS.iter().enumerate() {
                let fl = MF_STRING | if cur_sat == val { MF_CHECKED } else { 0 };
                let lbl = to_wide(&format!("{}", val));
                AppendMenuW(sat_menu, fl, IDM_PRESET_BASE + i, lbl.as_ptr());
            }
            let sat_lbl = to_wide(&format!("Doygunluk ({})", cur_sat));
            AppendMenuW(menu, MF_POPUP, sat_menu as usize, sat_lbl.as_ptr());

            // Çözünürlük
            let res_menu = CreatePopupMenu();
            let cur_m = self.modes.current;
            let can_custom = self.engine.supports_amd_custom_res(self.selected_display);
            for (i, &(w, h, custom)) in QUICK_RES.iter().enumerate() {
                let is_cur = cur_m.map(|m| m.width == w && m.height == h).unwrap_or(false);
                let exists = self.modes.has_resolution(w, h);
                if !exists && !(custom && can_custom) {
                    continue;
                }
                let fl = MF_STRING | if is_cur { MF_CHECKED } else { 0 };
                let tag = if !exists { " (Özel)" } else { "" };
                let lbl = to_wide(&format!("{} × {}{}", w, h, tag));
                AppendMenuW(res_menu, fl, IDM_RES_BASE + i, lbl.as_ptr());
            }
            let res_lbl = to_wide("Çözünürlük");
            AppendMenuW(menu, MF_POPUP, res_menu as usize, res_lbl.as_ptr());

            // Stretched toggle
            let is_stretched = self.current_display().map(|d| d.stretched).unwrap_or(false);
            let str_lbl = to_wide("Tam Panel (4:3 Stretched)");
            AppendMenuW(
                menu,
                MF_STRING | if is_stretched { MF_CHECKED } else { 0 },
                IDM_STRETCHED,
                str_lbl.as_ptr(),
            );

            // Universal DWM color toggle
            let uni_lbl = to_wide("Evrensel Renk Motoru (DWM)");
            AppendMenuW(
                menu,
                MF_STRING | if self.config.force_universal_color { MF_CHECKED } else { 0 },
                IDM_UNIVERSAL,
                uni_lbl.as_ptr(),
            );

            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            let ref_txt = to_wide("Ekranları Yenile");
            AppendMenuW(menu, MF_STRING, IDM_REFRESH, ref_txt.as_ptr());
            let exit_txt = to_wide("Çıkış");
            AppendMenuW(menu, MF_STRING, IDM_EXIT, exit_txt.as_ptr());

            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                ptr::null(),
            );
            PostMessageW(self.hwnd, 0, 0, 0);
            DestroyMenu(menu);
        }
    }

    fn show_display_menu(&self) {
        if self.engine.displays.len() <= 1 {
            return;
        }
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            for (i, d) in self.engine.displays.iter().enumerate() {
                let txt = to_wide(&format!("{}  ({})", d.name, d.backend.short_label()));
                let f = MF_STRING | if self.selected_display == i { MF_CHECKED } else { 0 };
                AppendMenuW(menu, f, IDM_DISPLAY_BASE + i, txt.as_ptr());
            }
            let mut pt = POINT {
                x: self.layout.display_rect.left,
                y: self.layout.display_rect.bottom + 2,
            };
            ClientToScreen(self.hwnd, &mut pt);
            SetForegroundWindow(self.hwnd);
            TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, self.hwnd, ptr::null());
            DestroyMenu(menu);
        }
    }

    fn show_custom_res_menu(&self) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            if self.custom_res_list.is_empty() {
                let empty = to_wide("Henüz kayıtlı özel çözünürlük yok");
                AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, empty.as_ptr());
            } else {
                for (i, c) in self.custom_res_list.iter().enumerate().take(40) {
                    let sub = CreatePopupMenu();
                    let apply = to_wide("Uygula");
                    let del = to_wide("Sürücüden Sil");
                    AppendMenuW(sub, MF_STRING, IDM_CUSTOM_APPLY_BASE + i, apply.as_ptr());
                    AppendMenuW(sub, MF_STRING, IDM_CUSTOM_DEL_BASE + i, del.as_ptr());
                    let lbl = to_wide(&format!("{} × {} @ {} Hz", c.width, c.height, c.refresh));
                    AppendMenuW(menu, MF_POPUP, sub as usize, lbl.as_ptr());
                }
            }
            let mut pt = POINT {
                x: self.layout.custom_list_rect.left,
                y: self.layout.custom_list_rect.bottom + 2,
            };
            ClientToScreen(self.hwnd, &mut pt);
            SetForegroundWindow(self.hwnd);
            TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, self.hwnd, ptr::null());
            DestroyMenu(menu);
        }
    }

    fn show_all_modes_menu(&mut self) {
        self.all_modes_cache.clear();
        let mut entries: Vec<(u32, u32, u32)> = self
            .modes
            .by_res
            .iter()
            .map(|(&(w, h), rates)| (w, h, *rates.last().unwrap_or(&60)))
            .collect();
        entries.sort_by(|a, b| (b.0 * b.1).cmp(&(a.0 * a.1)));
        self.all_modes_cache = entries;

        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let cur = self.modes.current;
            for (i, &(w, h, hz)) in self.all_modes_cache.iter().enumerate().take(120) {
                let is_cur = cur.map(|m| m.width == w && m.height == h).unwrap_or(false);
                let fl = MF_STRING | if is_cur { MF_CHECKED } else { 0 };
                let lbl = to_wide(&format!("{} × {}  ({} Hz)", w, h, hz));
                AppendMenuW(menu, fl, IDM_ALLMODES_BASE + i, lbl.as_ptr());
            }
            let mut pt = POINT {
                x: self.layout.all_modes_rect.left,
                y: self.layout.all_modes_rect.bottom + 2,
            };
            ClientToScreen(self.hwnd, &mut pt);
            SetForegroundWindow(self.hwnd);
            TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, self.hwnd, ptr::null());
            DestroyMenu(menu);
        }
    }

    unsafe fn paint(&self, hdc: HDC) {
        let mut rc = RECT::default();
        GetClientRect(self.hwnd, &mut rc);
        let w = rc.width().max(1);
        let h = rc.height().max(1);

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem_dc, mem_bmp as HGDIOBJ);

        let bg_brush = CreateSolidBrush(COL_BG);
        FillRect(mem_dc, &rc, bg_brush);
        DeleteObject(bg_brush as HGDIOBJ);
        SetBkMode(mem_dc, TRANSPARENT);

        // Header: monitor name
        let disp_text = if let Some(d) = self.current_display() {
            if self.engine.displays.len() > 1 {
                format!("●  {} ▾", d.name)
            } else {
                format!("●  {}", d.name)
            }
        } else {
            "●  Ana Ekran".into()
        };

        if self.engine.displays.len() > 1 {
            self.draw_pill(
                mem_dc,
                self.layout.display_rect,
                &disp_text,
                self.fonts.header,
                false,
                self.hover == HitTarget::DisplaySelect,
                true,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        } else {
            let of = SelectObject(mem_dc, self.fonts.header as HGDIOBJ);
            SetTextColor(mem_dc, COL_TEXT_SUB);
            let mut r = self.layout.display_rect;
            let wt = to_wide(&disp_text);
            DrawTextW(mem_dc, wt.as_ptr(), -1, &mut r, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            SelectObject(mem_dc, of);
        }

        // Engine badge pill (click to toggle Auto Hardware vs Universal DWM)
        let eng_lbl = self
            .current_display()
            .map(|d| d.backend.short_label())
            .unwrap_or("Evrensel DWM");
        self.draw_pill(
            mem_dc,
            self.layout.engine_rect,
            eng_lbl,
            self.fonts.tiny,
            self.config.force_universal_color,
            self.hover == HitTarget::EngineToggle,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        self.draw_pill(
            mem_dc,
            self.layout.pin_rect,
            "Üstte",
            self.fonts.small,
            self.top_most,
            self.hover == HitTarget::Pin,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        self.draw_pill(
            mem_dc,
            self.layout.refresh_rect,
            "↻",
            self.fonts.icon_btn,
            false,
            self.hover == HitTarget::Refresh,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // Tab bar
        self.draw_box(mem_dc, self.layout.tab_bar, COL_CARD, COL_BORDER, self.s(12));
        let tabs = [(Tab::Color, "Renk"), (Tab::Display, "Ekran"), (Tab::Profiles, "Profiller")];
        for (i, (t, lbl)) in tabs.iter().enumerate() {
            let active = self.tab == *t;
            let hovered = self.hover == HitTarget::Tab(*t);
            let fill = if active {
                COL_ACCENT
            } else if hovered {
                COL_SURFACE_HOVER
            } else {
                COL_CARD
            };
            let border = if active { COL_ACCENT_LIGHT } else { fill };
            self.draw_box(mem_dc, self.layout.tab_rects[i], fill, border, self.s(9));
            let of = SelectObject(mem_dc, self.fonts.button as HGDIOBJ);
            SetTextColor(mem_dc, if active { rgb(255, 255, 255) } else { COL_TEXT_SUB });
            let mut tr = self.layout.tab_rects[i];
            let wt = to_wide(lbl);
            DrawTextW(mem_dc, wt.as_ptr(), -1, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(mem_dc, of);
        }

        match self.tab {
            Tab::Color => self.paint_color_tab(mem_dc),
            Tab::Display => self.paint_display_tab(mem_dc),
            Tab::Profiles => self.paint_profiles_tab(mem_dc),
        }

        let of = SelectObject(mem_dc, self.fonts.status as HGDIOBJ);
        SetTextColor(mem_dc, if self.status_is_error { COL_ERR } else { COL_TEXT_DIM });
        let mut sr = self.layout.status_rect;
        let ws = to_wide(&self.status_text);
        DrawTextW(mem_dc, ws.as_ptr(), -1, &mut sr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        SelectObject(mem_dc, of);

        BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp as HGDIOBJ);
        DeleteDC(mem_dc);
    }

    unsafe fn paint_color_tab(&self, dc: HDC) {
        for (i, &sid) in SliderId::ALL.iter().enumerate() {
            let (hdr_rect, trk_rect) = self.layout.slider_rows[i];
            let (enabled, cur, def, min, max, _step) = self.slider_info(sid);

            let of = SelectObject(dc, self.fonts.small as HGDIOBJ);
            SetTextColor(dc, if enabled { COL_TEXT_SUB } else { COL_DISABLED_FG });
            let mut lr = hdr_rect;
            let wl = to_wide(sid.label());
            DrawTextW(dc, wl.as_ptr(), -1, &mut lr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

            let val_s = if enabled { self.format_slider_val(sid, cur) } else { "Destek yok".into() };
            let val_col = if !enabled {
                COL_DISABLED_FG
            } else if cur == def && sid != SliderId::DdcBacklight {
                COL_TEXT_DIM
            } else {
                COL_TEXT
            };
            SetTextColor(dc, val_col);
            let mut vr = hdr_rect;
            let wv = to_wide(&val_s);
            DrawTextW(dc, wv.as_ptr(), -1, &mut vr, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, of);

            let accent = match sid {
                SliderId::Saturation => COL_ACCENT,
                SliderId::Temperature => if cur < 6500 { rgb(245, 162, 68) } else { rgb(96, 174, 255) },
                SliderId::DdcBacklight => rgb(240, 198, 72),
                _ => rgb(224, 92, 74),
            };
            let active_drag = self.dragging_slider == Some(sid);
            let hovered = self.hover == HitTarget::Slider(sid);
            self.draw_slider_bar(dc, trk_rect, enabled, cur, def, min, max, accent, hovered, active_drag);
        }

        let cur_sat = self.current_sat();
        for (i, &val) in SAT_PRESETS.iter().enumerate() {
            self.draw_pill(
                dc,
                self.layout.sat_presets[i],
                &val.to_string(),
                self.fonts.small,
                cur_sat == val,
                self.hover == HitTarget::SatPreset(i),
                true,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }

        let is_warm = self.current_display().map(|d| d.color.temperature <= 5200).unwrap_or(false);
        self.draw_pill(
            dc,
            self.layout.reset_colors_rect,
            "Tüm Renkleri Sıfırla",
            self.fonts.small,
            false,
            self.hover == HitTarget::ResetColors,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        self.draw_pill(
            dc,
            self.layout.night_toggle_rect,
            if is_warm { "Gece Işığı: Açık (4800K)" } else { "Gece Işığı (4800K)" },
            self.fonts.small,
            is_warm,
            self.hover == HitTarget::NightToggle,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    unsafe fn paint_display_tab(&self, dc: HDC) {
        if let Some(ref pr) = self.pending_revert {
            self.draw_box(dc, self.layout.mode_card, COL_AMBER_BG, COL_AMBER, self.s(12));
            let of = SelectObject(dc, self.fonts.header as HGDIOBJ);
            SetTextColor(dc, rgb(255, 224, 150));
            let mut tr = RECT::new(
                self.layout.mode_card.left + self.s(12),
                self.layout.mode_card.top + self.s(6),
                self.layout.revert_keep_rect.left - self.s(8),
                self.layout.mode_card.top + self.s(26),
            );
            let t1 = to_wide(&format!("{}×{} @ {}Hz", pr.new_mode.width, pr.new_mode.height, pr.new_mode.hz));
            DrawTextW(dc, t1.as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

            SelectObject(dc, self.fonts.tiny as HGDIOBJ);
            SetTextColor(dc, rgb(245, 194, 110));
            let mut sr = RECT::new(
                self.layout.mode_card.left + self.s(12),
                self.layout.mode_card.top + self.s(26),
                self.layout.revert_keep_rect.left - self.s(8),
                self.layout.mode_card.bottom - self.s(6),
            );
            let t2 = to_wide(&format!("{} sn içinde otomatik geri alınacak", pr.seconds_left));
            DrawTextW(dc, t2.as_ptr(), -1, &mut sr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, of);

            self.draw_pill(
                dc,
                self.layout.revert_keep_rect,
                "Koru",
                self.fonts.small,
                true,
                self.hover == HitTarget::RevertKeep,
                true,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            self.draw_pill(
                dc,
                self.layout.revert_undo_rect,
                "Geri Al",
                self.fonts.small,
                false,
                self.hover == HitTarget::RevertUndo,
                true,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        } else {
            self.draw_box(dc, self.layout.mode_card, COL_CARD, COL_BORDER, self.s(12));
            let mode_s = self
                .modes
                .current
                .map(|m| format!("{} × {}   ·   {} Hz", m.width, m.height, m.hz))
                .unwrap_or_else(|| "Bilinmiyor".into());
            let of = SelectObject(dc, self.fonts.big as HGDIOBJ);
            SetTextColor(dc, COL_TEXT);
            let mut mr = RECT::new(
                self.layout.mode_card.left + self.s(14),
                self.layout.mode_card.top,
                self.layout.mode_card.right - self.s(108),
                self.layout.mode_card.bottom,
            );
            let wm = to_wide(&mode_s);
            DrawTextW(dc, wm.as_ptr(), -1, &mut mr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

            let stretched = self.current_display().map(|d| d.stretched).unwrap_or(false);
            let badge = if stretched {
                ("Tam Panel", COL_ACCENT_LIGHT)
            } else {
                ("En-Boy Koru", COL_TEXT_SUB)
            };
            SelectObject(dc, self.fonts.small as HGDIOBJ);
            SetTextColor(dc, badge.1);
            let mut br = RECT::new(
                self.layout.mode_card.right - self.s(110),
                self.layout.mode_card.top,
                self.layout.mode_card.right - self.s(14),
                self.layout.mode_card.bottom,
            );
            let wb = to_wide(badge.0);
            DrawTextW(dc, wb.as_ptr(), -1, &mut br, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, of);
        }

        let can_custom = self.engine.supports_amd_custom_res(self.selected_display);
        let res_hdr = if can_custom {
            "ÇÖZÜNÜRLÜK  (★ özel çözünürlük otomatik eklenir)"
        } else {
            "ÇÖZÜNÜRLÜK"
        };
        self.draw_section_label(dc, self.s(146), res_hdr);

        let cur_m = self.modes.current;
        for (i, &(w, h, is_custom)) in QUICK_RES.iter().enumerate() {
            let active = cur_m.map(|m| m.width == w && m.height == h).unwrap_or(false);
            let exists = self.modes.has_resolution(w, h);
            let enabled = exists || (is_custom && can_custom);
            let star = if !exists && is_custom && can_custom { " ★" } else { "" };
            let lbl = format!("{}×{}{}", w, h, star);
            self.draw_pill(
                dc,
                self.layout.quick_res_rects[i],
                &lbl,
                self.fonts.small,
                active,
                self.hover == HitTarget::QuickRes(i),
                enabled,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }

        self.draw_section_label(dc, self.s(248), "YENİLEME HIZI (Hz)");
        let cur_hz = cur_m.map(|m| m.hz).unwrap_or(0);
        for i in 0..6 {
            if let Some(&hz) = self.shown_hz.get(i) {
                self.draw_pill(
                    dc,
                    self.layout.hz_rects[i],
                    &format!("{} Hz", hz),
                    self.fonts.small,
                    cur_hz == hz,
                    self.hover == HitTarget::HzBtn(i),
                    true,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }
        }

        self.draw_section_label(dc, self.s(308), "EKRAN ÖLÇEKLEME");
        let (gpu_sup, gpu_en, stretched) = match self.current_display() {
            Some(d) => (d.gpu_scaling_supported, d.gpu_scaling_enabled, d.stretched),
            None => (false, false, false),
        };
        self.draw_pill(
            dc,
            self.layout.gpu_scale_rect,
            if !gpu_sup {
                "GPU Ölçek: Oto"
            } else if gpu_en {
                "GPU Ölçek: Açık"
            } else {
                "GPU Ölçek: Kapalı"
            },
            self.fonts.small,
            gpu_sup && gpu_en,
            self.hover == HitTarget::GpuScaleToggle,
            gpu_sup,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        self.draw_pill(
            dc,
            self.layout.stretched_rect,
            "Tam Panel (4:3 Stretched)",
            self.fonts.small,
            stretched,
            self.hover == HitTarget::ModeStretched,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        self.draw_pill(
            dc,
            self.layout.aspect_rect,
            "En-Boy Koru",
            self.fonts.small,
            !stretched,
            self.hover == HitTarget::ModeAspect,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        self.draw_section_label(dc, self.s(370), "ÖZEL ÇÖZÜNÜRLÜK & TÜM MODLAR");
        self.draw_pill(
            dc,
            self.layout.add_custom_rect,
            "+ Özel Ekle (G×Y@Hz)",
            self.fonts.small,
            false,
            self.hover == HitTarget::AddCustomRes,
            can_custom,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        self.draw_pill(
            dc,
            self.layout.custom_list_rect,
            &format!("Özel Liste ({}) ▾", self.custom_res_list.len()),
            self.fonts.small,
            false,
            self.hover == HitTarget::CustomResList,
            can_custom,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        self.draw_pill(
            dc,
            self.layout.all_modes_rect,
            "Tüm Modlar ▾",
            self.fonts.small,
            false,
            self.hover == HitTarget::AllModesMenu,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    unsafe fn paint_profiles_tab(&self, dc: HDC) {
        for (i, p) in self.config.profiles.iter().enumerate() {
            let card = self.layout.profile_cards[i];
            self.draw_box(dc, card, COL_CARD, COL_BORDER, self.s(12));

            let left_x = card.left + self.s(12);
            let max_r = self.layout.profile_apply_rects[i].left - self.s(8);

            let of = SelectObject(dc, self.fonts.header as HGDIOBJ);
            SetTextColor(dc, COL_TEXT);
            let mut tr = RECT::new(left_x, card.top + self.s(9), max_r, card.top + self.s(31));
            let title = to_wide(&format!("{}   [Ctrl+Alt+{}]", p.name, i + 1));
            DrawTextW(dc, title.as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

            SelectObject(dc, self.fonts.tiny as HGDIOBJ);
            SetTextColor(dc, COL_TEXT_DIM);
            let res_part = if p.apply_res {
                format!(
                    "{}×{}@{}Hz{} · ",
                    p.width,
                    p.height,
                    p.hz,
                    if p.stretched { " Stretched" } else { "" }
                )
            } else {
                String::new()
            };
            let sub = format!("{}Doyg {} · Kont {} · {}K", res_part, p.saturation, p.contrast, p.temperature);
            let mut sr = RECT::new(left_x, card.top + self.s(34), max_r, card.bottom - self.s(9));
            let wsub = to_wide(&sub);
            DrawTextW(dc, wsub.as_ptr(), -1, &mut sr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            SelectObject(dc, of);

            self.draw_pill(
                dc,
                self.layout.profile_apply_rects[i],
                "Uygula",
                self.fonts.small,
                true,
                self.hover == HitTarget::ProfileApply(i),
                true,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            self.draw_pill(
                dc,
                self.layout.profile_save_rects[i],
                "Kaydet",
                self.fonts.small,
                false,
                self.hover == HitTarget::ProfileSave(i),
                true,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }

        self.draw_pill(
            dc,
            self.layout.hotkeys_rect,
            if self.config.hotkeys_enabled {
                "Kısayollar (Ctrl+Alt+1..4): Açık"
            } else {
                "Kısayollar (Ctrl+Alt+1..4): Kapalı"
            },
            self.fonts.small,
            self.config.hotkeys_enabled,
            self.hover == HitTarget::HotkeysToggle,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        self.draw_pill(
            dc,
            self.layout.autostart_rect,
            if self.autostart {
                "Başlangıçta Tepside: Açık"
            } else {
                "Başlangıçta Tepside: Kapalı"
            },
            self.fonts.small,
            self.autostart,
            self.hover == HitTarget::AutostartToggle,
            true,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    unsafe fn draw_section_label(&self, dc: HDC, y: i32, text: &str) {
        let of = SelectObject(dc, self.fonts.section as HGDIOBJ);
        SetTextColor(dc, COL_TEXT_DIM);
        let mut r = RECT::new(self.s(16), y, self.layout.client_w - self.s(16), y + self.s(16));
        let wt = to_wide(text);
        DrawTextW(dc, wt.as_ptr(), -1, &mut r, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, of);
    }

    unsafe fn draw_box(&self, dc: HDC, rect: RECT, fill: COLORREF, border: COLORREF, rad: i32) {
        let b = CreateSolidBrush(fill);
        let p = CreatePen(PS_SOLID, 1, border);
        let ob = SelectObject(dc, b as HGDIOBJ);
        let op = SelectObject(dc, p as HGDIOBJ);
        RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, rad, rad);
        SelectObject(dc, ob);
        SelectObject(dc, op);
        DeleteObject(b as HGDIOBJ);
        DeleteObject(p as HGDIOBJ);
    }

    unsafe fn draw_pill(
        &self,
        dc: HDC,
        rect: RECT,
        text: &str,
        font: HFONT,
        active: bool,
        hovered: bool,
        enabled: bool,
        align: u32,
    ) {
        let fill = if !enabled {
            COL_DISABLED_BG
        } else if active {
            COL_ACCENT
        } else if hovered {
            COL_SURFACE_HOVER
        } else {
            COL_SURFACE
        };
        let border = if !enabled {
            COL_SURFACE
        } else if active {
            COL_ACCENT_LIGHT
        } else if hovered {
            COL_BORDER_HOVER
        } else {
            COL_BORDER
        };
        let fg = if !enabled {
            COL_DISABLED_FG
        } else if active {
            rgb(255, 255, 255)
        } else {
            COL_TEXT
        };

        self.draw_box(dc, rect, fill, border, self.s(10));
        let of = SelectObject(dc, font as HGDIOBJ);
        SetTextColor(dc, fg);
        let mut tr = rect;
        if (align & DT_CENTER) == 0 {
            tr.left += self.s(8);
            tr.right -= self.s(6);
        }
        let wt = to_wide(text);
        DrawTextW(dc, wt.as_ptr(), -1, &mut tr, align);
        SelectObject(dc, of);
    }

    unsafe fn draw_slider_bar(
        &self,
        dc: HDC,
        rect: RECT,
        enabled: bool,
        cur: i32,
        def: i32,
        min: i32,
        max: i32,
        accent: COLORREF,
        hovered: bool,
        dragging: bool,
    ) {
        let pad = self.s(8);
        let left = rect.left + pad;
        let right = (rect.right - pad).max(left + 10);
        let cy = (rect.top + rect.bottom) / 2;
        let track_h = self.s(6).max(4);
        let top = cy - track_h / 2;
        let bottom = top + track_h;
        let max_safe = max.max(min + 1);
        let clamped = cur.clamp(min, max_safe);

        let null_pen = GetStockObject(NULL_PEN);
        let old_p = SelectObject(dc, null_pen);

        let bg_b = CreateSolidBrush(COL_TRACK_BG);
        let ob = SelectObject(dc, bg_b as HGDIOBJ);
        RoundRect(dc, left, top, right, bottom, track_h, track_h);
        SelectObject(dc, ob);
        DeleteObject(bg_b as HGDIOBJ);

        if def > min && def < max_safe {
            let dt = (def - min) as f32 / (max_safe - min) as f32;
            let dx = left + (dt * (right - left) as f32).round() as i32;
            let tp = CreatePen(PS_SOLID, 1, COL_TICK);
            SelectObject(dc, tp as HGDIOBJ);
            MoveToEx(dc, dx, top - self.s(3), ptr::null_mut());
            LineTo(dc, dx, bottom + self.s(3));
            SelectObject(dc, null_pen);
            DeleteObject(tp as HGDIOBJ);
        }

        let t = (clamped - min) as f32 / (max_safe - min) as f32;
        let thumb_x = left + (t * (right - left) as f32).round() as i32;

        if enabled && thumb_x > left + 1 {
            let fb = CreateSolidBrush(accent);
            let ob2 = SelectObject(dc, fb as HGDIOBJ);
            RoundRect(dc, left, top, thumb_x.max(left + track_h), bottom, track_h, track_h);
            SelectObject(dc, ob2);
            DeleteObject(fb as HGDIOBJ);
        }

        let r = if dragging {
            self.s(8)
        } else if hovered {
            self.s(7)
        } else {
            self.s(6)
        };

        if enabled && (dragging || hovered) {
            let gr = r + self.s(3);
            let gb = CreateSolidBrush(rgb(76, 36, 40));
            let og = SelectObject(dc, gb as HGDIOBJ);
            Ellipse(dc, thumb_x - gr, cy - gr, thumb_x + gr + 1, cy + gr + 1);
            SelectObject(dc, og);
            DeleteObject(gb as HGDIOBJ);
        }

        let tb = CreateSolidBrush(if enabled { rgb(246, 246, 250) } else { rgb(106, 108, 118) });
        let ot = SelectObject(dc, tb as HGDIOBJ);
        Ellipse(dc, thumb_x - r, cy - r, thumb_x + r + 1, cy + r + 1);
        SelectObject(dc, ot);
        DeleteObject(tb as HGDIOBJ);

        let ir = (r * 42 / 100).max(2);
        let db = CreateSolidBrush(if enabled { accent } else { COL_SURFACE });
        let od = SelectObject(dc, db as HGDIOBJ);
        Ellipse(dc, thumb_x - ir, cy - ir, thumb_x + ir + 1, cy + ir + 1);
        SelectObject(dc, od);
        DeleteObject(db as HGDIOBJ);

        SelectObject(dc, old_p);
    }
}

fn loword(v: isize) -> i32 {
    (v as i16) as i32
}

fn hiword(v: isize) -> i32 {
    ((v >> 16) as i16) as i32
}

unsafe fn get_state(hwnd: HWND) -> Option<&'static mut AppState> {
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if p.is_null() { None } else { Some(&mut *p) }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(state) = get_state(hwnd) {
        if msg == state.taskbar_created_msg && state.taskbar_created_msg != 0 {
            state.tray_added = false;
            state.add_tray_icon();
            return 0;
        }

        match msg {
            WM_ERASEBKGND => return 1,

            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                state.paint(hdc);
                EndPaint(hwnd, &ps);
                return 0;
            }

            WM_SYSCOMMAND => {
                if (wparam & 0xFFF0) == SC_MINIMIZE {
                    state.hide_to_tray();
                    return 0;
                }
            }

            WM_SIZE => {
                if wparam == SIZE_MINIMIZED {
                    state.hide_to_tray();
                    return 0;
                }
            }

            WM_SHOW_EXISTING => {
                state.show_from_tray();
                return 0;
            }

            WM_TIMER => {
                if wparam == TIMER_REVERT {
                    let expired = if let Some(ref mut pr) = state.pending_revert {
                        if pr.seconds_left <= 1 {
                            true
                        } else {
                            pr.seconds_left -= 1;
                            false
                        }
                    } else {
                        false
                    };
                    if expired {
                        state.undo_resolution();
                    } else {
                        state.redraw();
                    }
                    return 0;
                }
            }

            WM_HOTKEY => {
                let id = wparam as i32;
                if (HOTKEY_BASE..HOTKEY_BASE + 4).contains(&id) {
                    state.apply_profile((id - HOTKEY_BASE) as usize);
                }
                return 0;
            }

            WM_TRAY => {
                let ev = (lparam & 0xFFFF) as u32;
                if ev == WM_LBUTTONUP {
                    state.toggle_visibility();
                } else if ev == WM_RBUTTONUP {
                    state.show_tray_menu();
                }
                return 0;
            }

            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                if id == IDM_TOGGLE {
                    state.toggle_visibility();
                } else if id == IDM_REFRESH {
                    state.load_all(IsWindowVisible(hwnd) != 0);
                } else if id == IDM_STRETCHED {
                    let cur = state.current_display().map(|d| d.stretched).unwrap_or(false);
                    state.set_stretched_mode(!cur);
                } else if id == IDM_UNIVERSAL {
                    state.toggle_engine_mode();
                } else if id == IDM_EXIT {
                    DestroyWindow(hwnd);
                } else if (IDM_PRESET_BASE..IDM_PRESET_BASE + SAT_PRESETS.len()).contains(&id) {
                    state.apply_color_kind(ColorKind::Saturation, SAT_PRESETS[id - IDM_PRESET_BASE]);
                } else if (IDM_PROFILE_BASE..IDM_PROFILE_BASE + 4).contains(&id) {
                    state.apply_profile(id - IDM_PROFILE_BASE);
                } else if (IDM_RES_BASE..IDM_RES_BASE + QUICK_RES.len()).contains(&id) {
                    let (w, h, custom) = QUICK_RES[id - IDM_RES_BASE];
                    state.switch_resolution(w, h, None, custom, true);
                } else if id >= IDM_DISPLAY_BASE && id < IDM_DISPLAY_BASE + state.engine.displays.len() {
                    state.selected_display = id - IDM_DISPLAY_BASE;
                    state.refresh_modes_and_custom();
                    let dev = state.active_device_name();
                    state.ddc.open_for_device(&dev);
                    state.ddc_preview = state.ddc.current;
                    state.update_tray_tooltip();
                    state.redraw();
                } else if id >= IDM_ALLMODES_BASE && id < IDM_ALLMODES_BASE + state.all_modes_cache.len() {
                    let (w, h, hz) = state.all_modes_cache[id - IDM_ALLMODES_BASE];
                    state.switch_resolution(w, h, Some(hz), false, true);
                } else if id >= IDM_CUSTOM_APPLY_BASE && id < IDM_CUSTOM_APPLY_BASE + state.custom_res_list.len() {
                    let c = state.custom_res_list[id - IDM_CUSTOM_APPLY_BASE].clone();
                    state.switch_resolution(c.width as u32, c.height as u32, Some(c.refresh as u32), true, true);
                } else if id >= IDM_CUSTOM_DEL_BASE && id < IDM_CUSTOM_DEL_BASE + state.custom_res_list.len() {
                    let c = state.custom_res_list[id - IDM_CUSTOM_DEL_BASE].clone();
                    match state.engine.delete_custom_res(state.selected_display, &c) {
                        Ok(()) => {
                            state.refresh_modes_and_custom();
                            state.set_status(format!("{}×{}@{}Hz silindi.", c.width, c.height, c.refresh), false);
                        }
                        Err(e) => state.set_status(e, true),
                    }
                    state.redraw();
                }
                return 0;
            }

            WM_MOUSEMOVE => {
                let x = loword(lparam);
                let y = hiword(lparam);
                if !state.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    state.tracking_mouse = true;
                }
                if let Some(sid) = state.dragging_slider {
                    state.update_slider_from_x(sid, x, false);
                } else {
                    let hit = state.hit_test(x, y);
                    if hit != state.hover {
                        state.hover = hit;
                        state.redraw();
                    }
                }
                return 0;
            }

            WM_MOUSELEAVE => {
                state.tracking_mouse = false;
                if state.hover != HitTarget::None {
                    state.hover = HitTarget::None;
                    state.redraw();
                }
                return 0;
            }

            WM_SETCURSOR => {
                if loword(lparam) as isize == HTCLIENT {
                    let cursor = if state.dragging_slider.is_some() || state.hover != HitTarget::None {
                        LoadCursorW(ptr::null_mut(), IDC_HAND)
                    } else {
                        LoadCursorW(ptr::null_mut(), IDC_ARROW)
                    };
                    SetCursor(cursor);
                    return 1;
                }
            }

            WM_LBUTTONDBLCLK => {
                let x = loword(lparam);
                let y = hiword(lparam);
                if let HitTarget::Slider(sid) = state.hit_test(x, y) {
                    let (enabled, _cur, def, ..) = state.slider_info(sid);
                    if enabled {
                        state.apply_slider(sid, def, true);
                    }
                    return 0;
                }
            }

            WM_LBUTTONDOWN => {
                let x = loword(lparam);
                let y = hiword(lparam);
                match state.hit_test(x, y) {
                    HitTarget::Tab(t) => {
                        state.tab = t;
                        state.hover = state.hit_test(x, y);
                        state.redraw();
                    }
                    HitTarget::EngineToggle => state.toggle_engine_mode(),
                    HitTarget::Pin => state.toggle_topmost(),
                    HitTarget::Refresh => state.load_all(true),
                    HitTarget::DisplaySelect => state.show_display_menu(),
                    HitTarget::Slider(sid) => {
                        state.dragging_slider = Some(sid);
                        SetCapture(hwnd);
                        state.update_slider_from_x(sid, x, false);
                        state.redraw();
                    }
                    HitTarget::SatPreset(i) => {
                        state.apply_color_kind(ColorKind::Saturation, SAT_PRESETS[i]);
                    }
                    HitTarget::ResetColors => state.reset_all_colors(),
                    HitTarget::NightToggle => state.toggle_night_mode(),
                    HitTarget::RevertKeep => state.keep_resolution(),
                    HitTarget::RevertUndo => state.undo_resolution(),
                    HitTarget::QuickRes(i) => {
                        let (w, h, custom) = QUICK_RES[i];
                        state.switch_resolution(w, h, None, custom, true);
                    }
                    HitTarget::HzBtn(i) => {
                        if let (Some(&hz), Some(cur)) = (state.shown_hz.get(i), state.modes.current) {
                            state.switch_resolution(cur.width, cur.height, Some(hz), false, true);
                        }
                    }
                    HitTarget::GpuScaleToggle => state.toggle_gpu_scaling(),
                    HitTarget::ModeStretched => state.set_stretched_mode(true),
                    HitTarget::ModeAspect => state.set_stretched_mode(false),
                    HitTarget::AddCustomRes => {
                        let def_hz = state.modes.current.map(|m| m.hz).unwrap_or(144);
                        if let Some(res) = show_custom_res_dialog(hwnd, state.scale, def_hz, state.fonts.header) {
                            match state.engine.add_custom_res(state.selected_display, res.width, res.height, res.hz) {
                                Ok(()) => {
                                    state.refresh_modes_and_custom();
                                    if res.apply_now {
                                        state.switch_resolution(
                                            res.width as u32,
                                            res.height as u32,
                                            Some(res.hz as u32),
                                            true,
                                            true,
                                        );
                                    } else {
                                        state.set_status(
                                            format!("Özel çözünürlük eklendi: {}×{} @ {}Hz", res.width, res.height, res.hz),
                                            false,
                                        );
                                        state.redraw();
                                    }
                                }
                                Err(e) => {
                                    state.set_status(e, true);
                                    state.redraw();
                                }
                            }
                        }
                    }
                    HitTarget::CustomResList => state.show_custom_res_menu(),
                    HitTarget::AllModesMenu => state.show_all_modes_menu(),
                    HitTarget::ProfileApply(i) => state.apply_profile(i),
                    HitTarget::ProfileSave(i) => state.save_current_to_profile(i),
                    HitTarget::HotkeysToggle => {
                        state.config.hotkeys_enabled = !state.config.hotkeys_enabled;
                        save_config(&state.config);
                        state.register_hotkeys();
                        state.set_status(
                            if state.config.hotkeys_enabled {
                                "Global kısayollar (Ctrl+Alt+1..4) açıldı."
                            } else {
                                "Global kısayollar kapatıldı."
                            },
                            false,
                        );
                        state.redraw();
                    }
                    HitTarget::AutostartToggle => {
                        let next = !state.autostart;
                        if set_autostart(next) {
                            state.autostart = next;
                            state.set_status(
                                if next {
                                    "Windows açılışında tepside başlayacak."
                                } else {
                                    "Otomatik başlatma kapatıldı."
                                },
                                false,
                            );
                        } else {
                            state.set_status("Otomatik başlatma değiştirilemedi.", true);
                        }
                        state.redraw();
                    }
                    HitTarget::None => {}
                }
                return 0;
            }

            WM_LBUTTONUP => {
                if let Some(sid) = state.dragging_slider.take() {
                    ReleaseCapture();
                    let x = loword(lparam);
                    if sid == SliderId::DdcBacklight {
                        state.update_slider_from_x(sid, x, true);
                    }
                    state.redraw();
                }
                return 0;
            }

            WM_MOUSEWHEEL => {
                if state.tab == Tab::Color {
                    let target = match state.hover {
                        HitTarget::Slider(sid) => sid,
                        _ => SliderId::Saturation,
                    };
                    let (enabled, cur, _def, _min, _max, step) = state.slider_info(target);
                    if enabled {
                        let delta = hiword(wparam as isize);
                        let shift = (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
                        let mult = if target == SliderId::Temperature {
                            step
                        } else if shift {
                            step
                        } else {
                            step * 5
                        };
                        let next = cur + if delta > 0 { mult } else { -mult };
                        state.apply_slider(target, next, true);
                    }
                }
                return 0;
            }

            WM_KEYDOWN => {
                let shift = (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
                match wparam {
                    VK_LEFT | VK_DOWN if state.tab == Tab::Color => {
                        let step = if shift { 1 } else { 5 };
                        state.apply_color_kind(ColorKind::Saturation, state.current_sat() - step);
                    }
                    VK_RIGHT | VK_UP if state.tab == Tab::Color => {
                        let step = if shift { 1 } else { 5 };
                        state.apply_color_kind(ColorKind::Saturation, state.current_sat() + step);
                    }
                    VK_R | VK_HOME if state.tab == Tab::Color => {
                        state.reset_all_colors();
                    }
                    VK_ESCAPE => state.hide_to_tray(),
                    _ => {}
                }
                return 0;
            }

            WM_CLOSE => {
                if state.pending_revert.is_some() {
                    state.undo_resolution();
                }
                DestroyWindow(hwnd);
                return 0;
            }

            WM_DESTROY => {
                for i in 0..4 {
                    UnregisterHotKey(hwnd, HOTKEY_BASE + i);
                }
                state.cancel_revert_timer();
                state.remove_tray_icon();
                state.ddc.close();
                state.fonts.destroy();
                PostQuitMessage(0);
                return 0;
            }

            _ => {}
        }
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn main() {
    let start_in_tray = std::env::args().any(|a| a.eq_ignore_ascii_case("--tray"));

    unsafe {
        SetProcessDPIAware();

        let wmutex = to_wide(MUTEX_NAME);
        let mutex = CreateMutexW(ptr::null_mut(), 1, wmutex.as_ptr());
        let wclass = to_wide(CLASS_NAME);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let existing = FindWindowW(wclass.as_ptr(), ptr::null());
            if !existing.is_null() {
                PostMessageW(existing, WM_SHOW_EXISTING, 0, 0);
            }
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
            return;
        }

        let hinst = GetModuleHandleW(ptr::null());
        let icon_big = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, 32, 32, LR_SHARED) as HICON;
        let icon_sm = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, 16, 16, LR_SHARED) as HICON;
        let tray_icon = if !icon_sm.is_null() { icon_sm } else { icon_big };

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon_big,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: wclass.as_ptr(),
            hIconSm: icon_sm,
        };
        RegisterClassExW(&wc);

        let screen_dc = GetDC(ptr::null_mut());
        let dpi = if !screen_dc.is_null() {
            let d = GetDeviceCaps(screen_dc, LOGPIXELSX);
            ReleaseDC(ptr::null_mut(), screen_dc);
            d.max(96)
        } else {
            96
        };
        let scale = dpi as f32 / 96.0;
        let layout = AppState::compute_layout(scale);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let ex_style = WS_EX_APPWINDOW;
        let mut adj = RECT::new(0, 0, layout.client_w, layout.client_h);
        AdjustWindowRectEx(&mut adj, style, 0, ex_style);
        let win_w = adj.width();
        let win_h = adj.height();

        let scr_w = GetSystemMetrics(SM_CXSCREEN);
        let scr_h = GetSystemMetrics(SM_CYSCREEN);
        let x = ((scr_w - win_w) / 2).max(0);
        let y = ((scr_h - win_h) / 2).max(0);

        let wtitle = to_wide("Kroma");
        let hwnd = CreateWindowExW(
            ex_style,
            wclass.as_ptr(),
            wtitle.as_ptr(),
            style,
            x,
            y,
            win_w,
            win_h,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null_mut(),
        );
        if hwnd.is_null() {
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
            return;
        }

        let dark: i32 = 1;
        if DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const c_void, 4) != 0 {
            DwmSetWindowAttribute(hwnd, 19, &dark as *const i32 as *const c_void, 4);
        }

        let tb_msg = RegisterWindowMessageW(to_wide("TaskbarCreated").as_ptr());
        let fonts = Fonts::create(scale);
        let cfg = load_config();
        let autostart = is_autostart_enabled();
        let force_uni = cfg.force_universal_color;

        let mut state = Box::new(AppState {
            hwnd,
            tray_icon,
            taskbar_created_msg: tb_msg,
            scale,
            layout,
            fonts,
            tab: Tab::Color,
            engine: DisplayEngine::new(force_uni),
            selected_display: 0,
            modes: DisplayModesInfo::default(),
            shown_hz: Vec::new(),
            custom_res_list: Vec::new(),
            all_modes_cache: Vec::new(),
            ddc: DdcBacklight::new_closed(),
            ddc_preview: 100,
            last_ddc_send: Instant::now(),
            config: cfg,
            autostart,
            top_most: false,
            hover: HitTarget::None,
            dragging_slider: None,
            tracking_mouse: false,
            pending_revert: None,
            status_text: "Ekran aranıyor...".into(),
            status_is_error: false,
            tray_added: false,
        });

        let state_ptr: *mut AppState = &mut *state;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        state.load_all(!start_in_tray);
        state.add_tray_icon();
        state.register_hotkeys();

        if start_in_tray {
            state.hide_to_tray();
        } else {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(state);
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}
