//! Win32 declarations for the tray UI (user32, gdi32, shell32, advapi32).
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms, dead_code)]

use std::ffi::c_void;
pub use crate::hid::{GUID, HANDLE};

pub type HWND = isize;
pub type HICON = isize;
pub type HMENU = isize;
pub type HDC = isize;
pub type HGDIOBJ = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: isize,
    pub hIcon: isize,
    pub hCursor: isize,
    pub hbrBackground: isize,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: isize,
}

#[repr(C)]
#[derive(Default)]
pub struct POINT { pub x: i32, pub y: i32 }

#[repr(C)]
#[derive(Default)]
pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub private: u32,
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: u32,
    pub hWnd: HWND,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uVersion: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: GUID,
    pub hBalloonIcon: HICON,
}

#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
pub struct ICONINFO {
    pub fIcon: i32,
    pub xHotspot: u32,
    pub yHotspot: u32,
    pub hbmMask: HGDIOBJ,
    pub hbmColor: HGDIOBJ,
}

#[repr(C)]
#[derive(Default)]
pub struct SYSTEMTIME {
    pub wYear: u16, pub wMonth: u16, pub wDayOfWeek: u16, pub wDay: u16,
    pub wHour: u16, pub wMinute: u16, pub wSecond: u16, pub wMilliseconds: u16,
}

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: i32,
    pub rcPaint: RECT,
    pub fRestore: i32,
    pub fIncUpdate: i32,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub hwndTrack: HWND,
    pub dwHoverTime: u32,
}

#[link(name = "user32")]
extern "system" {
    pub fn InvalidateRect(h: HWND, r: *const RECT, erase: i32) -> i32;
    pub fn BeginPaint(h: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(h: HWND, ps: *const PAINTSTRUCT) -> i32;
    pub fn ShowWindow(h: HWND, cmd: i32) -> i32;
    pub fn IsWindowVisible(h: HWND) -> i32;
    pub fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    pub fn MonitorFromPoint(pt: POINT, flags: u32) -> isize;
    pub fn GetMonitorInfoW(m: isize, mi: *mut MONITORINFO) -> i32;
    pub fn LoadCursorW(inst: isize, name: *const u16) -> isize;
    pub fn TrackMouseEvent(t: *mut TRACKMOUSEEVENT) -> i32;
    pub fn GetClientRect(h: HWND, r: *mut RECT) -> i32;
    pub fn SetCapture(h: HWND) -> HWND;
    pub fn GetKeyState(vk: i32) -> i16;
    pub fn ReleaseCapture() -> i32;
    pub fn RegisterClassExW(c: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(ex: u32, cls: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: HWND, menu: HMENU, inst: isize, p: *mut c_void) -> HWND;
    pub fn DefWindowProcW(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn GetMessageW(m: *mut MSG, h: HWND, a: u32, b: u32) -> i32;
    pub fn TranslateMessage(m: *const MSG) -> i32;
    pub fn DispatchMessageW(m: *const MSG) -> LRESULT;
    pub fn PostMessageW(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn RegisterWindowMessageW(s: *const u16) -> u32;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(m: HMENU, flags: u32, id: usize, s: *const u16) -> i32;
    pub fn TrackPopupMenu(m: HMENU, flags: u32, x: i32, y: i32, r: i32, h: HWND, rc: *const RECT) -> i32;
    pub fn DestroyMenu(m: HMENU) -> i32;
    pub fn SetForegroundWindow(h: HWND) -> i32;
    pub fn GetCursorPos(p: *mut POINT) -> i32;
    pub fn CreateIconIndirect(i: *const ICONINFO) -> HICON;
    pub fn DestroyIcon(i: HICON) -> i32;
    pub fn GetSystemMetrics(i: i32) -> i32;
    pub fn GetDC(h: HWND) -> HDC;
    pub fn ReleaseDC(h: HWND, dc: HDC) -> i32;
    pub fn DrawTextW(dc: HDC, s: *const u16, n: i32, r: *mut RECT, f: u32) -> i32;
    pub fn SetProcessDpiAwarenessContext(v: isize) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(dc: HDC) -> HDC;
    pub fn DeleteDC(dc: HDC) -> i32;
    pub fn CreateDIBSection(dc: HDC, bmi: *const BITMAPINFOHEADER, usage: u32, bits: *mut *mut u8, sec: HANDLE, off: u32) -> HGDIOBJ;
    pub fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const c_void) -> HGDIOBJ;
    pub fn SelectObject(dc: HDC, o: HGDIOBJ) -> HGDIOBJ;
    pub fn DeleteObject(o: HGDIOBJ) -> i32;
    pub fn CreateFontW(h: i32, w: i32, esc: i32, orient: i32, weight: i32, italic: u32, underline: u32, strike: u32, charset: u32, outp: u32, clip: u32, quality: u32, pitch: u32, face: *const u16) -> HGDIOBJ;
    pub fn SetBkMode(dc: HDC, mode: i32) -> i32;
    pub fn SetTextColor(dc: HDC, c: u32) -> u32;
    pub fn GdiFlush() -> i32;
    pub fn SetDIBitsToDevice(dc: HDC, xd: i32, yd: i32, w: u32, h: u32, xs: i32, ys: i32, start: u32, lines: u32, bits: *const c_void, bmi: *const BITMAPINFOHEADER, usage: u32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(h: HWND, attr: u32, v: *const c_void, size: u32) -> i32;
}

#[link(name = "shcore")]
extern "system" {
    pub fn GetDpiForMonitor(m: isize, ty: u32, x: *mut u32, y: *mut u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(msg: u32, data: *mut NOTIFYICONDATAW) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegCreateKeyExW(k: isize, sub: *const u16, r: u32, cls: *const u16, opt: u32, sam: u32, sa: *mut c_void, out: *mut isize, disp: *mut u32) -> i32;
    pub fn RegSetValueExW(k: isize, name: *const u16, r: u32, ty: u32, data: *const u8, len: u32) -> i32;
    pub fn RegQueryValueExW(k: isize, name: *const u16, r: *mut u32, ty: *mut u32, data: *mut u8, len: *mut u32) -> i32;
    pub fn RegDeleteValueW(k: isize, name: *const u16) -> i32;
    pub fn RegCloseKey(k: isize) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(n: *const u16) -> isize;
    pub fn GetModuleFileNameW(m: isize, buf: *mut u16, n: u32) -> u32;
    pub fn CreateMutexW(sa: *mut c_void, owner: i32, name: *const u16) -> HANDLE;
    pub fn GetLocalTime(t: *mut SYSTEMTIME);
    pub fn GetTickCount() -> u32;
}

pub const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
pub const KEY_ALL: u32 = 0x000F_003F;
pub const REG_SZ: u32 = 1;
pub const REG_DWORD: u32 = 4;

pub fn reg_open(sub: &str) -> Option<isize> {
    let w = crate::hid::wide(sub);
    let mut k = 0isize;
    let r = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, w.as_ptr(), 0, std::ptr::null(), 0, KEY_ALL, std::ptr::null_mut(), &mut k, std::ptr::null_mut()) };
    (r == 0).then_some(k)
}

pub fn reg_get_dword(sub: &str, name: &str) -> Option<u32> {
    let k = reg_open(sub)?;
    let n = crate::hid::wide(name);
    let (mut v, mut len, mut ty) = (0u32, 4u32, 0u32);
    let r = unsafe { RegQueryValueExW(k, n.as_ptr(), std::ptr::null_mut(), &mut ty, &mut v as *mut u32 as *mut u8, &mut len) };
    unsafe { RegCloseKey(k) };
    (r == 0 && ty == REG_DWORD).then_some(v)
}

pub fn reg_set_dword(sub: &str, name: &str, v: u32) {
    if let Some(k) = reg_open(sub) {
        let n = crate::hid::wide(name);
        unsafe {
            RegSetValueExW(k, n.as_ptr(), 0, REG_DWORD, &v as *const u32 as *const u8, 4);
            RegCloseKey(k);
        }
    }
}

pub fn reg_get_string(sub: &str, name: &str) -> Option<String> {
    let k = reg_open(sub)?;
    let n = crate::hid::wide(name);
    let mut buf = vec![0u16; 16384];
    let (mut len, mut ty) = ((buf.len() * 2) as u32, 0u32);
    let r = unsafe { RegQueryValueExW(k, n.as_ptr(), std::ptr::null_mut(), &mut ty, buf.as_mut_ptr() as *mut u8, &mut len) };
    unsafe { RegCloseKey(k) };
    if r != 0 || ty != REG_SZ { return None; }
    buf.truncate(len as usize / 2);
    while buf.last() == Some(&0) { buf.pop(); }
    Some(String::from_utf16_lossy(&buf))
}

pub fn reg_set_string(sub: &str, name: &str, v: &str) {
    if let Some(k) = reg_open(sub) {
        let n = crate::hid::wide(name);
        let d = crate::hid::wide(v);
        unsafe {
            RegSetValueExW(k, n.as_ptr(), 0, REG_SZ, d.as_ptr() as *const u8, (d.len() * 2) as u32);
            RegCloseKey(k);
        }
    }
}

pub fn reg_delete(sub: &str, name: &str) {
    if let Some(k) = reg_open(sub) {
        let n = crate::hid::wide(name);
        unsafe {
            RegDeleteValueW(k, n.as_ptr());
            RegCloseKey(k);
        }
    }
}

/// Copy a string into a fixed UTF-16 buffer (truncating, NUL-terminated).
pub fn fill(dst: &mut [u16], s: &str) {
    let mut i = 0;
    for c in s.encode_utf16() {
        if i + 1 >= dst.len() { break; }
        dst[i] = c;
        i += 1;
    }
    dst[i] = 0;
}
