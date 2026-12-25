use crate::win32::*;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr;

const DLG_CLASS: &str = "DoygunlukCustomResDlg";
const ID_EDIT_W: usize = 201;
const ID_EDIT_H: usize = 202;
const ID_EDIT_HZ: usize = 203;
const ID_BTN_APPLY: usize = 204;
const ID_BTN_ADDONLY: usize = 205;
const ID_BTN_CANCEL: usize = 206;

pub struct CustomResResult {
    pub width: i32,
    pub height: i32,
    pub hz: i32,
    pub apply_now: bool,
}

struct DlgState {
    edit_w: HWND,
    edit_h: HWND,
    edit_hz: HWND,
    bg_brush: HBRUSH,
    edit_brush: HBRUSH,
    done: bool,
    result: Option<CustomResResult>,
}

fn read_int(hwnd: HWND) -> Option<i32> {
    let mut buf = [0u16; 32];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 31) };
    if n <= 0 {
        return None;
    }
    from_wide(&buf[..n as usize]).trim().parse::<i32>().ok()
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let st_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DlgState;
    if !st_ptr.is_null() {
        let st = &mut *st_ptr;
        match msg {
            WM_CTLCOLORSTATIC => {
                let hdc = wparam as HDC;
                SetTextColor(hdc, rgb(210, 214, 228));
                SetBkColor(hdc, rgb(22, 23, 29));
                return st.bg_brush as LRESULT;
            }
            WM_CTLCOLOREDIT => {
                let hdc = wparam as HDC;
                SetTextColor(hdc, rgb(245, 246, 250));
                SetBkColor(hdc, rgb(36, 38, 48));
                return st.edit_brush as LRESULT;
            }
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                if id == ID_BTN_APPLY || id == ID_BTN_ADDONLY {
                    if let (Some(w), Some(h), Some(hz)) = (
                        read_int(st.edit_w),
                        read_int(st.edit_h),
                        read_int(st.edit_hz),
                    ) {
                        st.result = Some(CustomResResult {
                            width: w,
                            height: h,
                            hz,
                            apply_now: id == ID_BTN_APPLY,
                        });
                        st.done = true;
                        DestroyWindow(hwnd);
                    }
                    return 0;
                } else if id == ID_BTN_CANCEL {
                    st.done = true;
                    DestroyWindow(hwnd);
                    return 0;
                }
            }
            WM_CLOSE => {
                st.done = true;
                DestroyWindow(hwnd);
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn show_custom_res_dialog(parent: HWND, scale: f32, default_hz: u32, font: HFONT) -> Option<CustomResResult> {
    unsafe {
        let sc = |px: i32| (px as f32 * scale).round() as i32;
        let hinst = GetModuleHandleW(ptr::null());
        let wclass = to_wide(DLG_CLASS);

        let bg_brush = CreateSolidBrush(rgb(22, 23, 29));
        let edit_brush = CreateSolidBrush(rgb(36, 38, 48));

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(dlg_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: ptr::null_mut(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: bg_brush,
            lpszMenuName: ptr::null(),
            lpszClassName: wclass.as_ptr(),
            hIconSm: ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_POPUP;
        let ex_style = WS_EX_DLGMODALFRAME;
        let cw = sc(304);
        let ch = sc(168);
        let mut adj = RECT::new(0, 0, cw, ch);
        AdjustWindowRectEx(&mut adj, style, 0, ex_style);

        let mut pr = RECT::default();
        GetWindowRect(parent, &mut pr);
        let x = pr.left + (pr.width() - adj.width()) / 2;
        let y = pr.top + (pr.height() - adj.height()) / 2;

        let title = to_wide("Özel Çözünürlük Ekle");
        let dlg = CreateWindowExW(
            ex_style,
            wclass.as_ptr(),
            title.as_ptr(),
            style,
            x.max(20),
            y.max(20),
            adj.width(),
            adj.height(),
            parent,
            ptr::null_mut(),
            hinst,
            ptr::null_mut(),
        );
        if dlg.is_null() {
            DeleteObject(bg_brush as HGDIOBJ);
            DeleteObject(edit_brush as HGDIOBJ);
            return None;
        }

        let dark: i32 = 1;
        if DwmSetWindowAttribute(dlg, 20, &dark as *const i32 as *const c_void, 4) != 0 {
            DwmSetWindowAttribute(dlg, 19, &dark as *const i32 as *const c_void, 4);
        }

        let cls_static = to_wide("STATIC");
        let cls_edit = to_wide("EDIT");
        let cls_btn = to_wide("BUTTON");

        let mk_label = |text: &str, lx: i32, ly: i32, lw: i32| {
            let wt = to_wide(text);
            let h = CreateWindowExW(
                0,
                cls_static.as_ptr(),
                wt.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                sc(lx),
                sc(ly),
                sc(lw),
                sc(18),
                dlg,
                ptr::null_mut(),
                hinst,
                ptr::null_mut(),
            );
            SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        };

        let mk_edit = |val: &str, lx: i32, ly: i32, lw: i32, id: usize| -> HWND {
            let wt = to_wide(val);
            let h = CreateWindowExW(
                0,
                cls_edit.as_ptr(),
                wt.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_NUMBER | ES_CENTER | ES_AUTOHSCROLL,
                sc(lx),
                sc(ly),
                sc(lw),
                sc(26),
                dlg,
                id as HMENU,
                hinst,
                ptr::null_mut(),
            );
            SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
            h
        };

        let mk_btn = |text: &str, lx: i32, ly: i32, lw: i32, id: usize, def: bool| {
            let wt = to_wide(text);
            let h = CreateWindowExW(
                0,
                cls_btn.as_ptr(),
                wt.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | if def { BS_DEFPUSHBUTTON } else { BS_PUSHBUTTON },
                sc(lx),
                sc(ly),
                sc(lw),
                sc(30),
                dlg,
                id as HMENU,
                hinst,
                ptr::null_mut(),
            );
            SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        };

        mk_label("Genişlik (px)", 16, 16, 84);
        mk_label("Yükseklik (px)", 110, 16, 86);
        mk_label("Hz", 206, 16, 80);

        let edit_w = mk_edit("1280", 16, 38, 84, ID_EDIT_W);
        let edit_h = mk_edit("960", 110, 38, 84, ID_EDIT_H);
        let edit_hz = mk_edit(&default_hz.to_string(), 206, 38, 82, ID_EDIT_HZ);

        mk_label("Örnek: 1280x960, 1440x1080, 1080x1080", 16, 74, 272);
        mk_label("AMD CVT-RB zamanlama otomatik hesaplanır.", 16, 94, 272);

        mk_btn("Ekle & Uygula", 16, 124, 108, ID_BTN_APPLY, true);
        mk_btn("Sadece Ekle", 130, 124, 86, ID_BTN_ADDONLY, false);
        mk_btn("İptal", 222, 124, 66, ID_BTN_CANCEL, false);

        let mut state = Box::new(DlgState {
            edit_w,
            edit_h,
            edit_hz,
            bg_brush,
            edit_brush,
            done: false,
            result: None,
        });
        let st_ptr: *mut DlgState = &mut *state;
        SetWindowLongPtrW(dlg, GWLP_USERDATA, st_ptr as isize);

        EnableWindow(parent, 0);
        ShowWindow(dlg, SW_SHOW);
        UpdateWindow(dlg);
        SetFocus(edit_w);

        let mut msg: MSG = zeroed();
        while !state.done && GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam == VK_ESCAPE {
                state.done = true;
                DestroyWindow(dlg);
                break;
            }
            if msg.message == WM_KEYDOWN && msg.wParam == VK_RETURN {
                PostMessageW(dlg, WM_COMMAND, ID_BTN_APPLY, 0);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        EnableWindow(parent, 1);
        SetForegroundWindow(parent);

        let res = state.result.take();
        DeleteObject(bg_brush as HGDIOBJ);
        DeleteObject(edit_brush as HGDIOBJ);
        res
    }
}
