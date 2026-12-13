//! Minimal, dependency-free Win32 HID access (setupapi + hid.dll).
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms, dead_code)]

use std::ffi::c_void;
use std::ptr::null_mut;

pub type HANDLE = *mut c_void;
pub type BOOL = i32;
pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GUID {
    pub d1: u32,
    pub d2: u16,
    pub d3: u16,
    pub d4: [u8; 8],
}

#[repr(C)]
struct SP_DEVICE_INTERFACE_DATA {
    cbSize: u32,
    guid: GUID,
    flags: u32,
    reserved: usize,
}

#[repr(C)]
struct HIDD_ATTRIBUTES {
    Size: u32,
    VendorID: u16,
    ProductID: u16,
    VersionNumber: u16,
}

#[repr(C)]
#[derive(Default)]
struct HIDP_CAPS {
    Usage: u16,
    UsagePage: u16,
    InputReportByteLength: u16,
    OutputReportByteLength: u16,
    FeatureReportByteLength: u16,
    Reserved: [u16; 17],
    rest: [u16; 10],
}

#[repr(C)]
pub struct OVERLAPPED {
    Internal: usize,
    InternalHigh: usize,
    Offset: u32,
    OffsetHigh: u32,
    pub hEvent: HANDLE,
}

#[link(name = "setupapi")]
extern "system" {
    fn SetupDiGetClassDevsW(guid: *const GUID, enumerator: *const u16, hwnd: *mut c_void, flags: u32) -> HANDLE;
    fn SetupDiEnumDeviceInterfaces(set: HANDLE, info: *mut c_void, guid: *const GUID, idx: u32, data: *mut SP_DEVICE_INTERFACE_DATA) -> BOOL;
    fn SetupDiGetDeviceInterfaceDetailW(set: HANDLE, data: *mut SP_DEVICE_INTERFACE_DATA, detail: *mut u8, size: u32, req: *mut u32, info: *mut c_void) -> BOOL;
    fn SetupDiDestroyDeviceInfoList(set: HANDLE) -> BOOL;
}

#[link(name = "hid")]
extern "system" {
    fn HidD_GetHidGuid(guid: *mut GUID);
    fn HidD_GetAttributes(h: HANDLE, a: *mut HIDD_ATTRIBUTES) -> u8;
    fn HidD_GetPreparsedData(h: HANDLE, p: *mut isize) -> u8;
    fn HidD_FreePreparsedData(p: isize) -> u8;
    fn HidP_GetCaps(p: isize, caps: *mut HIDP_CAPS) -> i32;
    fn HidD_GetFeature(h: HANDLE, buf: *mut u8, len: u32) -> u8;
    fn HidD_SetFeature(h: HANDLE, buf: *const u8, len: u32) -> u8;
    fn HidD_SetOutputReport(h: HANDLE, buf: *const u8, len: u32) -> u8;
    fn HidD_GetInputReport(h: HANDLE, buf: *mut u8, len: u32) -> u8;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *mut c_void, disp: u32, flags: u32, tmpl: HANDLE) -> HANDLE;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    fn ReadFile(h: HANDLE, buf: *mut u8, len: u32, read: *mut u32, ov: *mut OVERLAPPED) -> BOOL;
    fn WriteFile(h: HANDLE, buf: *const u8, len: u32, written: *mut u32, ov: *mut OVERLAPPED) -> BOOL;
    pub fn CreateEventW(sa: *mut c_void, manual: BOOL, initial: BOOL, name: *const u16) -> HANDLE;
    pub fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    fn GetOverlappedResult(h: HANDLE, ov: *mut OVERLAPPED, n: *mut u32, wait: BOOL) -> BOOL;
    fn CancelIoEx(h: HANDLE, ov: *mut OVERLAPPED) -> BOOL;
    pub fn GetLastError() -> u32;
    pub fn Sleep(ms: u32);
}

const DIGCF_PRESENT: u32 = 0x2;
const DIGCF_DEVICEINTERFACE: u32 = 0x10;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_RW: u32 = 0x3;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
const ERROR_IO_PENDING: u32 = 997;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[derive(Clone, Debug)]
pub struct HidInfo {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub in_len: u16,
    pub out_len: u16,
    pub feat_len: u16,
}

fn open_raw(path: &str, access: u32, overlapped: bool) -> HANDLE {
    let w = wide(path);
    unsafe {
        CreateFileW(w.as_ptr(), access, FILE_SHARE_RW, null_mut(), OPEN_EXISTING,
            if overlapped { FILE_FLAG_OVERLAPPED } else { 0 }, null_mut())
    }
}

/// Enumerate HID interfaces, optionally filtering by vendor id.
pub fn enumerate(vid_filter: &[u16]) -> Vec<HidInfo> {
    let mut out = Vec::new();
    unsafe {
        let mut guid = GUID::default();
        HidD_GetHidGuid(&mut guid);
        let set = SetupDiGetClassDevsW(&guid, std::ptr::null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut i = 0;
        loop {
            let mut d = SP_DEVICE_INTERFACE_DATA { cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, guid: GUID::default(), flags: 0, reserved: 0 };
            if SetupDiEnumDeviceInterfaces(set, null_mut(), &guid, i, &mut d) == 0 {
                break;
            }
            i += 1;
            let mut req = 0u32;
            SetupDiGetDeviceInterfaceDetailW(set, &mut d, null_mut(), 0, &mut req, null_mut());
            if req < 8 { continue; }
            // SP_DEVICE_INTERFACE_DETAIL_DATA_W: u32 cbSize then WCHAR[]; cbSize must be 8 on x64.
            let mut buf = vec![0u8; req as usize + 8];
            *(buf.as_mut_ptr() as *mut u32) = 8;
            if SetupDiGetDeviceInterfaceDetailW(set, &mut d, buf.as_mut_ptr(), req, null_mut(), null_mut()) == 0 {
                continue;
            }
            let p = buf.as_ptr().add(4) as *const u16;
            let mut n = 0;
            while *p.add(n) != 0 { n += 1; }
            let path = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            // Open with no access rights: enough for attributes & caps even on keyboards/mice.
            let h = open_raw(&path, 0, false);
            if h == INVALID_HANDLE_VALUE { continue; }
            let mut a = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, VendorID: 0, ProductID: 0, VersionNumber: 0 };
            let mut caps = HIDP_CAPS::default();
            let ok = HidD_GetAttributes(h, &mut a) != 0;
            if ok && (vid_filter.is_empty() || vid_filter.contains(&a.VendorID)) {
                let mut pp = 0isize;
                if HidD_GetPreparsedData(h, &mut pp) != 0 {
                    HidP_GetCaps(pp, &mut caps);
                    HidD_FreePreparsedData(pp);
                    out.push(HidInfo {
                        path, vid: a.VendorID, pid: a.ProductID,
                        usage_page: caps.UsagePage, usage: caps.Usage,
                        in_len: caps.InputReportByteLength, out_len: caps.OutputReportByteLength,
                        feat_len: caps.FeatureReportByteLength,
                    });
                }
            }
            CloseHandle(h);
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

pub struct Device {
    pub h: HANDLE,
    ev: HANDLE,
    pub info: HidInfo,
}

unsafe impl Send for Device {}

impl Device {
    pub fn open(info: &HidInfo) -> Option<Device> {
        let mut h = open_raw(&info.path, GENERIC_READ | GENERIC_WRITE, true);
        if h == INVALID_HANDLE_VALUE {
            h = open_raw(&info.path, GENERIC_READ, true);
        }
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let ev = unsafe { CreateEventW(null_mut(), 1, 0, std::ptr::null()) };
        Some(Device { h, ev, info: info.clone() })
    }

    /// Read one input report, waiting at most `ms`. Returns None on timeout/error.
    pub fn read(&self, ms: u32) -> Option<Vec<u8>> {
        let len = self.info.in_len.max(1) as usize;
        let mut buf = vec![0u8; len];
        let mut ov = OVERLAPPED { Internal: 0, InternalHigh: 0, Offset: 0, OffsetHigh: 0, hEvent: self.ev };
        unsafe {
            let mut n = 0u32;
            let ok = ReadFile(self.h, buf.as_mut_ptr(), len as u32, &mut n, &mut ov);
            if ok == 0 {
                if GetLastError() != ERROR_IO_PENDING { return None; }
                if WaitForSingleObject(self.ev, ms) != 0 {
                    CancelIoEx(self.h, &mut ov);
                    GetOverlappedResult(self.h, &mut ov, &mut n, 1);
                    return None;
                }
                if GetOverlappedResult(self.h, &mut ov, &mut n, 0) == 0 { return None; }
            }
            buf.truncate(n as usize);
            Some(buf)
        }
    }

    /// Write an output report (buf[0] = report id) via the interrupt pipe.
    pub fn write(&self, buf: &[u8]) -> bool {
        let len = self.info.out_len as usize;
        if len == 0 { return false; }
        let mut b = buf.to_vec();
        b.resize(len, 0);
        let mut ov = OVERLAPPED { Internal: 0, InternalHigh: 0, Offset: 0, OffsetHigh: 0, hEvent: self.ev };
        unsafe {
            let mut n = 0u32;
            if WriteFile(self.h, b.as_ptr(), len as u32, &mut n, &mut ov) == 0 {
                if GetLastError() != ERROR_IO_PENDING { return false; }
                if WaitForSingleObject(self.ev, 500) != 0 {
                    CancelIoEx(self.h, &mut ov);
                    GetOverlappedResult(self.h, &mut ov, &mut n, 1);
                    return false;
                }
                return GetOverlappedResult(self.h, &mut ov, &mut n, 0) != 0;
            }
            true
        }
    }

    pub fn set_output(&self, buf: &[u8]) -> bool {
        let mut b = buf.to_vec();
        b.resize(self.info.out_len.max(buf.len() as u16) as usize, 0);
        unsafe { HidD_SetOutputReport(self.h, b.as_ptr(), b.len() as u32) != 0 }
    }

    pub fn set_feature(&self, buf: &[u8]) -> bool {
        let mut b = buf.to_vec();
        b.resize(self.info.feat_len.max(buf.len() as u16) as usize, 0);
        unsafe { HidD_SetFeature(self.h, b.as_ptr(), b.len() as u32) != 0 }
    }

    /// SET_FEATURE with the buffer exactly as given (no padding to the max length).
    pub fn set_feature_raw(&self, buf: &[u8]) -> bool {
        unsafe { HidD_SetFeature(self.h, buf.as_ptr(), buf.len() as u32) != 0 }
    }

    /// GET_FEATURE into `buf` (buf[0] = report id) without resizing.
    pub fn get_feature_raw(&self, buf: &mut [u8]) -> bool {
        unsafe { HidD_GetFeature(self.h, buf.as_mut_ptr(), buf.len() as u32) != 0 }
    }

    pub fn get_feature(&self, report_id: u8) -> Option<Vec<u8>> {
        let mut b = vec![0u8; self.info.feat_len.max(2) as usize];
        b[0] = report_id;
        unsafe { (HidD_GetFeature(self.h, b.as_mut_ptr(), b.len() as u32) != 0).then_some(b) }
    }

    pub fn get_input(&self, report_id: u8) -> Option<Vec<u8>> {
        let mut b = vec![0u8; self.info.in_len.max(2) as usize];
        b[0] = report_id;
        unsafe { (HidD_GetInputReport(self.h, b.as_mut_ptr(), b.len() as u32) != 0).then_some(b) }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.h);
            CloseHandle(self.ev);
        }
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}
