use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAYICON: u32 = WM_USER + 101;
const ID_TRAY_SHOW: usize = 1001;
const ID_TRAY_TOGGLE: usize = 1002;
const ID_TRAY_SETTINGS: usize = 1003;
const ID_TRAY_EXIT: usize = 1004;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Show,
    ToggleMaster,
    OpenSettings,
    Exit,
}

static TRAY_QUEUE: OnceLock<Arc<Mutex<Vec<TrayCommand>>>> = OnceLock::new();
static TRAY_HWND: OnceLock<Mutex<isize>> = OnceLock::new();
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static ICON_ON: OnceLock<isize> = OnceLock::new();
static ICON_OFF: OnceLock<isize> = OnceLock::new();
static TRAY_STARTED: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
static MASTER_ON_STATE: AtomicBool = AtomicBool::new(true);

/// (Re-)adds the tray icon; returns false if Explorer isn't ready yet (e.g. right after login).
unsafe fn add_tray_icon(hwnd: HWND) -> bool {
    let on = MASTER_ON_STATE.load(Ordering::SeqCst);
    let icon = if on {
        *ICON_ON.get().unwrap_or(&0) as HICON
    } else {
        *ICON_OFF.get().unwrap_or(&0) as HICON
    };
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAYICON;
    nid.hIcon = icon;
    let wtip = to_wide("YumeKey");
    let len = wtip.len().min(nid.szTip.len());
    nid.szTip[..len].copy_from_slice(&wtip[..len]);
    Shell_NotifyIconW(NIM_ADD, &nid) != 0
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create_hicon_from_png(png_bytes: &[u8]) -> HICON {
    unsafe {
        CreateIconFromResourceEx(
            png_bytes.as_ptr(),
            png_bytes.len() as u32,
            1,
            0x0003_0000,
            32,
            32,
            LR_DEFAULTCOLOR,
        )
    }
}

pub struct TrayController;

impl TrayController {
    pub fn start() {
        TRAY_QUEUE.get_or_init(|| Arc::new(Mutex::new(Vec::new())));
        TRAY_HWND.get_or_init(|| Mutex::new(0));

        if !TRAY_STARTED.swap(true, Ordering::SeqCst) {
            thread::Builder::new()
                .name("yumekey-tray".into())
                .spawn(|| unsafe {
                    run_tray_loop();
                })
                .ok();
        }
    }

    pub fn register_main_hwnd(hwnd: isize) {
        if hwnd != 0 {
            MAIN_HWND.store(hwnd, Ordering::SeqCst);
        }
    }

    pub fn hide_main_window() {
        let hwnd = MAIN_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                ShowWindow(hwnd as HWND, SW_HIDE);
            }
        }
    }

    pub fn restore_main_window() {
        let hwnd = MAIN_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                ShowWindow(hwnd as HWND, SW_SHOW);
                ShowWindow(hwnd as HWND, SW_RESTORE);
                SetForegroundWindow(hwnd as HWND);
            }
        }
    }

    pub fn set_status(master_on: bool) {
        MASTER_ON_STATE.store(master_on, Ordering::SeqCst);
        let hwnd_val = TRAY_HWND
            .get()
            .and_then(|m| m.lock().ok().map(|v| *v))
            .unwrap_or(0);
        if hwnd_val == 0 {
            return;
        }
        unsafe {
            let icon = if master_on {
                *ICON_ON.get().unwrap_or(&0) as HICON
            } else {
                *ICON_OFF.get().unwrap_or(&0) as HICON
            };
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd_val as HWND;
            nid.uID = 1;
            nid.uFlags = NIF_ICON | NIF_TIP;
            nid.hIcon = icon;
            // Hover tooltip shows clean "YumeKey" only (no - ON / - OFF #5)
            let wtip = to_wide("YumeKey");
            let len = wtip.len().min(nid.szTip.len());
            nid.szTip[..len].copy_from_slice(&wtip[..len]);
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn remove_icon() {
        let hwnd_val = TRAY_HWND
            .get()
            .and_then(|m| m.lock().ok().map(|v| *v))
            .unwrap_or(0);
        if hwnd_val == 0 {
            return;
        }
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd_val as HWND;
            nid.uID = 1;
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    pub fn poll_commands() -> Vec<TrayCommand> {
        if let Some(q) = TRAY_QUEUE.get() {
            if let Ok(mut guard) = q.lock() {
                return std::mem::take(&mut *guard);
            }
        }
        Vec::new()
    }
}

fn push_cmd(cmd: TrayCommand) {
    if let Some(q) = TRAY_QUEUE.get() {
        if let Ok(mut guard) = q.lock() {
            guard.push(cmd);
        }
    }
}

unsafe fn run_tray_loop() {
    let hmod = GetModuleHandleW(std::ptr::null());
    let class_name = to_wide("YumeKeyTrayWindowClass");

    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(tray_wnd_proc),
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

    let hwnd = CreateWindowExW(
        0,
        class_name.as_ptr(),
        to_wide("YumeKeyTray").as_ptr(),
        0,
        0,
        0,
        0,
        0,
        HWND_MESSAGE,
        std::ptr::null_mut(),
        hmod,
        std::ptr::null(),
    );

    if hwnd.is_null() {
        return;
    }

    if let Some(m) = TRAY_HWND.get() {
        if let Ok(mut g) = m.lock() {
            *g = hwnd as isize;
        }
    }

    let on_icon = create_hicon_from_png(include_bytes!("../assets/tray_on.png"));
    let off_icon = create_hicon_from_png(include_bytes!("../assets/tray_off.png"));
    let _ = ICON_ON.set(on_icon as isize);
    let _ = ICON_OFF.set(off_icon as isize);

    TASKBAR_CREATED_MSG.store(
        RegisterWindowMessageW(to_wide("TaskbarCreated").as_ptr()),
        Ordering::SeqCst,
    );
    // Right after Windows login Explorer may not be ready: retry up to ~30s.
    for _ in 0..30 {
        if add_tray_icon(hwnd) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tb = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
    if tb != 0 && msg == tb {
        // Explorer (re)started: restore our tray icon.
        add_tray_icon(hwnd);
        return 0;
    }
    if msg == WM_TRAYICON {
        let ev = (lparam as u32) & 0xFFFF;
        if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
            // Directly restore Win32 window so it works even when eframe is hidden! (#6)
            TrayController::restore_main_window();
            push_cmd(TrayCommand::Show);
            return 0;
        } else if ev == WM_RBUTTONUP {
            let menu = CreatePopupMenu();
            if !menu.is_null() {
                AppendMenuW(menu, MF_STRING, ID_TRAY_SHOW, to_wide("顯示主視窗").as_ptr());
                AppendMenuW(menu, MF_STRING, ID_TRAY_TOGGLE, to_wide("開啟 / 關閉巨集").as_ptr());
                AppendMenuW(menu, MF_STRING, ID_TRAY_SETTINGS, to_wide("設定").as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT, to_wide("關閉程式").as_ptr());

                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                SetForegroundWindow(hwnd);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    pt.x,
                    pt.y,
                    0,
                    hwnd,
                    std::ptr::null(),
                );
                DestroyMenu(menu);

                // Act directly via Win32 + Engine so menu works even while main window is hidden (#6)
                match cmd as usize {
                    ID_TRAY_SHOW => {
                        TrayController::restore_main_window();
                        push_cmd(TrayCommand::Show);
                    }
                    ID_TRAY_TOGGLE => {
                        let new_on = crate::engine::toggle_master_global();
                        TrayController::set_status(new_on);
                    }
                    ID_TRAY_SETTINGS => {
                        push_cmd(TrayCommand::OpenSettings);
                        TrayController::restore_main_window();
                    }
                    ID_TRAY_EXIT => {
                        TrayController::remove_icon();
                        std::process::exit(0);
                    }
                    _ => {}
                }
            }
            return 0;
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
