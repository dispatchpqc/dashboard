//! Popup thông báo của Windows qua biểu tượng khay hệ thống (không cần đóng gói MSIX).
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;

#[repr(C)]
struct NotifyIconData {
    size: u32,
    hwnd: isize,
    id: u32,
    flags: u32,
    callback_message: u32,
    icon: isize,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon_icon: isize,
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<NotifyIconData>() == 976);

#[repr(C)]
struct FlashInfo {
    size: u32,
    hwnd: isize,
    flags: u32,
    count: u32,
    timeout: u32,
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *const NotifyIconData) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
    fn CallWindowProcW(prev: isize, hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn LoadIconW(instance: isize, name: usize) -> isize;
    fn GetForegroundWindow() -> isize;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn FlashWindowEx(info: *const FlashInfo) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_INFO: u32 = 0x10;
const CALLBACK: u32 = 0x8000 + 77; // WM_APP + 77
const NIN_BALLOONUSERCLICK: u32 = 0x0405;
const WM_LBUTTONUP: u32 = 0x0202;
const GWLP_WNDPROC: i32 = -4;

static OWNER: AtomicIsize = AtomicIsize::new(0);
static OLD_PROC: AtomicIsize = AtomicIsize::new(0);
static CLICKED: AtomicBool = AtomicBool::new(false);
static LAST_APP: Mutex<String> = Mutex::new(String::new());

unsafe extern "system" fn window_proc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == CALLBACK {
        let event = lparam as u32;
        if event == NIN_BALLOONUSERCLICK || event == WM_LBUTTONUP {
            CLICKED.store(true, Ordering::SeqCst);
        }
        return 0;
    }
    CallWindowProcW(OLD_PROC.load(Ordering::SeqCst), hwnd, msg, wparam, lparam)
}

fn copy_wide<const N: usize>(dst: &mut [u16; N], text: &str) {
    let mut i = 0;
    for ch in text.chars() {
        let mut units = [0u16; 2];
        let encoded = ch.encode_utf16(&mut units);
        if i + encoded.len() >= N {
            break;
        }
        dst[i..i + encoded.len()].copy_from_slice(encoded);
        i += encoded.len();
    }
    dst[i] = 0;
}

fn blank(hwnd: isize) -> NotifyIconData {
    // SAFETY: cấu trúc chỉ gồm số nguyên và mảng số nguyên.
    let mut data: NotifyIconData = unsafe { std::mem::zeroed() };
    data.size = std::mem::size_of::<NotifyIconData>() as u32;
    data.hwnd = hwnd;
    data.id = 1;
    data
}

fn ensure_icon(hwnd: isize) -> bool {
    if OWNER.load(Ordering::SeqCst) == hwnd {
        return true;
    }
    unsafe {
        let mut data = blank(hwnd);
        data.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.callback_message = CALLBACK;
        data.icon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1);
        if data.icon == 0 {
            data.icon = LoadIconW(0, 32512); // IDI_APPLICATION
        }
        copy_wide(&mut data.tip, "SUN PhuQuoc WorkHub");
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            return false;
        }
        if OLD_PROC.load(Ordering::SeqCst) == 0 {
            let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, window_proc as usize as isize);
            OLD_PROC.store(old, Ordering::SeqCst);
        }
    }
    OWNER.store(hwnd, Ordering::SeqCst);
    true
}

pub fn show(hwnd: isize, app_id: &str, title: &str, body: &str) {
    if hwnd == 0 || !ensure_icon(hwnd) {
        return;
    }
    if let Ok(mut last) = LAST_APP.lock() {
        *last = app_id.to_string();
    }
    let mut data = blank(hwnd);
    data.flags = NIF_INFO;
    data.info_flags = 0x01 | 0x80; // NIIF_INFO | NIIF_RESPECT_QUIET_TIME
    copy_wide(&mut data.info_title, title);
    copy_wide(&mut data.info, if body.is_empty() { "Có tin mới" } else { body });
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &data);
        if GetForegroundWindow() != hwnd {
            let flash = FlashInfo {
                size: std::mem::size_of::<FlashInfo>() as u32,
                hwnd,
                flags: 0x02 | 0x0C, // thanh tác vụ, đến khi cửa sổ được chọn
                count: 3,
                timeout: 0,
            };
            FlashWindowEx(&flash);
        }
    }
}

pub fn take_click() -> Option<String> {
    if !CLICKED.swap(false, Ordering::SeqCst) {
        return None;
    }
    LAST_APP.lock().ok().map(|s| s.clone()).filter(|s| !s.is_empty())
}

pub fn is_foreground(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { GetForegroundWindow() } == hwnd
}

pub fn bring_to_front(hwnd: isize) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, 9); // SW_RESTORE
        }
        SetForegroundWindow(hwnd);
    }
}

pub fn remove() {
    let hwnd = OWNER.swap(0, Ordering::SeqCst);
    if hwnd != 0 {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &blank(hwnd)) };
    }
}
