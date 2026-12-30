use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_OSD_UPDATE: u32 = WM_USER + 201;
const OSD_TIMER_ID: usize = 1;

struct OsdState {
    text: String,
    dot_rgb: u32,    // COLORREF (0x00BBGGRR)
    bg_rgb: u32,     // Dynamic theme background
    border_rgb: u32, // Dynamic theme accent/border
    text_rgb: u32,   // Dynamic theme foreground text
    expires_at: Instant,
    visible: bool,
}

fn rgb_to_colorref(c: (u8, u8, u8)) -> u32 {
    (c.0 as u32) | ((c.1 as u32) << 8) | ((c.2 as u32) << 16)
}

/// Syncs the topmost bottom-right OSD toast colors with the active YumeKey theme!
pub fn set_theme(bg: (u8, u8, u8), border: (u8, u8, u8), text: (u8, u8, u8)) {
    let m = OSD_STATE.get_or_init(|| {
        Mutex::new(OsdState {
            text: String::new(),
            dot_rgb: 0x0098D648,
            bg_rgb: rgb_to_colorref(bg),
            border_rgb: rgb_to_colorref(border),
            text_rgb: rgb_to_colorref(text),
            expires_at: Instant::now(),
            visible: false,
        })
    });
    if let Ok(mut s) = m.lock() {
        s.bg_rgb = rgb_to_colorref(bg);
        s.border_rgb = rgb_to_colorref(border);
        s.text_rgb = rgb_to_colorref(text);
    }
    if let Some(hm) = OSD_HWND.get() {
        if let Ok(hwnd_val) = hm.lock() {
            if *hwnd_val != 0 {
                unsafe {
                    InvalidateRect(*hwnd_val as HWND, std::ptr::null(), 1);
                }
            }
        }
    }
}

static OSD_STATE: OnceLock<Mutex<OsdState>> = OnceLock::new();
static OSD_HWND: OnceLock<Mutex<isize>> = OnceLock::new();

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Starts the dedicated click-through, always-on-top bottom-right OSD toast window (#13)
pub fn start() {
    OSD_STATE.get_or_init(|| {
        Mutex::new(OsdState {
            text: String::new(),
            dot_rgb: 0x0098D648,
            bg_rgb: 0x002B1F24,
            border_rgb: 0x00FC8AB2,
            text_rgb: 0x00FFEEF2,
            expires_at: Instant::now(),
            visible: false,
        })
    });
    OSD_HWND.get_or_init(|| Mutex::new(0));

    thread::Builder::new()
        .name("yumekey-osd".into())
        .spawn(|| unsafe {
            run_osd_loop();
        })
        .ok();
}

/// Shows a small bottom-right topmost click-through notification for 2.5 seconds (#13)
/// `dot_color` is (r, g, b).
pub fn show(text: impl Into<String>, dot_color: (u8, u8, u8)) {
    let text = text.into();
    if text.is_empty() {
        return;
    }
    let rgb = (dot_color.0 as u32) | ((dot_color.1 as u32) << 8) | ((dot_color.2 as u32) << 16);
    if let Some(m) = OSD_STATE.get() {
        if let Ok(mut s) = m.lock() {
            s.text = text;
            s.dot_rgb = rgb;
            s.expires_at = Instant::now() + Duration::from_millis(2500);
            s.visible = true;
        }
    }
    if let Some(hm) = OSD_HWND.get() {
        if let Ok(hwnd_val) = hm.lock() {
            if *hwnd_val != 0 {
                unsafe {
                    PostMessageW(*hwnd_val as HWND, WM_OSD_UPDATE, 0, 0);
                }
            }
        }
    }
}

unsafe fn run_osd_loop() {
    let hmod = GetModuleHandleW(std::ptr::null());
    let class_name = to_wide("YumeKeyOsdToastClass");

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(osd_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hmod,
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    RegisterClassW(&wc);

    // WS_EX_TRANSPARENT = mouse click-through; WS_EX_NOACTIVATE = never steals focus; WS_EX_TOPMOST = always on top
    let ex_style =
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;

    let hwnd = CreateWindowExW(
        ex_style,
        class_name.as_ptr(),
        to_wide("YumeKeyOSD").as_ptr(),
        WS_POPUP,
        0,
        0,
        220,
        36,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        hmod,
        std::ptr::null(),
    );

    if hwnd.is_null() {
        return;
    }

    // Smooth translucent alpha (232/255)
    SetLayeredWindowAttributes(hwnd, 0, 232, LWA_ALPHA);

    if let Some(hm) = OSD_HWND.get() {
        if let Ok(mut g) = hm.lock() {
            *g = hwnd as isize;
        }
    }

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe fn reposition_and_show(hwnd: HWND) {
    let text = OSD_STATE
        .get()
        .and_then(|m| m.lock().ok().map(|s| s.text.clone()))
        .unwrap_or_default();

    // Estimate compact width from text length
    let char_units: usize = text
        .chars()
        .map(|c| if c.is_ascii() { 9 } else { 15 })
        .sum();
    let w = (char_units as i32 + 44).clamp(136, 340);
    let h = 34;

    let mut work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut _, 0);
    let x = work.right - w - 16;
    let y = work.bottom - h - 14;

    // Rounded region for crisp pill look
    let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, 12, 12);
    SetWindowRgn(hwnd, rgn, 1);

    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        x,
        y,
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    InvalidateRect(hwnd, std::ptr::null(), 1);
    SetTimer(hwnd, OSD_TIMER_ID, 200, None);
}

unsafe extern "system" fn osd_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_OSD_UPDATE => {
            reposition_and_show(hwnd);
            return 0;
        }
        WM_TIMER => {
            if wparam == OSD_TIMER_ID {
                let expired = OSD_STATE
                    .get()
                    .and_then(|m| {
                        m.lock().ok().map(|mut s| {
                            if Instant::now() >= s.expires_at {
                                s.visible = false;
                                true
                            } else {
                                false
                            }
                        })
                    })
                    .unwrap_or(true);
                if expired {
                    KillTimer(hwnd, OSD_TIMER_ID);
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
            return 0;
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetClientRect(hwnd, &mut rc);

            let (text, dot_rgb, bg_rgb, border_rgb, text_rgb) = OSD_STATE
                .get()
                .and_then(|m| {
                    m.lock()
                        .ok()
                        .map(|s| (s.text.clone(), s.dot_rgb, s.bg_rgb, s.border_rgb, s.text_rgb))
                })
                .unwrap_or_else(|| (String::new(), 0x0098D648, 0x002B1F24, 0x00FC8AB2, 0x00FFEEF2));

            // Dynamic theme pill background + accent border
            let bg_brush = CreateSolidBrush(bg_rgb);
            let border_pen = CreatePen(PS_SOLID as i32, 1, border_rgb);
            let old_brush = SelectObject(hdc, bg_brush as HGDIOBJ);
            let old_pen = SelectObject(hdc, border_pen as HGDIOBJ);
            RoundRect(hdc, 0, 0, rc.right, rc.bottom, 12, 12);

            // Colored status dot
            let dot_brush = CreateSolidBrush(dot_rgb);
            let dot_pen = CreatePen(PS_NULL as i32, 0, 0);
            SelectObject(hdc, dot_brush as HGDIOBJ);
            SelectObject(hdc, dot_pen as HGDIOBJ);
            let cy = rc.bottom / 2;
            Ellipse(hdc, 13, cy - 4, 21, cy + 4);

            // Text (matches active theme text_main)
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, text_rgb);
            let font_name = to_wide("Microsoft JhengHei UI");
            let font = CreateFontW(
                -14,
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                font_name.as_ptr(),
            );
            let old_font = SelectObject(hdc, font as HGDIOBJ);
            let mut text_rc = RECT {
                left: 28,
                top: 0,
                right: rc.right - 10,
                bottom: rc.bottom,
            };
            let wtext = to_wide(&text);
            DrawTextW(
                hdc,
                wtext.as_ptr(),
                (wtext.len().saturating_sub(1)) as i32,
                &mut text_rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );

            SelectObject(hdc, old_font);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(font as HGDIOBJ);
            DeleteObject(dot_brush as HGDIOBJ);
            DeleteObject(dot_pen as HGDIOBJ);
            DeleteObject(bg_brush as HGDIOBJ);
            DeleteObject(border_pen as HGDIOBJ);
            EndPaint(hwnd, &mut ps);
            return 0;
        }
        WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
