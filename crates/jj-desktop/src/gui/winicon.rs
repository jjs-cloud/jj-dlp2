//! Windows: gives the window class the exe's embedded icon so the taskbar keeps it while the UI is frozen.

use std::time::Duration;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetSystemMetrics, GetWindow, GetWindowThreadProcessId, IsWindowVisible, LoadImageW, SetClassLongPtrW, GCLP_HICON,
    GCLP_HICONSM, GW_OWNER, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
};

/// Resource id that build.rs gives the embedded icon.
const ICON_RESOURCE_ID: usize = 1;

/// Waits in the background for the main window to exist, then sets its class icons.
pub fn start() {
    std::thread::spawn(|| {
        for _ in 0..100 {
            if apply() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

/// Sets the big and small class icons of this process's main window; false when there is no window yet.
fn apply() -> bool {
    let mut found: HWND = std::ptr::null_mut();
    unsafe { EnumWindows(Some(find_main), &mut found as *mut HWND as LPARAM) };
    if found.is_null() {
        return false;
    }
    let big = load(SM_CXICON, SM_CYICON);
    let small = load(SM_CXSMICON, SM_CYSMICON);
    unsafe {
        if big != 0 {
            SetClassLongPtrW(found, GCLP_HICON, big);
        }
        if small != 0 {
            SetClassLongPtrW(found, GCLP_HICONSM, small);
        }
    }
    true
}

/// Loads the embedded icon at the system's icon size for the two metrics; 0 when it cannot be loaded.
fn load(cx: i32, cy: i32) -> isize {
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        LoadImageW(module, ICON_RESOURCE_ID as *const u16, IMAGE_ICON, GetSystemMetrics(cx), GetSystemMetrics(cy), LR_DEFAULTCOLOR) as isize
    }
}

/// Stops at the first visible, unowned window of this process and stores its handle through `lparam`.
unsafe extern "system" fn find_main(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() {
            *(lparam as *mut HWND) = hwnd;
            return 0;
        }
    }
    1
}
