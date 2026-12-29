use std::sync::atomic::{AtomicIsize, Ordering};
use std::thread;
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MUTEX_NAME: &str = "Local\\YumeKey_SingleInstance_Mutex";
static ACTIVE_MUTEX: AtomicIsize = AtomicIsize::new(0);

/// Explicitly releases our single-instance mutex right before relaunching as admin (#23)
pub fn release_for_relaunch() {
    let raw = ACTIVE_MUTEX.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            CloseHandle(raw as HANDLE);
        }
    }
}

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        let cur = ACTIVE_MUTEX.swap(0, Ordering::SeqCst);
        if cur != 0 {
            unsafe {
                CloseHandle(cur as HANDLE);
            }
        } else if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct FindExisting {
    my_pid: u32,
    found_hwnd: HWND,
    found_pid: u32,
}

unsafe extern "system" fn enum_existing_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut FindExisting);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 || pid == ctx.my_pid {
        return 1;
    }

    let mut buf = [0u16; 128];
    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len > 0 {
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        if title == "YumeKey" {
            ctx.found_hwnd = hwnd;
            ctx.found_pid = pid;
            return 0;
        }
    }
    1
}

unsafe fn find_existing_main_window() -> Option<(HWND, u32)> {
    let mut search = FindExisting {
        my_pid: GetCurrentProcessId(),
        found_hwnd: std::ptr::null_mut(),
        found_pid: 0,
    };
    EnumWindows(Some(enum_existing_cb), &mut search as *mut _ as LPARAM);
    if !search.found_hwnd.is_null() {
        return Some((search.found_hwnd, search.found_pid));
    }
    None
}

unsafe fn find_existing_tray_pid() -> Option<u32> {
    let class_name = to_wide("YumeKeyTrayWindowClass");
    let mut hwnd = FindWindowExW(
        HWND_MESSAGE,
        std::ptr::null_mut(),
        class_name.as_ptr(),
        std::ptr::null(),
    );
    let my_pid = GetCurrentProcessId();
    while !hwnd.is_null() {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 && pid != my_pid {
            return Some(pid);
        }
        hwnd = FindWindowExW(
            HWND_MESSAGE,
            hwnd,
            class_name.as_ptr(),
            std::ptr::null(),
        );
    }
    None
}

unsafe fn is_window_responsive(hwnd: HWND) -> bool {
    let mut result: usize = 0;
    let ok = SendMessageTimeoutW(
        hwnd,
        WM_NULL,
        0,
        0,
        SMTO_ABORTIFHUNG | SMTO_BLOCK,
        1500,
        &mut result,
    );
    ok != 0
}

unsafe fn terminate_pid(pid: u32) {
    let hproc = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
    if !hproc.is_null() {
        TerminateProcess(hproc, 1);
        WaitForSingleObject(hproc, 2000);
        CloseHandle(hproc);
    }
}

unsafe fn activate_window(hwnd: HWND) {
    ShowWindow(hwnd, SW_SHOW);
    ShowWindow(hwnd, SW_RESTORE);
    BringWindowToTop(hwnd);
    SetForegroundWindow(hwnd);
}

/// Ensures at most one YumeKey instance runs at a time:
/// - If no other instance exists -> returns `Some(SingleInstanceGuard)` to proceed normally.
/// - If another instance exists and is responsive -> restores & focuses its main window, returns `None` (caller exits).
/// - If another instance exists but is hung -> terminates the hung process and returns `Some(guard)` to restart cleanly.
pub fn acquire_or_activate() -> Option<SingleInstanceGuard> {
    let is_relaunch = std::env::args().any(|a| a == "--relaunch");
    unsafe {
        let wname = to_wide(MUTEX_NAME);
        let mut handle = CreateMutexW(std::ptr::null(), 1, wname.as_ptr());
        if handle.is_null() {
            return Some(SingleInstanceGuard {
                handle: std::ptr::null_mut(),
            });
        }

        // If relaunching as admin (#23), wait briefly for the previous non-admin process to exit
        if is_relaunch && GetLastError() == ERROR_ALREADY_EXISTS {
            for _ in 0..25 {
                CloseHandle(handle);
                thread::sleep(Duration::from_millis(80));
                handle = CreateMutexW(std::ptr::null(), 1, wname.as_ptr());
                if !handle.is_null() && GetLastError() != ERROR_ALREADY_EXISTS {
                    break;
                }
            }
        }

        if GetLastError() != ERROR_ALREADY_EXISTS {
            ACTIVE_MUTEX.store(handle as isize, Ordering::SeqCst);
            return Some(SingleInstanceGuard { handle });
        }

        // Another instance already owns the mutex.
        if let Some((hwnd, pid)) = find_existing_main_window() {
            if is_window_responsive(hwnd) {
                activate_window(hwnd);
                CloseHandle(handle);
                return None;
            }
            // Existing window is hung -> kill it and take over.
            terminate_pid(pid);
            thread::sleep(Duration::from_millis(120));
        } else {
            // Brief grace wait in case the existing instance is still initializing its window.
            thread::sleep(Duration::from_millis(300));
            if let Some((hwnd, pid)) = find_existing_main_window() {
                if is_window_responsive(hwnd) {
                    activate_window(hwnd);
                    CloseHandle(handle);
                    return None;
                }
                terminate_pid(pid);
                thread::sleep(Duration::from_millis(120));
            } else if let Some(tray_pid) = find_existing_tray_pid() {
                // Tray exists without a reachable main window -> hung/zombie instance, terminate & restart.
                terminate_pid(tray_pid);
                thread::sleep(Duration::from_millis(120));
            }
        }

        // Re-create / claim the mutex after terminating the hung instance.
        CloseHandle(handle);
        let new_handle = CreateMutexW(std::ptr::null(), 1, wname.as_ptr());
        ACTIVE_MUTEX.store(new_handle as isize, Ordering::SeqCst);
        Some(SingleInstanceGuard { handle: new_handle })
    }
}
