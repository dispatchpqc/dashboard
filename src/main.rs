#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;
use tao::dpi::{PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, WindowBuilder};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

#[cfg(target_os = "windows")]
use tao::platform::windows::WindowExtWindows;

const SIDEBAR_OPEN_W: f64 = 240.0;
const SIDEBAR_CLOSED_W: f64 = 64.0;
const TOAST_W: f64 = 340.0;
const TOAST_H: f64 = 84.0;
const BRF_W: f64 = 278.0;
const BRF_H: f64 = 34.0;
const EDGE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

const APP_ICON_RGBA: &[u8] = include_bytes!("app_icon.bin");
const LOGIN_HTML: &str = include_str!("login.html");
const SIDEBAR_HTML: &str = include_str!("sidebar.html");
const DSP_ASST_HTML: &str = include_str!("dsp_asst.html");
const WINDY_HTML: &str = include_str!("windy.html");
const TOAST_HTML: &str = include_str!("toast.html");
const DOWNLOADS_HTML: &str = include_str!("downloads.html");
const BRF_PILL_HTML: &str = include_str!("brf_pill.html");
const VIBER_HOST_HTML: &str = include_str!("viber_host.html");
const AI_HTML: &str = include_str!("ai_assistant.html");

#[cfg(target_os = "windows")]
mod win_embed {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    pub const GWL_STYLE: i32 = -16;
    pub const WS_CHILD: isize = 0x4000_0000;
    pub const WS_CAPTION: isize = 0x00C0_0000;
    pub const WS_THICKFRAME: isize = 0x0004_0000;
    pub const WS_MINIMIZEBOX: isize = 0x0002_0000;
    pub const WS_MAXIMIZEBOX: isize = 0x0001_0000;
    pub const WS_SYSMENU: isize = 0x0008_0000;
    pub const SW_HIDE: i32 = 0;
    pub const SW_SHOW: i32 = 5;
    pub const SWP_NOZORDER: u32 = 0x0004;
    pub const SWP_FRAMECHANGED: u32 = 0x0020;

    type EnumWindowsProc = extern "system" fn(hwnd: isize, lparam: isize) -> i32;

    extern "system" {
        fn EnumWindows(cb: EnumWindowsProc, lparam: isize) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn GetWindowTextLengthW(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, buf: *mut u16, max_count: i32) -> i32;
        fn SetParent(child: isize, new_parent: isize) -> isize;
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, new_long: isize) -> isize;
        fn MoveWindow(hwnd: isize, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn SetWindowPos(hwnd: isize, insert_after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }

    struct SearchCtx {
        exclude_hwnd: isize,
        found: isize,
    }

    pub fn window_title(hwnd: isize) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let read = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
            if read <= 0 {
                return String::new();
            }
            OsString::from_wide(&buf[..read as usize]).to_string_lossy().to_string()
        }
    }

    extern "system" fn enum_cb(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            let ctx = &mut *(lparam as *mut SearchCtx);
            if hwnd == ctx.exclude_hwnd || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let title = window_title(hwnd);
            let low = title.to_lowercase();
            // Match Rakuten Viber / Viber desktop window, exclude WorkHub or browsers
            if (low == "viber" || low.starts_with("rakuten viber") || low.ends_with(" - viber"))
                && !low.contains("sun phuquoc")
                && !low.contains("edge")
                && !low.contains("chrome")
            {
                ctx.found = hwnd;
                return 0;
            }
            1
        }
    }

    pub fn is_valid(hwnd: isize) -> bool {
        hwnd != 0 && unsafe { IsWindow(hwnd) != 0 }
    }

    pub fn find_viber_window(exclude_hwnd: isize) -> Option<isize> {
        let mut ctx = SearchCtx { exclude_hwnd, found: 0 };
        unsafe {
            EnumWindows(enum_cb, (&mut ctx as *mut SearchCtx) as isize);
        }
        if ctx.found != 0 { Some(ctx.found) } else { None }
    }

    pub fn attach_child(child: isize, parent: isize, x: i32, y: i32, w: i32, h: i32) -> isize {
        unsafe {
            let orig_style = GetWindowLongPtrW(child, GWL_STYLE);
            let new_style = (orig_style & !(WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU)) | WS_CHILD;
            SetParent(child, parent);
            SetWindowLongPtrW(child, GWL_STYLE, new_style);
            SetWindowPos(child, 0, x, y, w, h, SWP_NOZORDER | SWP_FRAMECHANGED);
            MoveWindow(child, x, y, w, h, 1);
            ShowWindow(child, SW_SHOW);
            orig_style
        }
    }

    pub fn set_child_bounds(child: isize, x: i32, y: i32, w: i32, h: i32) {
        if is_valid(child) {
            unsafe { MoveWindow(child, x, y, w, h, 1); }
        }
    }

    pub fn set_child_visible(child: isize, visible: bool) {
        if is_valid(child) {
            unsafe { ShowWindow(child, if visible { SW_SHOW } else { SW_HIDE }); }
        }
    }

    pub fn detach_child(child: isize, orig_style: isize) {
        if is_valid(child) {
            unsafe {
                SetParent(child, 0);
                if orig_style != 0 {
                    SetWindowLongPtrW(child, GWL_STYLE, orig_style);
                }
                SetWindowPos(child, 0, 120, 80, 960, 680, SWP_NOZORDER | SWP_FRAMECHANGED);
                ShowWindow(child, SW_SHOW);
            }
        }
    }
}

#[derive(Debug, Clone)]
enum UserEvent {
    IpcLogin(String),
    IpcSidebar(String),
    IpcToast(String),
    IpcNotify(String),
    IpcDownloads(String),
    IpcViberHost(String),
    IpcAi(String),
    IpcBrf(String),
    IpcBrfPill(String),
    FileDownloaded { name: String, path: String },
    PollViber,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SessionData {
    username: String,
    #[serde(default)]
    display_name: String,
    role: String,
    permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DownloadedFile {
    name: String,
    path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppItem {
    id: String,
    name: String,
    subtitle: String,
    color: String,
    group: String,
    url: String,
    kind: String, // "dsp" | "windy" | "downloads" | "viber" | "url"
    dsp_page: Option<String>,
    removable: bool,
}

#[derive(Debug, Serialize)]
struct SidebarState<'a> {
    apps: &'a [AppItem],
    active: &'a str,
    loaded: Vec<String>,
    unread: &'a HashMap<String, u32>,
    collapsed: bool,
    brf_visible: bool,
    username: &'a str,
    display_name: &'a str,
    role: &'a str,
}

fn start_local_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("Failed to bind local server");
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0u8; 4096];
                let Ok(n) = stream.read(&mut buf) else { return; };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/").split('?').next().unwrap_or("/");
                let (status, body): (&str, &[u8]) = match path {
                    "/login.html" => ("200 OK", LOGIN_HTML.as_bytes()),
                    "/sidebar.html" => ("200 OK", SIDEBAR_HTML.as_bytes()),
                    "/dsp_asst.html" | "/" => ("200 OK", DSP_ASST_HTML.as_bytes()),
                    "/windy.html" => ("200 OK", WINDY_HTML.as_bytes()),
                    "/toast.html" => ("200 OK", TOAST_HTML.as_bytes()),
                    "/downloads.html" => ("200 OK", DOWNLOADS_HTML.as_bytes()),
                    "/brf_pill.html" => ("200 OK", BRF_PILL_HTML.as_bytes()),
                    "/viber_host.html" => ("200 OK", VIBER_HOST_HTML.as_bytes()),
                    "/ai_assistant.html" => ("200 OK", AI_HTML.as_bytes()),
                    _ => ("404 Not Found", b"Not Found"),
                };
                let header = format!(
                    "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
                    status, body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(body);
                let _ = stream.flush();
            });
        }
    });
    port
}

fn data_dir() -> PathBuf {
    let dir = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("WorkHub");
    let _ = fs::create_dir_all(&dir);
    dir
}
fn downloads_dir() -> PathBuf {
    let dir = dirs::download_dir().unwrap_or_else(data_dir);
    let _ = fs::create_dir_all(&dir);
    dir
}
fn session_path() -> PathBuf { data_dir().join("session.json") }
fn custom_apps_path() -> PathBuf { data_dir().join("apps.json") }
fn ai_kb_path() -> PathBuf { data_dir().join("ai_kb.json") }
fn brf_corner_path() -> PathBuf { data_dir().join("brf_corner.json") }
fn load_brf_corner() -> String {
    fs::read_to_string(brf_corner_path())
        .ok()
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|c| matches!(c.as_str(), "tl" | "tr" | "bl" | "br"))
        .unwrap_or_else(|| "tr".into())
}
fn save_brf_corner(corner: &str) {
    let _ = fs::write(brf_corner_path(), corner);
}
fn brf_safe_corners(window: &tao::window::Window, collapsed: bool) -> [(&'static str, i32, i32); 4] {
    let scale = window.scale_factor();
    let origin = window.inner_position().unwrap_or_else(|_| PhysicalPosition::new(0, 0));
    let sz = window.inner_size();
    let sb = sidebar_px(window, collapsed) as i32;
    let bw = (BRF_W * scale).round() as i32;
    let bh = (BRF_H * scale).round() as i32;
    let pad = (14.0 * scale).round() as i32;
    let top_safe = (14.0 * scale).round() as i32; // inner_position() is ALREADY below titlebar/close buttons!
    let left_x = origin.x + sb + pad;
    let right_x = origin.x + (sz.width as i32) - bw - pad;
    let top_y = origin.y + top_safe;
    let bot_y = origin.y + (sz.height as i32) - bh - pad;
    [
        ("tl", left_x, top_y),
        ("tr", right_x.max(left_x), top_y),
        ("bl", left_x, bot_y.max(top_y)),
        ("br", right_x.max(left_x), bot_y.max(top_y)),
    ]
}
fn place_brf_at_corner(window: &tao::window::Window, brf_win: &tao::window::Window, collapsed: bool, corner: &str, animate: bool) {
    let corners = brf_safe_corners(window, collapsed);
    let (_, tx, ty) = corners.iter().find(|(k, _, _)| *k == corner).copied().unwrap_or(corners[1]);
    if animate {
        if let Ok(cur) = brf_win.outer_position() {
            let steps = 8;
            for i in 1..=steps {
                let t = i as f64 / steps as f64;
                let ease = 1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t); // ease-out cubic
                let nx = (cur.x as f64 + (tx - cur.x) as f64 * ease).round() as i32;
                let ny = (cur.y as f64 + (ty - cur.y) as f64 * ease).round() as i32;
                brf_win.set_outer_position(PhysicalPosition::new(nx, ny));
                thread::sleep(Duration::from_millis(8));
            }
            return;
        }
    }
    brf_win.set_outer_position(PhysicalPosition::new(tx, ty));
}
fn snap_brf_nearest(window: &tao::window::Window, brf_win: &tao::window::Window, collapsed: bool) -> String {
    let corners = brf_safe_corners(window, collapsed);
    let cur = brf_win.outer_position().unwrap_or_else(|_| PhysicalPosition::new(corners[1].1, corners[1].2));
    let mut best = corners[1];
    let mut best_dist = i64::MAX;
    for c in corners {
        let dx = (cur.x - c.1) as i64;
        let dy = (cur.y - c.2) as i64;
        let d = dx * dx + dy * dy;
        if d < best_dist {
            best_dist = d;
            best = c;
        }
    }
    place_brf_at_corner(window, brf_win, collapsed, best.0, true);
    save_brf_corner(best.0);
    best.0.to_string()
}

fn load_saved_session() -> Option<SessionData> { fs::read_to_string(session_path()).ok().and_then(|s| serde_json::from_str(&s).ok()) }
fn save_session(s: &SessionData) { if let Ok(json) = serde_json::to_string_pretty(s) { let _ = fs::write(session_path(), json); } }
fn clear_session() { let _ = fs::remove_file(session_path()); }

fn authenticate(u: &str, p: &str) -> Option<SessionData> {
    match (u.trim().to_lowercase().as_str(), p) {
        ("admin", "admin") => Some(SessionData {
            username: "admin".into(), display_name: "Admin".into(), role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("admin1", "admin1") => Some(SessionData {
            username: "admin1".into(), display_name: "Admin1".into(), role: "admin1".into(),
            permissions: vec!["filter".into()],
        }),
        ("thanhtai", "123") => Some(SessionData {
            username: "thanhtai".into(), display_name: "Thành Tài".into(), role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("ducloc", "123") => Some(SessionData {
            username: "ducloc".into(), display_name: "Đức Lộc".into(), role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("thanhnghia", "123") => Some(SessionData {
            username: "thanhnghia".into(), display_name: "Thành Nghĩa".into(), role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("tanphuoc", "123") => Some(SessionData {
            username: "tanphuoc".into(), display_name: "Tấn Phước".into(), role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        _ => None,
    }
}

fn builtin_apps(role: &str) -> Vec<AppItem> {
    let mut apps = vec![AppItem {
        id: "dsp_filter".into(), name: "Lọc chuyến bay".into(), subtitle: "Duty Sequences".into(),
        color: "#E30613".into(), group: "dsp".into(), url: String::new(),
        kind: "dsp".into(), dsp_page: Some("filter".into()), removable: false,
    }];
    apps.push(AppItem {
        id: "schedule_web".into(), name: "Lịch trực".into(), subtitle: "Web lịch & Đăng ký off".into(),
        color: "#D97706".into(), group: "dsp".into(),
        url: "https://dispatchpqc.github.io/crewlist-dsp-asst/schedule.html".into(),
        kind: "url".into(), dsp_page: None, removable: false,
    });
    if role == "admin" {
        apps.push(AppItem {
            id: "dsp_print".into(), name: "Check Route / In".into(), subtitle: "Tài liệu chuyến bay".into(),
            color: "#C62828".into(), group: "dsp".into(), url: String::new(),
            kind: "dsp".into(), dsp_page: Some("print".into()), removable: false,
        });
        apps.push(AppItem {
            id: "dsp_ofp".into(), name: "In OFP".into(), subtitle: "Operational Flight Plan".into(),
            color: "#AD1457".into(), group: "dsp".into(), url: String::new(),
            kind: "dsp".into(), dsp_page: Some("ofp".into()), removable: false,
        });
        apps.push(AppItem {
            id: "dsp_pib".into(), name: "Check PIB / MET".into(), subtitle: "NOTAM · METAR · TAF".into(),
            color: "#D48E0A".into(), group: "dsp".into(), url: String::new(),
            kind: "dsp".into(), dsp_page: Some("pib".into()), removable: false,
        });
    }
    apps.extend(vec![
        AppItem {
            id: "outlook".into(), name: "Outlook Mail".into(), subtitle: "Microsoft 365 SSO".into(),
            color: "#0F6CBD".into(), group: "comm".into(), url: "https://outlook.office.com".into(),
            kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "teams".into(), name: "Microsoft Teams".into(), subtitle: "Tự đăng nhập theo Outlook".into(),
            color: "#5B5FC7".into(), group: "comm".into(), url: "https://teams.microsoft.com/v2/".into(),
            kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "viber".into(), name: "Viber Desktop".into(), subtitle: "Nhúng cửa sổ thật".into(),
            color: "#7360F2".into(), group: "comm".into(), url: String::new(),
            kind: "viber".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "sharepoint".into(), name: "DailyOFP SharePoint".into(), subtitle: "SPQAirways · DailyOFP".into(),
            color: "#038387".into(), group: "comm".into(),
            url: "https://sungroupcomvn.sharepoint.com/sites/SPQAirways/DailyOFP".into(),
            kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "fr24".into(), name: "Flightradar24".into(), subtitle: "Live Radar · PQC".into(),
            color: "#E09600".into(), group: "tools".into(),
            url: "https://www.flightradar24.com/10.17,103.99/8".into(),
            kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "windy".into(), name: "Windy Thời tiết".into(), subtitle: "VVPQ · FL / Radar".into(),
            color: "#C47F00".into(), group: "tools".into(), url: String::new(),
            kind: "windy".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "youtube".into(), name: "YouTube".into(), subtitle: "Xem trực tiếp như web".into(),
            color: "#CC0000".into(), group: "tools".into(), url: "https://www.youtube.com".into(),
            kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "ai".into(), name: "AI Offline".into(), subtitle: "Quy trình · MET · Mẫu Mail".into(),
            color: "#9B1C1C".into(), group: "tools".into(), url: String::new(),
            kind: "ai".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "downloads".into(), name: "Tệp đã tải".into(), subtitle: "Mở PDF/ảnh trực tiếp".into(),
            color: "#2E7D32".into(), group: "files".into(), url: String::new(),
            kind: "downloads".into(), dsp_page: None, removable: false,
        },
    ]);
    apps
}

fn load_custom_apps() -> Vec<AppItem> { fs::read_to_string(custom_apps_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
fn save_custom_apps(apps: &[AppItem]) {
    let custom: Vec<&AppItem> = apps.iter().filter(|a| a.removable).collect();
    if let Ok(json) = serde_json::to_string_pretty(&custom) { let _ = fs::write(custom_apps_path(), json); }
}
fn load_all_apps(role: &str) -> Vec<AppItem> { let mut a = builtin_apps(role); a.extend(load_custom_apps()); a }

fn is_inline_viewable(name: &str) -> bool {
    let low = name.to_lowercase();
    [".pdf", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".html", ".htm", ".txt"].iter().any(|e| low.ends_with(e))
}
fn path_to_file_url(path: &str) -> String { format!("file:///{}", path.replace('\\', "/").replace(' ', "%20")) }
fn open_external(path: &str) { let _ = Command::new("cmd").args(["/C", "start", "", path]).spawn(); }

fn sidebar_px(window: &tao::window::Window, collapsed: bool) -> u32 {
    let w = if collapsed { SIDEBAR_CLOSED_W } else { SIDEBAR_OPEN_W };
    (w * window.scale_factor()).round().max(1.0) as u32
}
fn content_dims(window: &tao::window::Window, collapsed: bool) -> (i32, i32, i32, i32) {
    let sz = window.inner_size();
    let sb = sidebar_px(window, collapsed);
    (sb as i32, 0, sz.width.saturating_sub(sb).max(1) as i32, sz.height.max(1) as i32)
}
fn full_rect(window: &tao::window::Window) -> Rect {
    let sz = window.inner_size();
    Rect { position: PhysicalPosition::new(0i32, 0i32).into(), size: PhysicalSize::new(sz.width.max(1), sz.height.max(1)).into() }
}
fn sidebar_rect(window: &tao::window::Window, collapsed: bool) -> Rect {
    let sz = window.inner_size();
    Rect { position: PhysicalPosition::new(0i32, 0i32).into(), size: PhysicalSize::new(sidebar_px(window, collapsed), sz.height.max(1)).into() }
}
fn content_rect(window: &tao::window::Window, collapsed: bool) -> Rect {
    let (x, y, w, h) = content_dims(window, collapsed);
    Rect { position: PhysicalPosition::new(x, y).into(), size: PhysicalSize::new(w as u32, h as u32).into() }
}
#[allow(dead_code)]
fn toast_rect(window: &tao::window::Window) -> Rect {
    let scale = window.scale_factor();
    let sz = window.inner_size();
    let tw = (TOAST_W * scale).round() as u32;
    let th = (TOAST_H * scale).round() as u32;
    let pad = (18.0 * scale).round() as u32;
    Rect {
        position: PhysicalPosition::new(sz.width.saturating_sub(tw + pad) as i32, sz.height.saturating_sub(th + pad) as i32).into(),
        size: PhysicalSize::new(tw, th).into(),
    }
}

fn unread_watcher_js(app_id: &str) -> String {
    format!(
        r#"(function() {{
            if (window.__whWatchInstalled) return;
            window.__whWatchInstalled = true;
            let appBadgeCount = null;
            let lastCount = -1;
            let lastTitle = '';

            function emit(count, title) {{
                const c = Number.isFinite(count) && count > 0 ? Math.floor(count) : 0;
                if (c !== lastCount || (c > 0 && title !== lastTitle)) {{
                    lastCount = c;
                    lastTitle = title || '';
                    try {{
                        if (window.ipc) {{
                            window.ipc.postMessage(JSON.stringify({{
                                cmd: 'unread',
                                id: '{app_id}',
                                count: c,
                                title: lastTitle
                            }}));
                        }}
                    }} catch (e) {{}}
                }}
            }}

            // 0. Intercept Web Notifications & ServiceWorker Notifications
            //    so Teams v2 & Outlook Mail trigger WorkHub's OWN clickable in-app popup!
            try {{
                if (typeof window.Notification === 'function') {{
                    const OrigNotif = window.Notification;
                    function WrappedNotif(title, options) {{
                        try {{
                            if (window.ipc) {{
                                window.ipc.postMessage(JSON.stringify({{
                                    cmd: 'notif_popup',
                                    id: '{app_id}',
                                    title: String(title || ''),
                                    body: String((options && options.body) || '')
                                }}));
                            }}
                        }} catch (e) {{}}
                        return new OrigNotif(title, options);
                    }}
                    WrappedNotif.permission = OrigNotif.permission;
                    WrappedNotif.requestPermission = OrigNotif.requestPermission ? OrigNotif.requestPermission.bind(OrigNotif) : undefined;
                    WrappedNotif.prototype = OrigNotif.prototype;
                    window.Notification = WrappedNotif;
                }}
                if (window.ServiceWorkerRegistration && ServiceWorkerRegistration.prototype.showNotification) {{
                    const origSWShow = ServiceWorkerRegistration.prototype.showNotification;
                    ServiceWorkerRegistration.prototype.showNotification = function(title, options) {{
                        try {{
                            if (window.ipc) {{
                                window.ipc.postMessage(JSON.stringify({{
                                    cmd: 'notif_popup',
                                    id: '{app_id}',
                                    title: String(title || ''),
                                    body: String((options && options.body) || '')
                                }}));
                            }}
                        }} catch (e) {{}}
                        return origSWShow.apply(this, arguments);
                    }};
                }}
            }} catch (e) {{}}

            // 1. Hook OS App Badge API (used by modern Microsoft Teams v2 & Outlook Web)
            try {{
                if (navigator && typeof navigator.setAppBadge === 'function') {{
                    const origSet = navigator.setAppBadge.bind(navigator);
                    navigator.setAppBadge = function(n) {{
                        appBadgeCount = (typeof n === 'number' && n > 0) ? n : 1;
                        emit(appBadgeCount, document.title || '');
                        return origSet(n);
                    }};
                }}
                if (navigator && typeof navigator.clearAppBadge === 'function') {{
                    const origClear = navigator.clearAppBadge.bind(navigator);
                    navigator.clearAppBadge = function() {{
                        appBadgeCount = 0;
                        emit(0, document.title || '');
                        return origClear();
                    }};
                }}
            }} catch (e) {{}}

            // 2. Parse document.title + DOM fallback every 3.5s
            function readCount() {{
                const t = document.title || '';
                const m1 = t.match(/[\(\[]\s*(\d+)\s*[\)\]]/);
                if (m1) return parseInt(m1[1], 10);
                if (typeof appBadgeCount === 'number' && appBadgeCount >= 0) return appBadgeCount;
                try {{
                    // Outlook Web Inbox unread count (Vietnamese "Hộp thư" + English "Inbox")
                    const treeItems = document.querySelectorAll('[role="treeitem"]');
                    for (const el of treeItems) {{
                        const txt = (el.textContent || '').trim();
                        if (/^(Hộp thư|Hộp thư đến|Inbox)\b/i.test(txt)) {{
                            const mNum = txt.match(/(\d{{1,5}})\s*$/);
                            if (mNum) return parseInt(mNum[1], 10);
                        }}
                    }}
                    // Teams v2 rail activity/chat badge fallback
                    let sum = 0;
                    document.querySelectorAll('[data-tid*="badge"], [class*="badge" i]').forEach(el => {{
                        if (el.offsetParent === null) return;
                        const txt = (el.textContent || '').trim();
                        if (/^\d{{1,3}}$/.test(txt)) sum += parseInt(txt, 10);
                    }});
                    if (sum > 0 && sum < 500) return sum;
                }} catch (e) {{}}
                return 0;
            }}

            let lastTopSig = '';
            function checkTeamsTopUnread() {{
                if ('{app_id}' !== 'teams') return;
                try {{
                    const items = document.querySelectorAll('[data-tid*="chat-list-item"], [role="treeitem"], [role="listitem"]');
                    for (const el of items) {{
                        const aria = (el.getAttribute('aria-label') || '');
                        const isUnread = /unread|chưa đọc/i.test(aria) || !!el.querySelector('[data-tid*="unread"], [class*="unread" i]');
                        if (isUnread) {{
                            const sig = (aria || el.textContent || '').trim().slice(0, 120);
                            if (sig && sig !== lastTopSig) {{
                                if (lastTopSig !== '') {{
                                    window.ipc && window.ipc.postMessage(JSON.stringify({{
                                        cmd: 'notif_popup',
                                        id: 'teams',
                                        title: 'Tin nhắn Teams mới',
                                        body: sig.replace(/\s+/g, ' ').slice(0, 90)
                                    }}));
                                }}
                                lastTopSig = sig;
                            }}
                            break;
                        }}
                    }}
                }} catch (e) {{}}
            }}
            function checkOutlookTopMail() {{
                if ('{app_id}' !== 'outlook') return;
                try {{
                    const row = document.querySelector('[role="option"][aria-label]');
                    if (row) {{
                        const sig = (row.getAttribute('aria-label') || '').trim().slice(0, 120);
                        if (sig && sig !== lastTopSig) {{
                            if (lastTopSig !== '' && /unread|chưa đọc/i.test(sig)) {{
                                window.ipc && window.ipc.postMessage(JSON.stringify({{
                                    cmd: 'notif_popup',
                                    id: 'outlook',
                                    title: 'Email mới',
                                    body: sig.replace(/\s+/g, ' ').slice(0, 90)
                                }}));
                            }}
                            lastTopSig = sig;
                        }}
                    }}
                }} catch (e) {{}}
            }}
            function check() {{
                try {{
                    emit(readCount(), document.title || '');
                    checkTeamsTopUnread();
                    checkOutlookTopMail();
                }} catch (e) {{}}
            }}
            setInterval(check, 2500);
            setTimeout(check, 2000);
        }})();"#,
        app_id = app_id
    )
}

fn parse_title_count(title: &str) -> u32 {
    if let Some(s) = title.find('(') {
        if let Some(e) = title[s + 1..].find(')') {
            let inside = &title[s + 1..s + 1 + e];
            if let Ok(n) = inside.trim().parse::<u32>() {
                return n;
            }
        }
    }
    0
}

fn tab_webview_key(app: &AppItem) -> String {
    if app.kind == "dsp" { "dsp".into() } else { app.id.clone() }
}

#[allow(clippy::too_many_arguments)]
fn create_tab_webview(
    window: &tao::window::Window,
    web_context: &mut WebContext,
    port: u16,
    app: &AppItem,
    session: &SessionData,
    collapsed: bool,
    notify_proxy: tao::event_loop::EventLoopProxy<UserEvent>,
    dl_proxy: tao::event_loop::EventLoopProxy<UserEvent>,
    downloads_ipc_proxy: tao::event_loop::EventLoopProxy<UserEvent>,
    viber_ipc_proxy: tao::event_loop::EventLoopProxy<UserEvent>,
    ai_ipc_proxy: tao::event_loop::EventLoopProxy<UserEvent>,
    brf_ipc_proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) -> Option<WebView> {
    let rect = content_rect(window, collapsed);
    let target_url = match app.kind.as_str() {
        "dsp" => format!("http://127.0.0.1:{}/dsp_asst.html?u={}&page={}", port, session.username, app.dsp_page.as_deref().unwrap_or("filter")),
        "windy" => format!("http://127.0.0.1:{}/windy.html", port),
        "downloads" => format!("http://127.0.0.1:{}/downloads.html", port),
        "viber" => format!("http://127.0.0.1:{}/viber_host.html", port),
        "ai" => format!("http://127.0.0.1:{}/ai_assistant.html", port),
        _ => app.url.clone(),
    };

    let mut builder = WebViewBuilder::with_web_context(web_context)
        .with_bounds(rect)
        .with_visible(true)
        .with_user_agent(EDGE_UA)
        .with_url(&target_url)
        .with_download_started_handler(|_url, path| {
            let file_name = path.file_name().unwrap_or_default().to_owned();
            *path = downloads_dir().join(file_name);
            true
        })
        .with_download_completed_handler(move |_url, path, success| {
            if success {
                if let Some(p) = path {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
                    let _ = dl_proxy.send_event(UserEvent::FileDownloaded { name, path: p.to_string_lossy().to_string() });
                }
            }
        });

    if app.kind == "dsp" {
        builder = builder.with_ipc_handler(move |req| { let _ = brf_ipc_proxy.send_event(UserEvent::IpcBrf(req.body().clone())); });
    } else if app.kind == "downloads" {
        builder = builder.with_ipc_handler(move |req| { let _ = downloads_ipc_proxy.send_event(UserEvent::IpcDownloads(req.body().clone())); });
    } else if app.kind == "ai" {
        builder = builder.with_ipc_handler(move |req| { let _ = ai_ipc_proxy.send_event(UserEvent::IpcAi(req.body().clone())); });
    } else if app.kind == "viber" {
        builder = builder.with_ipc_handler(move |req| { let _ = viber_ipc_proxy.send_event(UserEvent::IpcViberHost(req.body().clone())); });
    } else if matches!(app.id.as_str(), "outlook" | "teams") {
        let watcher = unread_watcher_js(&app.id);
        builder = builder.with_initialization_script(&watcher).with_ipc_handler(move |req| { let _ = notify_proxy.send_event(UserEvent::IpcNotify(req.body().clone())); });
    }

    builder.build_as_child(window).ok()
}

fn sync_sidebar(sidebar_wv: &WebView, apps: &[AppItem], active_id: &str, tabs: &HashMap<String, WebView>, unread: &HashMap<String, u32>, collapsed: bool, brf_visible: bool, session: &SessionData, viber_attached: bool) {
    let mut loaded: Vec<String> = tabs.keys().cloned().collect();
    if viber_attached && !loaded.iter().any(|k| k == "viber") { loaded.push("viber".into()); }
    let dname = if session.display_name.is_empty() { session.username.as_str() } else { session.display_name.as_str() };
    let state = SidebarState { apps, active: active_id, loaded, unread, collapsed, brf_visible, username: &session.username, display_name: dname, role: &session.role };
    if let Ok(json) = serde_json::to_string(&state) {
        if let Ok(escaped) = serde_json::to_string(&json) {
            let _ = sidebar_wv.evaluate_script(&format!("window.__updateSidebar && window.__updateSidebar({});", escaped));
        }
    }
}

fn sync_downloads_ui(tabs: &HashMap<String, WebView>, files: &[DownloadedFile]) {
    if let Some(wv) = tabs.get("downloads") {
        if let Ok(json) = serde_json::to_string(files) {
            if let Ok(escaped) = serde_json::to_string(&json) {
                let _ = wv.evaluate_script(&format!("window.__setDownloads && window.__setDownloads({});", escaped));
            }
        }
    }
}

fn show_toast(toast_win: &tao::window::Window, toast_wv: &WebView, payload: serde_json::Value) {
    if let Ok(json) = serde_json::to_string(&payload) {
        if let Ok(escaped) = serde_json::to_string(&json) {
            let _ = toast_wv.evaluate_script(&format!("window.__showToast && window.__showToast({});", escaped));
            toast_win.set_visible(true);
        }
    }
}

fn try_attach_viber(
    window: &tao::window::Window,
    collapsed: bool,
    viber_hwnd: &mut isize,
    viber_orig_style: &mut isize,
) -> bool {
    #[cfg(target_os = "windows")]
    {
        let host_hwnd = window.hwnd();
        if *viber_hwnd != 0 && win_embed::is_valid(*viber_hwnd) {
            let (x, y, w, h) = content_dims(window, collapsed);
            win_embed::set_child_bounds(*viber_hwnd, x, y, w, h);
            win_embed::set_child_visible(*viber_hwnd, true);
            return true;
        }
        if let Some(hwnd) = win_embed::find_viber_window(host_hwnd) {
            let (x, y, w, h) = content_dims(window, collapsed);
            *viber_orig_style = win_embed::attach_child(hwnd, host_hwnd, x, y, w, h);
            *viber_hwnd = hwnd;
            return true;
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    { let _ = (window, collapsed, viber_hwnd, viber_orig_style); false }
}

fn hide_viber(viber_hwnd: isize) {
    #[cfg(target_os = "windows")]
    if viber_hwnd != 0 { win_embed::set_child_visible(viber_hwnd, false); }
    #[cfg(not(target_os = "windows"))]
    let _ = viber_hwnd;
}

#[allow(clippy::too_many_arguments)]
fn switch_tab(
    window: &tao::window::Window,
    web_context: &mut WebContext,
    port: u16,
    tabs: &mut HashMap<String, WebView>,
    apps: &[AppItem],
    active_item_id: &mut String,
    active_wv_key: &mut String,
    unread: &mut HashMap<String, u32>,
    collapsed: bool,
    brf_visible: bool,
    target_item_id: &str,
    session: &SessionData,
    sidebar_wv: &WebView,
    notify_proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
    dl_proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
    downloads_ipc_proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
    viber_ipc_proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
    ai_ipc_proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
    brf_ipc_proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
    downloads: &[DownloadedFile],
    viber_hwnd: &mut isize,
    viber_orig_style: &mut isize,
) {
    if let Some(app) = apps.iter().find(|a| a.id == target_item_id) {
        let key = tab_webview_key(app);
        if *active_wv_key != key {
            if let Some(old_wv) = tabs.get(active_wv_key) { let _ = old_wv.set_visible(false); }
        }
        if app.kind == "viber" {
            let attached = try_attach_viber(window, collapsed, viber_hwnd, viber_orig_style);
            if attached {
                if let Some(vh) = tabs.get("viber") { let _ = vh.set_visible(false); }
            } else {
                if !tabs.contains_key("viber") {
                    if let Some(wv) = create_tab_webview(window, web_context, port, app, session, collapsed, notify_proxy.clone(), dl_proxy.clone(), downloads_ipc_proxy.clone(), viber_ipc_proxy.clone(), ai_ipc_proxy.clone(), brf_ipc_proxy.clone()) {
                        tabs.insert("viber".into(), wv);
                    }
                }
                if let Some(vh) = tabs.get("viber") {
                    let _ = vh.set_bounds(content_rect(window, collapsed));
                    let _ = vh.set_visible(true);
                }
            }
        } else {
            hide_viber(*viber_hwnd);
            if !tabs.contains_key(&key) {
                if let Some(wv) = create_tab_webview(window, web_context, port, app, session, collapsed, notify_proxy.clone(), dl_proxy.clone(), downloads_ipc_proxy.clone(), viber_ipc_proxy.clone(), ai_ipc_proxy.clone(), brf_ipc_proxy.clone()) {
                    tabs.insert(key.clone(), wv);
                }
            }
            if let Some(new_wv) = tabs.get(&key) {
                let _ = new_wv.set_bounds(content_rect(window, collapsed));
                let _ = new_wv.set_visible(true);
                if app.kind == "dsp" {
                    if let Some(ref page) = app.dsp_page {
                        let _ = new_wv.evaluate_script(&format!("window.__workhubOpenPage && window.__workhubOpenPage('{}');", page));
                    }
                } else if app.kind == "downloads" {
                    sync_downloads_ui(tabs, downloads);
                }
            }
        }
        unread.remove(&app.id);
        *active_item_id = target_item_id.to_string();
        *active_wv_key = key;
        sync_sidebar(sidebar_wv, apps, active_item_id, tabs, unread, collapsed, brf_visible, session, *viber_hwnd != 0);
    }
}

fn main() {
    let port = start_local_server();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy_login = event_loop.create_proxy();
    let proxy_sidebar = event_loop.create_proxy();
    let proxy_toast = event_loop.create_proxy();
    let proxy_notify = event_loop.create_proxy();
    let proxy_dl = event_loop.create_proxy();
    let proxy_dl_ipc = event_loop.create_proxy();
    let proxy_viber_ipc = event_loop.create_proxy();
    let proxy_ai_ipc = event_loop.create_proxy();
    let proxy_brf_ipc = event_loop.create_proxy();
    let proxy_brf_pill = event_loop.create_proxy();
    let proxy_poll = event_loop.create_proxy();

    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(4));
        if proxy_poll.send_event(UserEvent::PollViber).is_err() { break; }
    });

    let icon = Icon::from_rgba(APP_ICON_RGBA.to_vec(), 64, 64).ok();
    let window = WindowBuilder::new()
        .with_title("SUN PhuQuoc Airways · WorkHub v15")
        .with_window_icon(icon)
        .with_inner_size(tao::dpi::LogicalSize::new(1400.0, 860.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(980.0, 620.0))
        .build(&event_loop)
        .expect("Failed to create window");

    let profile_dir = data_dir().join("webview_profile");
    let _ = fs::create_dir_all(&profile_dir);
    let mut web_context = WebContext::new(Some(profile_dir));

    let mut current_session: Option<SessionData> = load_saved_session();
    let mut apps = load_all_apps(current_session.as_ref().map(|s| s.role.as_str()).unwrap_or("admin"));
    let mut active_item_id = String::from("dsp_filter");
    let mut active_wv_key = String::from("dsp");
    let mut unread: HashMap<String, u32> = HashMap::new();
    let mut downloads: Vec<DownloadedFile> = Vec::new();
    let mut collapsed = false;
    let mut brf_visible = true;
    let mut ui_theme = String::from("dark");
    let mut brf_corner = load_brf_corner();
    let mut tabs: HashMap<String, WebView> = HashMap::new();
    let mut viber_hwnd: isize = 0;
    let mut viber_orig_style: isize = 0;

    let login_wv = WebViewBuilder::with_web_context(&mut web_context)
        .with_bounds(full_rect(&window))
        .with_visible(current_session.is_none())
        .with_url(&format!("http://127.0.0.1:{}/login.html", port))
        .with_ipc_handler(move |req| { let _ = proxy_login.send_event(UserEvent::IpcLogin(req.body().clone())); })
        .build_as_child(&window)
        .expect("Failed to create login WebView");

    let sidebar_wv = WebViewBuilder::with_web_context(&mut web_context)
        .with_bounds(sidebar_rect(&window, collapsed))
        .with_visible(current_session.is_some())
        .with_url(&format!("http://127.0.0.1:{}/sidebar.html", port))
        .with_ipc_handler(move |req| { let _ = proxy_sidebar.send_event(UserEvent::IpcSidebar(req.body().clone())); })
        .build_as_child(&window)
        .expect("Failed to create sidebar WebView");

    // Dedicated borderless always-on-top popup window:
    // NEVER hidden behind child WebView2 tabs or embedded Viber.exe!
    let toast_win = WindowBuilder::new()
        .with_title("WorkHub Notification")
        .with_decorations(false)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_visible(false)
        .with_inner_size(tao::dpi::LogicalSize::new(TOAST_W, TOAST_H))
        .build(&event_loop)
        .expect("Failed to create toast window");

    if let Some(mon) = window.current_monitor().or_else(|| toast_win.primary_monitor()) {
        let mpos = mon.position();
        let msz = mon.size();
        let scale = mon.scale_factor();
        let tw = (TOAST_W * scale).round() as i32;
        let th = (TOAST_H * scale).round() as i32;
        let pad = (22.0 * scale).round() as i32;
        toast_win.set_outer_position(PhysicalPosition::new(
            mpos.x + msz.width as i32 - tw - pad,
            mpos.y + msz.height as i32 - th - pad - (48.0 * scale).round() as i32,
        ));
    }

    let toast_wv = WebViewBuilder::with_web_context(&mut web_context)
        .with_visible(true)
        .with_url(&format!("http://127.0.0.1:{}/toast.html", port))
        .with_ipc_handler(move |req| { let _ = proxy_toast.send_event(UserEvent::IpcToast(req.body().clone())); })
        .build(&toast_win)
        .expect("Failed to create toast WebView");

    // Floating always-on-top BRF countdown pill window (stays pinned over all tabs!)
    let brf_win = WindowBuilder::new()
        .with_title("WorkHub BRF Countdown")
        .with_decorations(false)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_visible(current_session.is_some())
        .with_inner_size(tao::dpi::LogicalSize::new(BRF_W, BRF_H))
        .build(&event_loop)
        .expect("Failed to create BRF pill window");

    place_brf_at_corner(&window, &brf_win, collapsed, &brf_corner, false);

    let brf_wv = WebViewBuilder::with_web_context(&mut web_context)
        .with_visible(true)
        .with_url(&format!("http://127.0.0.1:{}/brf_pill.html", port))
        .with_ipc_handler(move |req| { let _ = proxy_brf_pill.send_event(UserEvent::IpcBrfPill(req.body().clone())); })
        .build(&brf_win)
        .expect("Failed to create BRF pill WebView");

    let mut last_brf_json = String::new();

    if let Some(ref s) = current_session {
        switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, brf_visible, "dsp_filter", s, &sidebar_wv, &proxy_notify, &proxy_dl, &proxy_dl_ipc, &proxy_viber_ipc, &proxy_ai_ipc, &proxy_brf_ipc, &downloads, &mut viber_hwnd, &mut viber_orig_style);
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { window_id, event, .. } => {
                if window_id == toast_win.id() { return; }
                if window_id == brf_win.id() { return; }
                match event {
                WindowEvent::CloseRequested => {
                    #[cfg(target_os = "windows")]
                    if viber_hwnd != 0 { win_embed::detach_child(viber_hwnd, viber_orig_style); }
                    *control_flow = ControlFlow::Exit;
                }
                WindowEvent::Moved(_) => {
                    if brf_visible && current_session.is_some() {
                        place_brf_at_corner(&window, &brf_win, collapsed, &brf_corner, false);
                    }
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    if brf_visible && current_session.is_some() {
                        place_brf_at_corner(&window, &brf_win, collapsed, &brf_corner, false);
                    }
                    if current_session.is_none() {
                        let _ = login_wv.set_bounds(full_rect(&window));
                    } else {
                        let _ = sidebar_wv.set_bounds(sidebar_rect(&window, collapsed));
                        if active_item_id == "viber" && viber_hwnd != 0 {
                            #[cfg(target_os = "windows")]
                            {
                                let (x, y, w, h) = content_dims(&window, collapsed);
                                win_embed::set_child_bounds(viber_hwnd, x, y, w, h);
                            }
                        } else if let Some(wv) = tabs.get(&active_wv_key) {
                            let _ = wv.set_bounds(content_rect(&window, collapsed));
                        }
                                            }
                }
                _ => {}
            } },
            Event::UserEvent(UserEvent::PollViber) => {
                #[cfg(target_os = "windows")]
                if let Some(ref session) = current_session {
                    if viber_hwnd != 0 && win_embed::is_valid(viber_hwnd) && active_item_id != "viber" {
                        let title = win_embed::window_title(viber_hwnd);
                        let count = parse_title_count(&title);
                        let prev = *unread.get("viber").unwrap_or(&0);
                        if count != prev {
                            if count > 0 { unread.insert("viber".into(), count); } else { unread.remove("viber"); }
                            sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, true);
                            if count > prev {
                                show_toast(&toast_win, &toast_wv, serde_json::json!({
                                    "icon": "V", "bg": "#7360F2",
                                    "title": format!("Viber · Tin nhắn mới ({})", count),
                                    "msg": title, "hint": "Bấm để mở ngay",
                                    "action": { "cmd": "open", "id": "viber" }
                                }));
                            }
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcAi(body)) => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "ready" => {
                            if let Ok(raw) = fs::read_to_string(ai_kb_path()) {
                                if let Some(wv) = tabs.get("ai") {
                                    if let Ok(esc) = serde_json::to_string(&raw) {
                                        let _ = wv.evaluate_script(&format!("window.__loadKB && window.__loadKB({});", esc));
                                    }
                                }
                            }
                        }
                        "save_kb" => {
                            if let Some(data) = v.get("data").and_then(|x| x.as_str()) {
                                let _ = fs::write(ai_kb_path(), data);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcViberHost(body)) => {
                let Some(ref session) = current_session.clone() else { return; };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "launch_viber" => {
                            open_external("viber://");
                            if let Some(vh) = tabs.get("viber") {
                                let _ = vh.evaluate_script("window.__viberStatus && window.__viberStatus('Đã gửi lệnh mở Viber Desktop. Chờ cửa sổ hiện lên rồi bấm Nhúng ngay.');");
                            }
                        }
                        "embed_viber" => {
                            if try_attach_viber(&window, collapsed, &mut viber_hwnd, &mut viber_orig_style) {
                                if let Some(vh) = tabs.get("viber") { let _ = vh.set_visible(false); }
                                sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, true);
                            } else if let Some(vh) = tabs.get("viber") {
                                let _ = vh.evaluate_script("window.__viberStatus && window.__viberStatus('Chưa tìm thấy cửa sổ Viber đang mở. Hãy bật Viber trước.');");
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcLogin(body)) => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    if v.get("cmd").and_then(|c| c.as_str()) == Some("login") {
                        let u = v.get("username").and_then(|x| x.as_str()).unwrap_or("");
                        let p = v.get("password").and_then(|x| x.as_str()).unwrap_or("");
                        let rem = v.get("remember").and_then(|x| x.as_bool()).unwrap_or(false);
                        if let Some(session) = authenticate(u, p) {
                            if rem { save_session(&session); } else { clear_session(); }
                            apps = load_all_apps(&session.role);
                            current_session = Some(session.clone());
                            tabs.clear(); unread.clear();
                            let _ = login_wv.set_visible(false);
                            let _ = sidebar_wv.set_bounds(sidebar_rect(&window, collapsed));
                            let _ = sidebar_wv.set_visible(true);
                            if brf_visible { place_brf_at_corner(&window, &brf_win, collapsed, &brf_corner, false); }
                            brf_win.set_visible(brf_visible);
                            switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, brf_visible, "dsp_filter", &session, &sidebar_wv, &proxy_notify, &proxy_dl, &proxy_dl_ipc, &proxy_viber_ipc, &proxy_ai_ipc, &proxy_brf_ipc, &downloads, &mut viber_hwnd, &mut viber_orig_style);
                        } else {
                            let _ = login_wv.evaluate_script("window.__showLoginError('Sai tài khoản hoặc mật khẩu. Dùng thanhtai/ducloc/thanhnghia/tanphuoc (MK: 123) hoặc admin/admin.');");
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::FileDownloaded { name, path }) => {
                downloads.insert(0, DownloadedFile { name: name.clone(), path: path.clone() });
                sync_downloads_ui(&tabs, &downloads);
                let inline = is_inline_viewable(&name);
                show_toast(&toast_win, &toast_wv, serde_json::json!({
                    "icon": "↓", "bg": "#2E7D32", "title": "Đã tải xong tệp", "msg": name,
                    "hint": if inline { "Bấm để mở xem trực tiếp trong app" } else { "Bấm để mở bằng phần mềm máy" },
                    "action": { "cmd": if inline { "view_file" } else { "open_external" }, "path": path }
                }));
            }
            Event::UserEvent(UserEvent::IpcDownloads(body)) => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "ready" => sync_downloads_ui(&tabs, &downloads),
                        "open_folder" => open_external(&downloads_dir().to_string_lossy()),
                        "view_file" => {
                            if let Some(p) = v.get("path").and_then(|x| x.as_str()) {
                                hide_viber(viber_hwnd);
                                if let Some(old_wv) = tabs.get(&active_wv_key) { let _ = old_wv.set_visible(false); }
                                tabs.remove("file_viewer");
                                if let Ok(wv) = WebViewBuilder::with_web_context(&mut web_context)
                                    .with_bounds(content_rect(&window, collapsed))
                                    .with_visible(true)
                                    .with_url(&path_to_file_url(p))
                                    .build_as_child(&window)
                                {
                                    tabs.insert("file_viewer".into(), wv);
                                    active_wv_key = "file_viewer".into();
                                }
                            }
                        }
                        "open_external" => { if let Some(p) = v.get("path").and_then(|x| x.as_str()) { open_external(p); } }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcNotify(body)) => {
                let Some(ref session) = current_session.clone() else { return; };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    if v.get("cmd").and_then(|c| c.as_str()) == Some("notif_popup") {
                        let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
                        let n_title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
                        let n_body = v.get("body").and_then(|x| x.as_str()).unwrap_or("");
                        if id != active_item_id {
                            let entry = unread.entry(id.to_string()).or_insert(0);
                            *entry += 1;
                            let count = *entry;
                            sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, viber_hwnd != 0);
                            let (icon, label, bg) = match id {
                                "outlook" => ("M", "Outlook Mail", "#0F6CBD"),
                                "teams" => ("T", "Microsoft Teams", "#5B5FC7"),
                                _ => ("!", "Thông báo mới", "#E30613"),
                            };
                            let display_msg = if !n_body.is_empty() {
                                format!("{}: {}", n_title, n_body)
                            } else {
                                n_title.to_string()
                            };
                            show_toast(&toast_win, &toast_wv, serde_json::json!({
                                "icon": icon, "bg": bg,
                                "title": format!("{} ({})", label, count),
                                "msg": display_msg,
                                "hint": "Bấm để mở ngay",
                                "action": { "cmd": "open", "id": id }
                            }));
                        }
                    } else if v.get("cmd").and_then(|c| c.as_str()) == Some("unread") {
                        let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
                        let count = v.get("count").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                        let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
                        let prev = *unread.get(id).unwrap_or(&0);
                        if count > 0 { unread.insert(id.to_string(), count); } else { unread.remove(id); }
                        sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, viber_hwnd != 0);
                        if id != active_item_id && count > prev {
                                let (icon, label, bg) = match id {
                                    "outlook" => ("M", "Outlook Mail · Thư mới", "#0F6CBD"),
                                    "teams" => ("T", "Microsoft Teams · Tin mới", "#5B5FC7"),
                                    _ => ("!", "Thông báo mới", "#E30613"),
                                };
                                show_toast(&toast_win, &toast_wv, serde_json::json!({
                                    "icon": icon, "bg": bg, "title": format!("{} ({})", label, count),
                                    "msg": title, "hint": "Bấm để mở ngay", "action": { "cmd": "open", "id": id }
                                }));
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcBrf(body)) => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    if v.get("cmd").and_then(|c| c.as_str()) == Some("brf_update") {
                        last_brf_json = body.clone();
                        if let Ok(escaped) = serde_json::to_string(&body) {
                            let _ = brf_wv.evaluate_script(&format!("window.__setBrf && window.__setBrf({});", escaped));
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcBrfPill(body)) => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "ready" => {
                            let _ = brf_wv.evaluate_script(&format!("window.__setBrfTheme && window.__setBrfTheme('{}');", ui_theme));
                            if !last_brf_json.is_empty() {
                                if let Ok(escaped) = serde_json::to_string(&last_brf_json) {
                                    let _ = brf_wv.evaluate_script(&format!("window.__setBrf && window.__setBrf({});", escaped));
                                }
                            }
                        }
                        "drag" => {
                            let _ = brf_win.drag_window();
                            brf_corner = snap_brf_nearest(&window, &brf_win, collapsed);
                        }
                        "hide" => {
                            brf_visible = false;
                            brf_win.set_visible(false);
                            if let Some(ref session) = current_session.clone() {
                                sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, viber_hwnd != 0);
                            }
                        }
                        "open_filter" => {
                            if let Some(ref session) = current_session.clone() {
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, brf_visible, "dsp_filter", session, &sidebar_wv, &proxy_notify, &proxy_dl, &proxy_dl_ipc, &proxy_viber_ipc, &proxy_ai_ipc, &proxy_brf_ipc, &downloads, &mut viber_hwnd, &mut viber_orig_style);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcToast(body)) => {
                let Some(ref session) = current_session.clone() else { return; };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "dismiss" => { toast_win.set_visible(false); }
                        "open" => {
                            toast_win.set_visible(false);
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, brf_visible, id, session, &sidebar_wv, &proxy_notify, &proxy_dl, &proxy_dl_ipc, &proxy_viber_ipc, &proxy_ai_ipc, &proxy_brf_ipc, &downloads, &mut viber_hwnd, &mut viber_orig_style);
                            }
                        }
                        "view_file" => {
                            toast_win.set_visible(false);
                            if let Some(p) = v.get("path").and_then(|x| x.as_str()) {
                                hide_viber(viber_hwnd);
                                if let Some(old_wv) = tabs.get(&active_wv_key) { let _ = old_wv.set_visible(false); }
                                tabs.remove("file_viewer");
                                if let Ok(wv) = WebViewBuilder::with_web_context(&mut web_context)
                                    .with_bounds(content_rect(&window, collapsed))
                                    .with_visible(true)
                                    .with_url(&path_to_file_url(p))
                                    .build_as_child(&window)
                                {
                                    tabs.insert("file_viewer".into(), wv);
                                    active_wv_key = "file_viewer".into();
                                }
                            }
                        }
                        "open_external" => {
                            toast_win.set_visible(false);
                            if let Some(p) = v.get("path").and_then(|x| x.as_str()) { open_external(p); }
                        }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcSidebar(body)) => {
                let Some(ref session) = current_session.clone() else { return; };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "ready" => sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, viber_hwnd != 0),
                        "set_theme" => {
                            let t = v.get("theme").and_then(|x| x.as_str()).unwrap_or("dark");
                            ui_theme = if t == "light" { "light".into() } else { "dark".into() };
                            let _ = brf_wv.evaluate_script(&format!("window.__setBrfTheme && window.__setBrfTheme('{}');", ui_theme));
                        }
                        "toggle_brf" => {
                            brf_visible = !brf_visible;
                            if brf_visible { place_brf_at_corner(&window, &brf_win, collapsed, &brf_corner, false); }
                            brf_win.set_visible(brf_visible);
                            sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, viber_hwnd != 0);
                        }
                        "toggle_sidebar" => {
                            collapsed = !collapsed;
                            let _ = sidebar_wv.set_bounds(sidebar_rect(&window, collapsed));
                            if active_item_id == "viber" && viber_hwnd != 0 {
                                #[cfg(target_os = "windows")]
                                {
                                    let (x, y, w, h) = content_dims(&window, collapsed);
                                    win_embed::set_child_bounds(viber_hwnd, x, y, w, h);
                                }
                            } else if let Some(wv) = tabs.get(&active_wv_key) {
                                let _ = wv.set_bounds(content_rect(&window, collapsed));
                            }
                            if brf_visible { place_brf_at_corner(&window, &brf_win, collapsed, &brf_corner, false); }
                            sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, viber_hwnd != 0);
                        }
                        "switch" => {
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, brf_visible, id, session, &sidebar_wv, &proxy_notify, &proxy_dl, &proxy_dl_ipc, &proxy_viber_ipc, &proxy_ai_ipc, &proxy_brf_ipc, &downloads, &mut viber_hwnd, &mut viber_orig_style);
                            }
                        }
                        "back" => { if let Some(wv) = tabs.get(&active_wv_key) { let _ = wv.evaluate_script("history.back()"); } }
                        "forward" => { if let Some(wv) = tabs.get(&active_wv_key) { let _ = wv.evaluate_script("history.forward()"); } }
                        "reload" => { if let Some(wv) = tabs.get(&active_wv_key) { let _ = wv.evaluate_script("location.reload()"); } }
                        "add_app" => {
                            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").trim();
                            let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").trim();
                            if !name.is_empty() && !url.is_empty() {
                                let id = format!("custom_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
                                apps.push(AppItem {
                                    id: id.clone(), name: name.to_string(),
                                    subtitle: url.replace("https://", "").replace("http://", ""),
                                    color: "#2E3440".into(), group: "custom".into(), url: url.to_string(),
                                    kind: "url".into(), dsp_page: None, removable: true,
                                });
                                save_custom_apps(&apps);
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, brf_visible, &id, session, &sidebar_wv, &proxy_notify, &proxy_dl, &proxy_dl_ipc, &proxy_viber_ipc, &proxy_ai_ipc, &proxy_brf_ipc, &downloads, &mut viber_hwnd, &mut viber_orig_style);
                            }
                        }
                        "remove_app" => {
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                apps.retain(|a| a.id != id || !a.removable);
                                tabs.remove(id);
                                save_custom_apps(&apps);
                                if active_item_id == id {
                                    switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, brf_visible, "dsp_filter", session, &sidebar_wv, &proxy_notify, &proxy_dl, &proxy_dl_ipc, &proxy_viber_ipc, &proxy_ai_ipc, &proxy_brf_ipc, &downloads, &mut viber_hwnd, &mut viber_orig_style);
                                } else {
                                    sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, brf_visible, session, viber_hwnd != 0);
                                }
                            }
                        }
                        "logout" => {
                            hide_viber(viber_hwnd);
                            clear_session();
                            current_session = None;
                            tabs.clear(); unread.clear();
                            toast_win.set_visible(false);
                            brf_win.set_visible(false);
                            let _ = sidebar_wv.set_visible(false);
                            let _ = login_wv.set_bounds(full_rect(&window));
                            let _ = login_wv.set_visible(true);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    });
}
