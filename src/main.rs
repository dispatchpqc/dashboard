#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

const SIDEBAR_OPEN_W: f64 = 248.0;
const SIDEBAR_CLOSED_W: f64 = 68.0;
/// Cổng cố định để localStorage của các trang nội bộ (giao diện, lịch sử in…) không bị mất sau mỗi lần mở app.
const LOCAL_PORT: u16 = 47613;
const EDGE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

const DSP_ASST_HTML: &str = include_str!("dsp_asst.html");
const WINDY_HTML: &str = include_str!("windy.html");
const AI_HTML: &str = include_str!("ai_assistant.html");
const THEME_CSS: &str = include_str!("theme.css");
const FLIGHT_JS: &str = include_str!("flight_status.js");
const SCHEDULE_HTML: &str = include_str!("schedule/schedule.html");
const SCHEDULE_CONFIG_JS: &str = include_str!("schedule/config.js");
const EXCELJS: &str = include_str!("schedule/exceljs.min.js");
const WATCHER_JS: &str = include_str!("unread_watcher.js");

#[cfg(target_os = "windows")]
mod win_notify;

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
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(process: isize, flags: u32, name: *mut u16, size: *mut u32) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    fn is_viber_process(pid: u32) -> bool {
        unsafe {
            let process = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
            if process == 0 {
                return false;
            }
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(process);
            ok != 0 && String::from_utf16_lossy(&buf[..len as usize]).to_lowercase().ends_with("\\viber.exe")
        }
    }

    struct ViberCtx {
        title: Option<String>,
    }

    extern "system" fn viber_title_cb(hwnd: isize, lparam: isize) -> i32 {
        let ctx = unsafe { &mut *(lparam as *mut ViberCtx) };
        let title = window_title(hwnd);
        let low = title.to_lowercase();
        // Chỉ hỏi tiến trình cho các cửa sổ có tên liên quan tới Viber.
        if !low.contains("viber") {
            return 1;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if !is_viber_process(pid) {
            return 1;
        }
        let has_count = super::parse_title_count(&title) > 0;
        if has_count || ctx.title.is_none() {
            ctx.title = Some(title);
        }
        if has_count { 0 } else { 1 }
    }

    /// Tiêu đề cửa sổ chính của Viber Desktop, kể cả khi đang ẩn.
    pub fn viber_process_title() -> Option<String> {
        let mut ctx = ViberCtx { title: None };
        unsafe {
            EnumWindows(viber_title_cb, (&mut ctx as *mut ViberCtx) as isize);
        }
        ctx.title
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
    kind: String, // "dsp" | "windy" | "downloads" | "viber" | "ai" | "url"
    dsp_page: Option<String>,
    removable: bool,
}

#[derive(Debug, Clone)]
struct BrfTarget {
    ofp: String,
    gd: String,
    flight: String,
    route: String,
    time: String,
    target_ms: i64,
}

struct AppState {
    port: u16,
    web_context: Rc<RefCell<WebContext>>,
    pending_url: HashMap<String, String>,
    current_session: Option<SessionData>,
    apps: Vec<AppItem>,
    active_item_id: String,
    active_wv_key: String,
    unread: HashMap<String, u32>,
    downloads: Vec<DownloadedFile>,
    crew_import_id: u64,
    collapsed: bool,
    light_mode: bool,
    tabs: HashMap<String, WebView>,
    viber_hwnd: isize,
    viber_orig_style: isize,
    notified: HashMap<String, (i64, String)>,
    brf_target: Option<BrfTarget>,
    toast_action_app: Option<String>,
    toast_action_file: Option<(String, bool)>, // (path, is_inline)
    toast_hide_at_ms: i64,
    last_bounds: (i32, i32, i32, i32),
    last_wv_hidden_for_overlay: bool,
}

/// Lệnh con không làm chớp cửa sổ console.
fn quiet_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Only allow a callsign or registration on the fixed ADS-B host.
fn fetch_live(query: &str) -> Option<Vec<u8>> {
    let (kind, id) = match query.strip_prefix("reg/") {
        Some(reg) => ("reg", reg),
        None => ("callsign", query),
    };
    if !(3..=10).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let url = format!("https://api.adsb.lol/v2/{}/{}", kind, id);
    let out = quiet_command("curl").args(["-s", "-f", "-m", "8", &url]).output().ok()?;
    out.status.success().then_some(out.stdout)
}

fn festival_script() -> &'static [u8] {
    static SCRIPT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SCRIPT.get_or_init(|| include_str!("festival.js").replace("__WORKHUB_DATES__", include_str!("../ui/seasons/seasons.json"))).as_bytes()
}

fn start_local_server() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", LOCAL_PORT))
        .or_else(|_| TcpListener::bind("127.0.0.1:0"))
        .expect("Failed to bind local server");
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(LOCAL_PORT);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut stream = stream;
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let mut buf = [0u8; 8192];
                let Ok(n) = stream.read(&mut buf) else { return; };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/");
                const HTML: &str = "text/html; charset=utf-8";
                let live;
                let (status, mime, body): (&str, &str, &[u8]) = match path {
                    "/dsp_asst.html" | "/" => ("200 OK", HTML, DSP_ASST_HTML.as_bytes()),
                    "/windy.html" => ("200 OK", HTML, WINDY_HTML.as_bytes()),
                    "/ai_assistant.html" => ("200 OK", HTML, AI_HTML.as_bytes()),
                    "/vendor/eng.traineddata.gz" => ("200 OK", "application/octet-stream", include_bytes!("vendor/eng.traineddata.gz")),
                    "/vendor/html2canvas.min.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/html2canvas.min.js")),
                    "/vendor/images/layers-2x.png" => ("200 OK", "image/png", include_bytes!("vendor/images/layers-2x.png")),
                    "/vendor/images/layers.png" => ("200 OK", "image/png", include_bytes!("vendor/images/layers.png")),
                    "/vendor/images/marker-icon-2x.png" => ("200 OK", "image/png", include_bytes!("vendor/images/marker-icon-2x.png")),
                    "/vendor/images/marker-icon.png" => ("200 OK", "image/png", include_bytes!("vendor/images/marker-icon.png")),
                    "/vendor/images/marker-shadow.png" => ("200 OK", "image/png", include_bytes!("vendor/images/marker-shadow.png")),
                    "/vendor/leaflet.css" => ("200 OK", "text/css", include_bytes!("vendor/leaflet.css")),
                    "/vendor/leaflet.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/leaflet.js")),
                    "/vendor/pdf-lib.min.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/pdf-lib.min.js")),
                    "/vendor/pdf.min.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/pdf.min.js")),
                    "/vendor/pdf.worker.min.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/pdf.worker.min.js")),
                    "/vendor/tesseract-core.wasm.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/tesseract-core.wasm.js")),
                    "/vendor/tesseract.min.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/tesseract.min.js")),
                    "/vendor/worker.min.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/worker.min.js")),
                    "/vendor/xlsx.full.min.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("vendor/xlsx.full.min.js")),
                    "/scene-balloon.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-balloon.png")),
                    "/scene-book.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-book.png")),
                    "/scene-culture.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-culture.png")),
                    "/scene-fireworks.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-fireworks.png")),
                    "/scene-flag.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-flag.png")),
                    "/scene-labour.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-labour.png")),
                    "/scene-lotus.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-lotus.png")),
                    "/scene-moon.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-moon.png")),
                    "/scene-national.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-national.png")),
                    "/scene-pink.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-pink.png")),
                    "/scene-rose.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-rose.png")),
                    "/scene-snow.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-snow.png")),
                    "/scene-temple.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-temple.png")),
                    "/scene-tet.png" => ("200 OK", "image/png", include_bytes!("../ui/seasons/scene-tet.png")),
                    "/festival.css" => ("200 OK", "text/css; charset=utf-8", include_bytes!("festival.css")),
                    "/festival.js" => ("200 OK", "text/javascript; charset=utf-8", festival_script()),
                    "/theme.css" => ("200 OK", "text/css; charset=utf-8", THEME_CSS.as_bytes()),
                    "/schedule.html" => ("200 OK", HTML, SCHEDULE_HTML.as_bytes()),
                    "/qrcode.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("schedule/qrcode.js")),
                    "/config.js" => ("200 OK", "text/javascript; charset=utf-8", SCHEDULE_CONFIG_JS.as_bytes()),
                    "/exceljs.min.js" => ("200 OK", "text/javascript; charset=utf-8", EXCELJS.as_bytes()),
                    "/crew_time.js" => ("200 OK", "text/javascript; charset=utf-8", include_bytes!("crew_time.js")),
                    "/flight_status.js" => ("200 OK", "text/javascript; charset=utf-8", FLIGHT_JS.as_bytes()),
                    p if p.starts_with("/api/live/") => match fetch_live(&p["/api/live/".len()..]) {
                        Some(data) => {
                            live = data;
                            ("200 OK", "application/json", &live[..])
                        }
                        None => ("502 Bad Gateway", "application/json", b"{}"),
                    },
                    _ => ("404 Not Found", HTML, b"Not Found"),
                };
                let header = format!(
                    "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
                    status, mime, body.len()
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
fn theme_path() -> PathBuf { data_dir().join("ui_theme.txt") }

fn load_saved_session() -> Option<SessionData> {
    fs::read_to_string(session_path()).ok().and_then(|s| serde_json::from_str(&s).ok())
}
fn save_session(s: &SessionData) {
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = fs::write(session_path(), json);
    }
}
fn clear_session() {
    let _ = fs::remove_file(session_path());
}
fn load_theme_light() -> bool {
    fs::read_to_string(theme_path())
        .map(|s| s.trim() == "light")
        .unwrap_or(false)
}
fn save_theme_light(light: bool) {
    let _ = fs::write(theme_path(), if light { "light" } else { "dark" });
}

fn authenticate(u: &str, p: &str) -> Option<SessionData> {
    match (u.trim().to_lowercase().as_str(), p) {
        ("admin", "admin") => Some(SessionData {
            username: "admin".into(),
            display_name: "Admin".into(),
            role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("admin1", "admin1") => Some(SessionData {
            username: "admin1".into(),
            display_name: "Admin1".into(),
            role: "admin1".into(),
            permissions: vec!["filter".into()],
        }),
        ("thanhtai", "123") => Some(SessionData {
            username: "thanhtai".into(),
            display_name: "Thành Tài".into(),
            role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("ducloc", "123") => Some(SessionData {
            username: "ducloc".into(),
            display_name: "Đức Lộc".into(),
            role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("thanhnghia", "123") => Some(SessionData {
            username: "thanhnghia".into(),
            display_name: "Thành Nghĩa".into(),
            role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("tanphuoc", "123") => Some(SessionData {
            username: "tanphuoc".into(),
            display_name: "Tấn Phước".into(),
            role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        _ => None,
    }
}

fn builtin_apps(role: &str) -> Vec<AppItem> {
    let mut apps = vec![
        AppItem {
            id: "dsp_filter".into(),
            name: "Lọc chuyến bay".into(),
            subtitle: "Duty Sequences".into(),
            color: "#E30613".into(),
            group: "dsp".into(),
            url: String::new(),
            kind: "dsp".into(),
            dsp_page: Some("filter".into()),
            removable: false,
        },
        AppItem {
            id: "schedule_web".into(),
            name: "Lịch trực".into(),
            subtitle: "Phân ca và đăng ký nghỉ".into(),
            color: "#D97706".into(),
            group: "dsp".into(),
            url: String::new(),
            kind: "sched".into(),
            dsp_page: None,
            removable: false,
        },
    ];
    if role == "admin" {
        apps.push(AppItem {
            id: "dsp_print".into(),
            name: "Kiểm tra đường bay & in".into(),
            subtitle: "Tài liệu chuyến bay".into(),
            color: "#C62828".into(),
            group: "dsp".into(),
            url: String::new(),
            kind: "dsp".into(),
            dsp_page: Some("print".into()),
            removable: false,
        });
        apps.push(AppItem {
            id: "dsp_ofp".into(),
            name: "In OFP & GD".into(),
            subtitle: "Operational Flight Plan".into(),
            color: "#AD1457".into(),
            group: "dsp".into(),
            url: String::new(),
            kind: "dsp".into(),
            dsp_page: Some("ofp".into()),
            removable: false,
        });
        apps.push(AppItem {
            id: "dsp_pib".into(),
            name: "Kiểm tra PIB / MET".into(),
            subtitle: "NOTAM · METAR · TAF".into(),
            color: "#D48E0A".into(),
            group: "dsp".into(),
            url: String::new(),
            kind: "dsp".into(),
            dsp_page: Some("pib".into()),
            removable: false,
        });
    }
    apps.extend(vec![
        AppItem {
            id: "outlook".into(),
            name: "Outlook Mail".into(),
            subtitle: "Microsoft 365 SSO".into(),
            color: "#0F6CBD".into(),
            group: "comm".into(),
            url: "https://outlook.office.com".into(),
            kind: "url".into(),
            dsp_page: None,
            removable: false,
        },
        AppItem {
            id: "teams".into(),
            name: "Microsoft Teams".into(),
            subtitle: "Tự đăng nhập theo Outlook".into(),
            color: "#5B5FC7".into(),
            group: "comm".into(),
            url: "https://teams.microsoft.com/v2/".into(),
            kind: "url".into(),
            dsp_page: None,
            removable: false,
        },
        AppItem {
            id: "viber".into(),
            name: "Viber Desktop".into(),
            subtitle: "Nhúng cửa sổ thật".into(),
            color: "#7360F2".into(),
            group: "comm".into(),
            url: String::new(),
            kind: "viber".into(),
            dsp_page: None,
            removable: false,
        },
        AppItem {
            id: "sharepoint".into(),
            name: "DailyOFP SharePoint".into(),
            subtitle: "SPQAirways · DailyOFP".into(),
            color: "#038387".into(),
            group: "comm".into(),
            url: "https://sungroupcomvn.sharepoint.com/sites/SPQAirways/DailyOFP".into(),
            kind: "url".into(),
            dsp_page: None,
            removable: false,
        },
        AppItem {
            id: "fr24".into(),
            name: "Flightradar24".into(),
            subtitle: "Live Radar · PQC".into(),
            color: "#E09600".into(),
            group: "tools".into(),
            url: "https://www.flightradar24.com/10.17,103.99/8".into(),
            kind: "url".into(),
            dsp_page: None,
            removable: false,
        },
        AppItem {
            id: "windy".into(),
            name: "Windy Thời tiết".into(),
            subtitle: "VVPQ · FL / Radar".into(),
            color: "#C47F00".into(),
            group: "tools".into(),
            url: String::new(),
            kind: "windy".into(),
            dsp_page: None,
            removable: false,
        },
        AppItem {
            id: "youtube".into(),
            name: "YouTube".into(),
            subtitle: "Xem trực tiếp như web".into(),
            color: "#CC0000".into(),
            group: "tools".into(),
            url: "https://www.youtube.com".into(),
            kind: "url".into(),
            dsp_page: None,
            removable: false,
        },
        AppItem {
            id: "ai".into(),
            name: "AI Offline".into(),
            subtitle: "Quy trình · MET · Mẫu Mail".into(),
            color: "#9B1C1C".into(),
            group: "tools".into(),
            url: String::new(),
            kind: "ai".into(),
            dsp_page: None,
            removable: false,
        },
        AppItem {
            id: "downloads".into(),
            name: "Tệp đã tải".into(),
            subtitle: "Mở PDF/ảnh trực tiếp".into(),
            color: "#2E7D32".into(),
            group: "files".into(),
            url: String::new(),
            kind: "downloads".into(),
            dsp_page: None,
            removable: false,
        },
    ]);
    apps
}

fn load_custom_apps() -> Vec<AppItem> {
    fs::read_to_string(custom_apps_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
fn save_custom_apps(apps: &[AppItem]) {
    let custom: Vec<&AppItem> = apps.iter().filter(|a| a.removable).collect();
    if let Ok(json) = serde_json::to_string_pretty(&custom) {
        let _ = fs::write(custom_apps_path(), json);
    }
}
fn load_all_apps(role: &str) -> Vec<AppItem> {
    let mut a = builtin_apps(role);
    a.extend(load_custom_apps());
    a
}

fn is_inline_viewable(name: &str) -> bool {
    let low = name.to_lowercase();
    [".pdf", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".html", ".htm", ".txt"]
        .iter()
        .any(|e| low.ends_with(e))
}
fn path_to_file_url(path: &str) -> String {
    let mut out = String::from("file:///");
    for b in path.replace('\\', "/").trim_start_matches('/').bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Mở tệp/URL bằng chương trình mặc định (không đi qua cmd.exe nên tên tệp có "&" vẫn an toàn).
fn open_external(target: &str) {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(hwnd: isize, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
        }
        let wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
        let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe { ShellExecuteW(0, op.as_ptr(), wide.as_ptr(), std::ptr::null(), std::ptr::null(), 1); }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("xdg-open").arg(target).spawn();
    }
}

/// Không ghi đè tệp đã có cùng tên.
fn unique_path(dir: PathBuf, name: &std::ffi::OsStr) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = PathBuf::from(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (1..1000)
        .map(|i| dir.join(format!("{} ({}){}", stem, i, ext)))
        .find(|c| !c.exists())
        .unwrap_or(first)
}

fn parse_hex_color(hex: &str) -> slint::Color {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xE5333F);
    slint::Color::from_rgb_u8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

fn group_title(group: &str) -> &'static str {
    match group {
        "dsp" => "ĐIỀU PHỐI BAY",
        "comm" => "LIÊN LẠC & TÀI LIỆU",
        "tools" => "RADAR · THỜI TIẾT · TIỆN ÍCH",
        "files" => "HỆ THỐNG",
        _ => "ỨNG DỤNG THÊM",
    }
}

/// Icon được giải mã một lần rồi dùng lại (trước đây giải mã SVG mỗi lần vẽ lại thanh bên).
fn app_icon(app: &AppItem) -> Image {
    thread_local!(static CACHE: RefCell<HashMap<String, Image>> = RefCell::new(HashMap::new()));
    CACHE.with(|c| c.borrow_mut().entry(app.id.clone()).or_insert_with(|| load_app_icon(app)).clone())
}

fn load_app_icon(app: &AppItem) -> Image {
    macro_rules! svg {
        ($name:literal) => {
            include_bytes!(concat!("../ui/icons/", $name, ".svg")).as_slice()
        };
    }
    let data: &[u8] = match app.id.as_str() {
        "dsp_filter" => svg!("filter"),
        "schedule_web" => svg!("calendar"),
        "dsp_print" => svg!("route"),
        "dsp_ofp" => svg!("doc"),
        "dsp_pib" => svg!("cloud"),
        "outlook" => svg!("mail"),
        "teams" => svg!("users"),
        "viber" => svg!("chat"),
        "sharepoint" => svg!("folder"),
        "fr24" => svg!("plane"),
        "windy" => svg!("wind"),
        "youtube" => svg!("play"),
        "ai" => svg!("spark"),
        "downloads" => svg!("download"),
        _ => svg!("globe"),
    };
    Image::load_from_svg_data(data).unwrap_or_default()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Deserialize)]
struct Festival {
    start: u64, end: u64, title: String, key: String, stamp: String,
    deep: u32, ink: u32, light: u32,
}

fn update_festival(ui: &AppWindow) {
    static CALENDAR: std::sync::OnceLock<Vec<Festival>> = std::sync::OnceLock::new();
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let today = (seconds + 7 * 3600) / 86400;
    let theme = ui.global::<Theme>();
    let events = CALENDAR.get_or_init(|| serde_json::from_str(include_str!("../ui/seasons/seasons.json")).expect("season calendar"));
    let next = events.partition_point(|f| f.end < today);
    let event = events.get(next).filter(|f| f.start <= today);
    let key = event.map_or("", |f| f.key.as_str());
    if !key.is_empty() && seconds % 3 == 0 {
        theme.set_drift(seconds % 6 == 0);
    }
    if theme.get_festival_day() == today as i32 { return; }
    theme.set_festival_day(today as i32);
    let label = event.map_or_else(String::new, |f| if f.end == today {
        format!("HÔM NAY  ·  {}", f.stamp)
    } else { format!("{}  ·  CÒN {} NGÀY", f.stamp, f.end-today) });
    if theme.get_festival().as_str() == key && theme.get_date_label().as_str() == label.as_str() { return; }
    let color = |n: u32| slint::Color::from_argb_encoded(0xff000000 | n);
    theme.set_festival(key.into());
    theme.set_occasion(event.map_or("", |f| f.title.as_str()).into());
    theme.set_date_label(label.into());
    theme.set_deep(color(event.map_or(0x152E4A, |f| f.deep)));
    theme.set_ink(color(event.map_or(0xFFA63D, |f| f.ink)));
    theme.set_day_ink(color(event.map_or(0xB45309, |f| f.light)));
}

fn format_clocks() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let uh = (secs / 3600) % 24;
    let um = (secs / 60) % 60;
    let us = secs % 60;

    let vn = secs + 7 * 3600;
    let vh = (vn / 3600) % 24;
    let vm = (vn / 60) % 60;
    let vs = vn % 60;

    (
        format!("{:02}:{:02}:{:02}", vh, vm, vs),
        format!("{:02}:{:02}:{:02}Z", uh, um, us),
    )
}

fn parse_title_count(title: &str) -> u32 {
    if let Some(s) = title.find('(') {
        if let Some(e) = title[s + 1..].find(')') {
            if let Ok(n) = title[s + 1..s + 1 + e].trim().parse::<u32>() {
                return n;
            }
        }
    }
    0
}

fn tab_webview_key(app: &AppItem) -> String {
    if app.kind == "dsp" { "dsp".into() } else { app.id.clone() }
}

fn get_hwnd(window: &slint::Window) -> isize {
    #[cfg(target_os = "windows")]
    {
        match window.window_handle().window_handle() {
            Ok(h) => match h.as_raw() {
                RawWindowHandle::Win32(w) => w.hwnd.get(),
                _ => 0,
            },
            Err(_) => 0,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        0
    }
}

fn content_dims(window: &slint::Window, collapsed: bool) -> (i32, i32, i32, i32) {
    let sz = window.size();
    let scale = window.scale_factor() as f64;
    let sb = ((if collapsed { SIDEBAR_CLOSED_W } else { SIDEBAR_OPEN_W }) * scale)
        .round()
        .max(1.0) as u32;
    let div = (1.0 * scale).round().max(1.0) as u32;
    let x = sb + div;
    let w = sz.width.saturating_sub(x).max(1);
    let h = sz.height.max(1);
    (x as i32, 0, w as i32, h as i32)
}

fn content_rect(window: &slint::Window, collapsed: bool) -> Rect {
    let (x, y, w, h) = content_dims(window, collapsed);
    Rect {
        position: PhysicalPosition::new(x, y).into(),
        size: PhysicalSize::new(w as u32, h as u32).into(),
    }
}

fn unread_watcher_js(app_id: &str) -> String {
    WATCHER_JS.replace("__APP_ID__", app_id)
}

fn build_app_rows(state: &AppState, filter: &str) -> Vec<AppRow> {
    let q = filter.trim().to_lowercase();
    let mut rows = Vec::new();
    let mut last_group = String::new();
    for (idx, app) in state.apps.iter().enumerate() {
        if !q.is_empty()
            && !app.name.to_lowercase().contains(&q)
            && !app.subtitle.to_lowercase().contains(&q)
        {
            continue;
        }
        let show_hdr = q.is_empty() && app.group != last_group;
        last_group = app.group.clone();
        let unread = *state.unread.get(&app.id).unwrap_or(&0) as i32;
        let shortcut = if idx < 9 { format!("{}", idx + 1) } else { String::new() };
        rows.push(AppRow {
            id: SharedString::from(app.id.as_str()),
            name: SharedString::from(app.name.as_str()),
            subtitle: SharedString::from(app.subtitle.as_str()),
            group_title: SharedString::from(group_title(&app.group)),
            show_group_header: show_hdr,
            shortcut: SharedString::from(shortcut),
            icon: app_icon(app),
            is_active: app.id == state.active_item_id,
            unread,
            removable: app.removable,
        });
    }
    rows
}

/// Chỉ cập nhật những dòng thật sự thay đổi để Slint không dựng lại cả danh sách.
fn sync_model<T: Clone + PartialEq + 'static>(current: ModelRc<T>, rows: Vec<T>, set: impl FnOnce(ModelRc<T>)) {
    if let Some(model) = current.as_any().downcast_ref::<VecModel<T>>() {
        if model.row_count() == rows.len() {
            for (i, row) in rows.into_iter().enumerate() {
                if model.row_data(i).as_ref() != Some(&row) {
                    model.set_row_data(i, row);
                }
            }
            return;
        }
    }
    set(ModelRc::from(Rc::new(VecModel::from(rows))));
}

fn sync_ui_lists(ui: &AppWindow, state: &AppState) {
    sync_model(ui.get_apps(), build_app_rows(state, ""), |m| ui.set_apps(m));
    let q = ui.get_cmd_query();
    sync_model(ui.get_filtered_apps(), build_app_rows(state, q.as_str()), |m| ui.set_filtered_apps(m));

    let dls: Vec<DownloadRow> = state
        .downloads
        .iter()
        .map(|d| DownloadRow {
            name: SharedString::from(d.name.as_str()),
            path: SharedString::from(d.path.as_str()),
            is_inline: is_inline_viewable(&d.name),
        })
        .collect();
    sync_model(ui.get_downloads(), dls, |m| ui.set_downloads(m));

    if let Some(ref s) = state.current_session {
        let dname = if s.display_name.is_empty() {
            s.username.as_str()
        } else {
            s.display_name.as_str()
        };
        ui.set_display_name(SharedString::from(dname));
        ui.set_username(SharedString::from(s.username.as_str()));
    }
}

fn show_toast_banner(
    ui: &AppWindow,
    state: &mut AppState,
    hex_color: &str,
    title: &str,
    msg: &str,
) {
    ui.set_toast_color(parse_hex_color(hex_color));
    ui.set_toast_title(SharedString::from(title));
    ui.set_toast_msg(SharedString::from(msg));
    ui.set_toast_visible(true);
    state.toast_hide_at_ms = now_ms() + 6500;
}

fn update_brf_ui(ui: &AppWindow, brf: &Option<BrfTarget>) {
    if let Some(ref t) = brf {
        let diff_s = (t.target_ms - now_ms()) / 1000;
        let (countdown, state_str) = if diff_s <= 0 {
            if diff_s >= -300 {
                ("ĐANG BRF".to_string(), "urgent")
            } else {
                ("--:--".to_string(), "idle")
            }
        } else {
            let h = diff_s / 3600;
            let m = (diff_s % 3600) / 60;
            let s = diff_s % 60;
            let txt = if h > 0 {
                format!("{}:{:02}:{:02}", h, m, s)
            } else {
                format!("{:02}:{:02}", m, s)
            };
            let st = if diff_s <= 1800 {
                "urgent"
            } else if diff_s <= 3600 {
                "warn"
            } else {
                "ok"
            };
            (txt, st)
        };
        ui.set_brf_state(SharedString::from(state_str));
        ui.set_brf_label(SharedString::from(format!("BRF {}", t.time)));
        ui.set_brf_ofp(SharedString::from(t.ofp.as_str()));
        ui.set_brf_gd(SharedString::from(t.gd.as_str()));
        ui.set_brf_countdown(SharedString::from(countdown));
        ui.set_brf_flight(SharedString::from(t.flight.as_str()));
        ui.set_brf_route(SharedString::from(t.route.as_str()));
    } else {
        ui.set_brf_state(SharedString::from("idle"));
        ui.set_brf_label(SharedString::from("BRIEFING KẾ TIẾP"));
        ui.set_brf_ofp(SharedString::from(""));
        ui.set_brf_gd(SharedString::from(""));
        ui.set_brf_countdown(SharedString::from("--:--"));
        ui.set_brf_flight(SharedString::from("Tải crewlist ở mục Lọc chuyến bay"));
        ui.set_brf_route(SharedString::from(""));
    }
}

fn hide_viber(viber_hwnd: isize) {
    #[cfg(target_os = "windows")]
    if viber_hwnd != 0 {
        win_embed::set_child_visible(viber_hwnd, false);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = viber_hwnd;
}

fn try_attach_viber(window: &slint::Window, state: &mut AppState) -> bool {
    #[cfg(target_os = "windows")]
    {
        let host_hwnd = get_hwnd(window);
        if state.viber_hwnd != 0 && win_embed::is_valid(state.viber_hwnd) {
            let (x, y, w, h) = content_dims(window, state.collapsed);
            win_embed::set_child_bounds(state.viber_hwnd, x, y, w, h);
            win_embed::set_child_visible(state.viber_hwnd, true);
            return true;
        }
        if let Some(hwnd) = win_embed::find_viber_window(host_hwnd) {
            let (x, y, w, h) = content_dims(window, state.collapsed);
            state.viber_orig_style = win_embed::attach_child(hwnd, host_hwnd, x, y, w, h);
            state.viber_hwnd = hwnd;
            return true;
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, state);
        false
    }
}

fn hide_all_webviews(state: &AppState) {
    for wv in state.tabs.values() {
        let _ = wv.set_visible(false);
    }
    hide_viber(state.viber_hwnd);
}

fn theme_name(light: bool) -> &'static str {
    if light { "light" } else { "dark" }
}

/// Chạy sau khi callback của WebView/Slint hiện tại kết thúc, vẫn trên luồng UI.
fn defer(f: impl FnOnce() + 'static) {
    Timer::single_shot(Duration::ZERO, f);
}

fn is_crew_attachment(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    compact.contains("crewlist") && [".xlsx", ".xls", ".csv"].iter().any(|ext| lower.ends_with(*ext))
}

// Never publish attachments on the loopback HTTP server. Only inject into the local DSP tab.
fn import_outlook_file(ui_w: slint::Weak<AppWindow>, state: Rc<RefCell<AppState>>,
                       path: PathBuf, name: String, id: u64) {
    use base64::Engine;
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        const MAX: u64 = 4 * 1024 * 1024;
        let file = (|| -> Option<String> {
            let mut bytes = Vec::new();
            fs::File::open(path).ok()?.take(MAX + 1).read_to_end(&mut bytes).ok()?;
            if bytes.is_empty() || bytes.len() as u64 > MAX { return None; }
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            Some(serde_json::json!({"id":id, "name":name, "data":encoded}).to_string())
        })();
        let _ = tx.send(file);
    });
    fn deliver(ui_w: slint::Weak<AppWindow>, state: Rc<RefCell<AppState>>,
               rx: std::sync::mpsc::Receiver<Option<String>>, id: u64) {
        let Some(ui) = ui_w.upgrade() else { return; };
        if state.borrow().crew_import_id != id { return; }
        match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                Timer::single_shot(Duration::from_millis(35), move || deliver(ui_w, state, rx, id));
                return;
            }
            Ok(Some(payload)) => {
                let st = state.borrow();
                let script = format!(
                    "if (location.href.startsWith('http://127.0.0.1:{}/dsp_asst.html?') && window.__whImportOutlook) window.__whImportOutlook({});",
                    st.port, payload
                );
                if let Some(tab) = st.tabs.get("dsp") {
                    if tab.evaluate_script(&script).is_ok() { return; }
                }
            }
            _ => {}
        }
        let mut st = state.borrow_mut();
        st.toast_action_app = Some("downloads".into());
        st.toast_action_file = None;
        show_toast_banner(&ui, &mut st, "#D97706", "Chưa nạp được CREWLIST", "Mở Tệp đã tải. Tự nạp tối đa 4 MB.");
    }
    deliver(ui_w, state, rx, id);
}

fn handle_dsp_message(ui_weak: &slint::Weak<AppWindow>, state_rc: &Rc<RefCell<AppState>>, body: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return; };
    let text = |val: &serde_json::Value, key: &str| {
        val.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
    };
    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
        "crew_import_result" => {
            let Some(ui) = ui_weak.upgrade() else { return; };
            let mut st = state_rc.borrow_mut();
            if v["id"].as_u64() != Some(st.crew_import_id) || st.current_session.is_none() { return; }
            let ok = v["ok"].as_bool() == Some(true);
            st.toast_action_file = None;
            st.toast_action_app = Some("dsp_filter".into());
            let (tint, title) = if ok { ("#2FBF71", "Đã nạp CREWLIST từ Outlook") }
                else { ("#D97706", "Không nạp được CREWLIST") };
            show_toast_banner(&ui, &mut st, tint, title, &text(&v, "message"));
        }
        "brf_update" => {
            let parsed = v.get("next").filter(|n| !n.is_null()).and_then(|n| {
                let target_ms = n.get("targetMs").and_then(|x| x.as_f64())? as i64;
                Some(BrfTarget {
                    flight: text(n, "flight"),
                    route: text(n, "route"),
                    time: text(n, "time"),
                    ofp: text(n, "ofp"),
                    gd: text(n, "gd"),
                    target_ms,
                })
            });
            if let Some(ui) = ui_weak.upgrade() {
                let mut st = state_rc.borrow_mut();
                st.brf_target = parsed;
                update_brf_ui(&ui, &st.brf_target);
            }
        }
        "open_flight" => {
            // Chỉ nhận mã chữ-số, URL luôn được dựng tại đây.
            let clean = |s: String| -> String {
                s.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect()
            };
            let callsign = clean(text(&v, "callsign")).to_uppercase();
            let number = clean(text(&v, "number")).to_lowercase();
            let live = v.get("live").and_then(|x| x.as_bool()).unwrap_or(false);
            if callsign.is_empty() || number.is_empty() {
                return;
            }
            let url = if live {
                format!("https://www.flightradar24.com/{}", callsign)
            } else {
                format!("https://www.flightradar24.com/data/flights/9g{}", number)
            };
            open_in_tab(ui_weak.clone(), state_rc.clone(), "fr24", &url);
        }
        _ => {}
    }
}

fn open_in_tab(ui_weak: slint::Weak<AppWindow>, state_rc: Rc<RefCell<AppState>>, app_id: &str, url: &str) {
    {
        let mut st = state_rc.borrow_mut();
        if let Some(wv) = st.tabs.get(app_id) {
            let _ = wv.load_url(url);
        } else {
            st.pending_url.insert(app_id.to_string(), url.to_string());
        }
    }
    switch_app(ui_weak, state_rc, app_id);
}

fn handle_ai_message(state_rc: &Rc<RefCell<AppState>>, body: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return; };
    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
        "ready" => {
            let Ok(raw) = fs::read_to_string(ai_kb_path()) else { return; };
            let Ok(esc) = serde_json::to_string(&raw) else { return; };
            if let Some(wv) = state_rc.borrow().tabs.get("ai") {
                let _ = wv.evaluate_script(&format!("window.__loadKB && window.__loadKB({});", esc));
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

/// Popup của Windows (góc phải dưới) + nhấp nháy thanh tác vụ.
fn desktop_popup(ui: &AppWindow, app_id: &str, title: &str, body: &str) {
    #[cfg(target_os = "windows")]
    win_notify::show(get_hwnd(ui.window()), app_id, title, body);
    #[cfg(not(target_os = "windows"))]
    let _ = (ui, app_id, title, body);
}

fn app_in_foreground(ui: &AppWindow) -> bool {
    #[cfg(target_os = "windows")]
    return win_notify::is_foreground(get_hwnd(ui.window()));
    #[cfg(not(target_os = "windows"))]
    {
        let _ = ui;
        true
    }
}

fn handle_unread_message(ui_weak: &slint::Weak<AppWindow>, state_rc: &Rc<RefCell<AppState>>, body: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return; };
    let Some(ui) = ui_weak.upgrade() else { return; };
    let text = |key: &str| v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let id = text("id");
    let (label, color) = match id.as_str() {
        "outlook" => ("Outlook Mail", "#3B9BE8"),
        "teams" => ("Microsoft Teams", "#8B8FE8"),
        _ => return,
    };
    let foreground = app_in_foreground(&ui);
    let mut st = state_rc.borrow_mut();
    let watching = foreground && id == st.active_item_id;
    let prev = *st.unread.get(&id).unwrap_or(&0);
    let now = now_ms();
    let (last_at, last_key) = st.notified.get(&id).cloned().unwrap_or_default();

    let (count, popup) = match text("cmd").as_str() {
        "unread" => {
            let count = v.get("count").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            // Nếu trang vừa gửi thông báo có nội dung thì không báo lặp bằng con số.
            let fresh = count > prev && !watching && now - last_at > 8000;
            let msg = (format!("{} ({} chưa đọc)", label, count), "Bấm để mở".to_string());
            (count, fresh.then_some(msg))
        }
        "notif_popup" => {
            let (title, msg) = (text("title"), text("body"));
            let key = format!("{}|{}", title, msg);
            if watching || (key == last_key && now - last_at < 5000) {
                return;
            }
            let head = if title.is_empty() { label.to_string() } else { format!("{} · {}", label, title) };
            st.notified.insert(id.clone(), (now, key));
            (prev.max(1), Some((head, msg)))
        }
        _ => return,
    };
    if count > 0 {
        st.unread.insert(id.clone(), count);
    } else {
        st.unread.remove(&id);
    }
    if let Some((head, msg)) = popup {
        st.toast_action_app = Some(id.clone());
        st.toast_action_file = None;
        show_toast_banner(&ui, &mut st, color, &head, &msg);
        desktop_popup(&ui, &id, &head, &msg);
    }
    sync_ui_lists(&ui, &st);
}

/// Mở sẵn Outlook/Teams ở chế độ ẩn để nhận thông báo mà không cần bấm vào tab trước.
fn preload_messaging_tabs(ui_weak: slint::Weak<AppWindow>, state_rc: Rc<RefCell<AppState>>) {
    for (id, delay) in [("outlook", 5u64), ("teams", 12u64)] {
        let (ui_w, st_c) = (ui_weak.clone(), state_rc.clone());
        Timer::single_shot(Duration::from_secs(delay), move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            let (app, username) = {
                let st = st_c.borrow();
                let Some(ref session) = st.current_session else { return; };
                if st.tabs.contains_key(id) { return; }
                let Some(app) = st.apps.iter().find(|a| a.id == id).cloned() else { return; };
                (app, session.username.clone())
            };
            if let Some(wv) = create_tab_webview(ui_w.clone(), st_c.clone(), ui.window(), &app, &username, true) {
                st_c.borrow_mut().tabs.entry(app.id).or_insert(wv);
            }
        });
    }
}

fn create_tab_webview(
    ui_weak: slint::Weak<AppWindow>,
    state_rc: Rc<RefCell<AppState>>,
    window: &slint::Window,
    app: &AppItem,
    username: &str,
    hidden: bool,
) -> Option<WebView> {
    let (port, collapsed, light, pending, context) = {
        let st = state_rc.borrow_mut();
        (st.port, st.collapsed, st.light_mode, st.pending_url.get(&app.id).cloned(), st.web_context.clone())
    };
    // Tạo WebView2 chạy vòng lặp thông điệp lồng nhau: nếu đang tạo dở thì bỏ qua, tránh panic.
    let Ok(mut context) = context.try_borrow_mut() else { return None; };

    let target_url = pending.unwrap_or_else(|| match app.kind.as_str() {
        "dsp" => format!(
            "http://127.0.0.1:{}/dsp_asst.html?u={}&page={}&theme={}",
            port,
            username,
            app.dsp_page.as_deref().unwrap_or("filter"),
            theme_name(light)
        ),
        "windy" => format!("http://127.0.0.1:{}/windy.html?theme={}", port, theme_name(light)),
        "sched" => format!("http://127.0.0.1:{}/schedule.html?theme={}", port, theme_name(light)),
        "ai" => format!("http://127.0.0.1:{}/ai_assistant.html?theme={}", port, theme_name(light)),
        _ => app.url.clone(),
    });

    let outlook_tab = app.id == "outlook";
    let dl_ui = ui_weak.clone();
    let dl_st = state_rc.clone();

    let mut builder = WebViewBuilder::with_web_context(&mut context)
        .with_bounds(content_rect(window, collapsed))
        .with_visible(!hidden)
        .with_focused(!hidden)
        .with_user_agent(EDGE_UA)
        .with_url(&target_url)
        .with_download_started_handler(|_url, path| {
            let file_name = path.file_name().unwrap_or_default().to_owned();
            *path = unique_path(downloads_dir(), &file_name);
            true
        })
        .with_download_completed_handler(move |_url, path, success| {
            let (true, Some(p)) = (success, path) else { return; };
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            let p_str = p.to_string_lossy().to_string();
            let ui_c = dl_ui.clone();
            let st_c = dl_st.clone();
            defer(move || {
                let Some(ui) = ui_c.upgrade() else { return; };
                let mut st = st_c.borrow_mut();
                st.downloads.insert(0, DownloadedFile { name: name.clone(), path: p_str.clone() });
                if outlook_tab && is_crew_attachment(&name) && st.current_session.is_some() {
                    st.crew_import_id += 1;
                    let id = st.crew_import_id;
                    sync_ui_lists(&ui, &st);
                    drop(st);
                    import_outlook_file(ui_c, st_c, p, name, id);
                    return;
                }
                st.toast_action_app = None;
                st.toast_action_file = Some((p_str, is_inline_viewable(&name)));
                show_toast_banner(&ui, &mut st, "#2FBF71", "Đã tải xong tệp", &name);
                sync_ui_lists(&ui, &st);
            });
        });

    if app.kind == "dsp" || app.kind == "ai" || matches!(app.id.as_str(), "outlook" | "teams") {
        let ui_c = ui_weak.clone();
        let st_c = state_rc.clone();
        let channel = if app.kind == "url" { "unread".to_string() } else { app.kind.clone() };
        if channel == "unread" {
            builder = builder.with_initialization_script(&unread_watcher_js(&app.id));
        }
        builder = builder.with_ipc_handler(move |req| {
            // Chỉ trang nội bộ mới được điều khiển app.
            if channel != "unread" && !req.uri().to_string().starts_with("http://127.0.0.1:") {
                return;
            }
            let body = req.body().clone();
            let ui_c = ui_c.clone();
            let st_c = st_c.clone();
            let channel = channel.clone();
            defer(move || match channel.as_str() {
                "dsp" => handle_dsp_message(&ui_c, &st_c, &body),
                "ai" => handle_ai_message(&st_c, &body),
                _ => handle_unread_message(&ui_c, &st_c, &body),
            });
        });
    }

    let wh = window.window_handle();
    match builder.build_as_child(&wh) {
        Ok(wv) => {
            state_rc.borrow_mut().pending_url.remove(&app.id);
            Some(wv)
        }
        Err(err) => {
            eprintln!("WebView2: {err}");
            if let Some(ui) = ui_weak.upgrade() {
                let mut st = state_rc.borrow_mut();
                show_toast_banner(&ui, &mut st, "#E5333F", "Không mở được trang", "Kiểm tra WebView2 Runtime rồi thử lại.");
            }
            None
        }
    }
}

fn switch_app(
    ui_weak: slint::Weak<AppWindow>,
    state_rc: Rc<RefCell<AppState>>,
    target_id: &str,
) {
    let Some(ui) = ui_weak.upgrade() else { return; };
    let (app, username) = {
        let st = state_rc.borrow();
        let Some(ref session) = st.current_session else { return; };
        let Some(app) = st.apps.iter().find(|a| a.id == target_id).cloned() else { return; };
        (app, session.username.clone())
    };

    let key = tab_webview_key(&app);
    // Hide previous active view
    {
        let st = state_rc.borrow();
        // DSP tools share one WebView. Hiding and showing it on every click causes a white flash.
        if key != st.active_wv_key {
            if let Some(old) = st.tabs.get(&st.active_wv_key) {
                let _ = old.set_visible(false);
            }
        }
    }

    if app.kind == "downloads" || app.kind == "viber" {
        let mut st = state_rc.borrow_mut();
        let view = if app.kind == "downloads" {
            hide_viber(st.viber_hwnd);
            "downloads"
        } else if try_attach_viber(ui.window(), &mut st) {
            "none"
        } else {
            "viber"
        };
        ui.set_active_native_view(SharedString::from(view));
        st.unread.remove(&app.id);
        st.active_item_id = app.id;
        st.active_wv_key = key;
        sync_ui_lists(&ui, &st);
        return;
    }

    // WebView2 tab
    ui.set_active_native_view(SharedString::from("none"));
    let needs_create = {
        let st = state_rc.borrow();
        hide_viber(st.viber_hwnd);
        !st.tabs.contains_key(&key)
    };
    if needs_create {
        if let Some(wv) = create_tab_webview(ui_weak.clone(), state_rc.clone(), ui.window(), &app, &username, false) {
            state_rc.borrow_mut().tabs.insert(key.clone(), wv);
        }
    }
    let mut st = state_rc.borrow_mut();
    let rect = content_rect(ui.window(), st.collapsed);
    if let Some(wv) = st.tabs.get(&key) {
        let _ = wv.set_bounds(rect);
        let _ = wv.set_visible(true);
        if app.kind == "dsp" && !needs_create {
            if let Some(ref page) = app.dsp_page {
                let _ = wv.evaluate_script(&format!(
                    "window.__workhubOpenPage && window.__workhubOpenPage('{}');",
                    page
                ));
            }
        }
    }
    st.unread.remove(&app.id);
    st.active_item_id = app.id;
    st.active_wv_key = key;
    sync_ui_lists(&ui, &st);
}

fn trigger_shift_refresh(ui_weak: slint::Weak<AppWindow>, username: String) {
    let low = username.to_lowercase();
    if low == "admin" || low == "admin1" || low.is_empty() {
        return;
    }
    thread::spawn(move || {
        // Lightweight call using built-in Windows curl.exe (avoids reqwest/tokio compile bloat)
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() + 7 * 3600;
        let days = (secs / 86400) as i64;
        // Howard Hinnant civil_from_days
        let z = days + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = (z - era * 146097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if m <= 2 { y + 1 } else { y };
        let month = if d >= 26 { m % 12 + 1 } else { m };
        let period_year = if month < m { year + 1 } else { year };
        let today = format!("{year}-{m:02}-{d:02}");
        let url = format!("https://raw.githubusercontent.com/dispatchpqc/workhub-data/main/data/{period_year}/{month:02}.json");
        let out = quiet_command("curl")
            .args(["-s", "-f", "-m", "8", &url])
            .output();
        let Ok(o) = out else { return; };
        if !o.status.success() { return; }
        let body = String::from_utf8_lossy(&o.stdout);
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) else { return; };

        let name_key = match low.as_str() {
            "thanhtai" => "tài",
            "ducloc" => "lộc",
            "thanhnghia" => "nghĩa",
            "tanphuoc" => "phước",
            _ => return,
        };
        let Some(index) = json["dates"].as_array().and_then(|dates| dates.iter().position(|v| v.as_str()==Some(today.as_str()))) else {return};
        let Some(rows) = json["employees"].as_array() else {return};
        let mut matches = rows.iter().filter(|row| row["dept"] == "DSP PQC" &&
            row["name"].as_str().unwrap_or("").to_lowercase().split_whitespace().last()==Some(name_key));
        let Some(person) = matches.next() else {return};
        if matches.next().is_some() {return}
        let found_code = person["shifts"][index].as_str().unwrap_or("").trim().to_uppercase();
        if !found_code.is_empty() {
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    if ui.get_username().to_lowercase()==low {ui.set_shift_code(SharedString::from(found_code));}
                }
            });
        }
    });
}

fn main() {
    let port = start_local_server();
    let profile_dir = data_dir().join("webview_profile");
    let _ = fs::create_dir_all(&profile_dir);
    let web_context = Rc::new(RefCell::new(WebContext::new(Some(profile_dir))));

    let light_mode = load_theme_light();
    let current_session = load_saved_session();
    let apps = load_all_apps(
        current_session
            .as_ref()
            .map(|s| s.role.as_str())
            .unwrap_or("admin"),
    );

    let ui = AppWindow::new().expect("Failed to create Slint AppWindow");
    ui.global::<Theme>().set_light_mode(light_mode);

    let state = Rc::new(RefCell::new(AppState {
        port,
        web_context,
        pending_url: HashMap::new(),
        current_session: current_session.clone(),
        apps,
        active_item_id: "dsp_filter".into(),
        active_wv_key: "dsp".into(),
        unread: HashMap::new(),
        downloads: Vec::new(),
        crew_import_id: 0,
        collapsed: false,
        light_mode,
        tabs: HashMap::new(),
        viber_hwnd: 0,
        viber_orig_style: 0,
        notified: HashMap::new(),
        brf_target: None,
        toast_action_app: None,
        toast_action_file: None,
        toast_hide_at_ms: 0,
        last_bounds: (0, 0, 0, 0),
        last_wv_hidden_for_overlay: false,
    }));

    update_festival(&ui);
    // Initial clock values
    let (vn, utc) = format_clocks();
    ui.set_clock_vn(SharedString::from(vn));
    ui.set_clock_utc(SharedString::from(utc));

    // Initial login state
    if let Some(ref s) = current_session {
        ui.set_logged_in(true);
        sync_ui_lists(&ui, &state.borrow());
        // Cửa sổ Windows chỉ tồn tại sau khi vòng lặp sự kiện chạy, nên tạo WebView sau một nhịp.
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        Timer::single_shot(Duration::from_millis(200), move || {
            switch_app(ui_w, st_c, "dsp_filter");
        });
        preload_messaging_tabs(ui.as_weak(), state.clone());
        trigger_shift_refresh(ui.as_weak(), s.username.clone());
    }

    // --- Callbacks ---
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_do_login(move |u, p, rem| {
            let Some(ui) = ui_w.upgrade() else { return; };
            if let Some(session) = authenticate(u.as_str(), p.as_str()) {
                if rem { save_session(&session); } else { clear_session(); }
                {
                    let mut st = st_c.borrow_mut();
                    st.apps = load_all_apps(&session.role);
                    st.current_session = Some(session.clone());
                    st.tabs.clear();
                    st.unread.clear();
                }
                ui.set_login_pass(SharedString::from(""));
                ui.set_login_error(SharedString::from(""));
                ui.set_logged_in(true);
                switch_app(ui_w.clone(), st_c.clone(), "dsp_filter");
                preload_messaging_tabs(ui_w.clone(), st_c.clone());
                trigger_shift_refresh(ui_w.clone(), session.username);
            } else {
                ui.set_login_error(SharedString::from(
                    "Sai tài khoản hoặc mật khẩu.",
                ));
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_do_logout(move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            clear_session();
            {
                let mut st = st_c.borrow_mut();
                hide_all_webviews(&st);
                st.tabs.clear();
                st.unread.clear();
                st.current_session = None;
                st.brf_target = None;
                st.pending_url.clear();
                st.downloads.clear();
                st.crew_import_id += 1;
                st.toast_action_app = None;
                st.toast_action_file = None;
            }
            ui.set_add_modal_open(false);
            ui.set_cmd_modal_open(false);
            ui.set_active_native_view(SharedString::from("none"));
            ui.set_login_pass(SharedString::from(""));
            ui.set_shift_code(SharedString::from(""));
            ui.set_toast_visible(false);
            ui.set_logged_in(false);
            update_brf_ui(&ui, &None);
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_toggle_theme(move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            let mut st = st_c.borrow_mut();
            st.light_mode = !st.light_mode;
            ui.global::<Theme>().set_light_mode(st.light_mode);
            save_theme_light(st.light_mode);
            let script = format!("window.__whSetTheme && window.__whSetTheme('{}');", theme_name(st.light_mode));
            for wv in st.tabs.values() {
                let _ = wv.evaluate_script(&script);
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_toggle_sidebar(move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            let mut st = st_c.borrow_mut();
            st.collapsed = !st.collapsed;
            ui.set_sidebar_collapsed(st.collapsed);
            let rect = content_rect(ui.window(), st.collapsed);
            let (x, y, w, h) = content_dims(ui.window(), st.collapsed);
            st.last_bounds = (x, y, w, h);
            if st.active_item_id == "viber" && st.viber_hwnd != 0 {
                #[cfg(target_os = "windows")]
                win_embed::set_child_bounds(st.viber_hwnd, x, y, w, h);
            } else if let Some(wv) = st.tabs.get(&st.active_wv_key) {
                let _ = wv.set_bounds(rect);
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_switch_app(move |id| {
            switch_app(ui_w.clone(), st_c.clone(), id.as_str());
        });
    }

    {
        let st_c = state.clone();
        ui.on_nav_back(move || {
            let st = st_c.borrow();
            if let Some(wv) = st.tabs.get(&st.active_wv_key) {
                let _ = wv.evaluate_script("history.back()");
            }
        });
    }
    {
        let st_c = state.clone();
        ui.on_nav_forward(move || {
            let st = st_c.borrow();
            if let Some(wv) = st.tabs.get(&st.active_wv_key) {
                let _ = wv.evaluate_script("history.forward()");
            }
        });
    }
    {
        let st_c = state.clone();
        ui.on_nav_reload(move || {
            let st = st_c.borrow();
            if let Some(wv) = st.tabs.get(&st.active_wv_key) {
                let _ = wv.evaluate_script("location.reload()");
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_add_app(move |name, url| {
            let n = name.trim().to_string();
            let u = url.trim().to_string();
            if n.is_empty() || u.is_empty() { return; }
            let u = if u.contains("://") { u } else { format!("https://{}", u) };
            let id = format!("custom_{}", now_ms());
            {
                let mut st = st_c.borrow_mut();
                st.apps.push(AppItem {
                    id: id.clone(),
                    name: n,
                    subtitle: u.replace("https://", "").replace("http://", ""),
                    color: "#2E3440".into(),
                    group: "custom".into(),
                    url: u,
                    kind: "url".into(),
                    dsp_page: None,
                    removable: true,
                });
                save_custom_apps(&st.apps);
            }
            switch_app(ui_w.clone(), st_c.clone(), &id);
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_remove_app(move |id| {
            let Some(ui) = ui_w.upgrade() else { return; };
            let target = id.as_str();
            let need_switch = {
                let mut st = st_c.borrow_mut();
                st.apps.retain(|a| a.id != target || !a.removable);
                st.tabs.remove(target);
                save_custom_apps(&st.apps);
                let s = st.active_item_id == target;
                if !s {
                    sync_ui_lists(&ui, &st);
                }
                s
            };
            if need_switch {
                switch_app(ui_w.clone(), st_c.clone(), "dsp_filter");
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        ui.on_refresh_shift(move || {
            if let Some(ui) = ui_w.upgrade() {
                trigger_shift_refresh(ui_w.clone(), ui.get_username().to_string());
            }
        });
    }

    ui.on_open_downloads_folder(|| {
        open_external(&downloads_dir().to_string_lossy());
    });

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_view_download(move |path| {
            let Some(ui) = ui_w.upgrade() else { return; };
            let p = path.to_string();
            let (context, rect) = {
                let mut st = st_c.borrow_mut();
                hide_all_webviews(&st);
                st.tabs.remove("file_viewer");
                (st.web_context.clone(), content_rect(ui.window(), st.collapsed))
            };
            let Ok(mut context) = context.try_borrow_mut() else { return; };
            let wh = ui.window().window_handle();
            if let Ok(wv) = WebViewBuilder::with_web_context(&mut context)
                .with_bounds(rect)
                .with_visible(true)
                .with_url(&path_to_file_url(&p))
                .build_as_child(&wh)
            {
                let mut st = st_c.borrow_mut();
                st.tabs.insert("file_viewer".into(), wv);
                st.active_wv_key = "file_viewer".into();
                st.active_item_id = "downloads".into();
                ui.set_active_native_view(SharedString::from("none"));
                sync_ui_lists(&ui, &st);
            }
        });
    }

    ui.on_open_download_external(|path| {
        open_external(path.as_str());
    });

    {
        let ui_w = ui.as_weak();
        ui.on_launch_viber(move || {
            open_external("viber://");
            if let Some(ui) = ui_w.upgrade() {
                ui.set_viber_status(SharedString::from(
                    "Đã gửi lệnh mở Viber Desktop. Chờ cửa sổ hiện lên rồi bấm '2. Nhúng ngay'.",
                ));
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_embed_viber(move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            let mut st = st_c.borrow_mut();
            if try_attach_viber(ui.window(), &mut st) {
                ui.set_active_native_view(SharedString::from("none"));
                sync_ui_lists(&ui, &st);
            } else {
                ui.set_viber_status(SharedString::from(
                    "Chưa tìm thấy cửa sổ Viber đang mở. Hãy bật Viber trước rồi bấm lại.",
                ));
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_toast_click(move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            ui.set_toast_visible(false);
            let (app_opt, file_opt) = {
                let mut st = st_c.borrow_mut();
                (st.toast_action_app.take(), st.toast_action_file.take())
            };
            if let Some(app_id) = app_opt {
                switch_app(ui_w.clone(), st_c.clone(), &app_id);
            } else if let Some((path, inline)) = file_opt {
                if inline {
                    ui.invoke_view_download(SharedString::from(path));
                } else {
                    open_external(&path);
                }
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        ui.on_toast_dismiss(move || {
            if let Some(ui) = ui_w.upgrade() {
                ui.set_toast_visible(false);
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_cmd_palette(move || {
            if let Some(ui) = ui_w.upgrade() {
                let st = st_c.borrow();
                ui.set_cmd_query(SharedString::from(""));
                let filtered = build_app_rows(&st, "");
                ui.set_filtered_apps(ModelRc::from(Rc::new(VecModel::from(filtered))));
                ui.set_cmd_modal_open(true);
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        ui.on_shortcut(move |n| {
            let Some(ui) = ui_w.upgrade() else { return; };
            if let Some(app) = ui.get_apps().row_data((n - 1).max(0) as usize) {
                ui.invoke_switch_app(app.id);
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_cmd_filter_changed(move |q| {
            if let Some(ui) = ui_w.upgrade() {
                let st = st_c.borrow();
                let filtered = build_app_rows(&st, q.as_str());
                ui.set_filtered_apps(ModelRc::from(Rc::new(VecModel::from(filtered))));
            }
        });
    }

    // --- 1s Timer: Native VN/UTC clocks + smooth BRF countdown + toast auto-hide ---
    let clock_timer = Timer::default();
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        clock_timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            update_festival(&ui);
            let (vn, utc) = format_clocks();
            ui.set_clock_vn(SharedString::from(vn));
            ui.set_clock_utc(SharedString::from(utc));
            let st = st_c.borrow();
            update_brf_ui(&ui, &st.brf_target);
            if ui.get_toast_visible() && st.toast_hide_at_ms > 0 && now_ms() >= st.toast_hide_at_ms {
                ui.set_toast_visible(false);
            }
        });
    }

    // --- 150ms Timer: Sync WebView2 bounds on resize & hide WebView2 when Slint modal is open ---
    let layout_timer = Timer::default();
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        layout_timer.start(TimerMode::Repeated, Duration::from_millis(150), move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            // Người dùng bấm vào popup của Windows: đưa app lên trước và mở đúng tab.
            #[cfg(target_os = "windows")]
            if let Some(app_id) = win_notify::take_click() {
                win_notify::bring_to_front(get_hwnd(ui.window()));
                if st_c.borrow().current_session.is_some() {
                    switch_app(ui_w.clone(), st_c.clone(), &app_id);
                }
            }
            let mut st = st_c.borrow_mut();
            if st.current_session.is_none() {
                return;
            }
            let overlay_open = ui.get_add_modal_open()
                || ui.get_cmd_modal_open()
                || ui.get_active_native_view().as_str() != "none";

            if overlay_open != st.last_wv_hidden_for_overlay {
                st.last_wv_hidden_for_overlay = overlay_open;
                if overlay_open {
                    hide_all_webviews(&st);
                } else if st.active_item_id == "viber" && st.viber_hwnd != 0 {
                    #[cfg(target_os = "windows")]
                    {
                        let (x, y, w, h) = content_dims(ui.window(), st.collapsed);
                        win_embed::set_child_bounds(st.viber_hwnd, x, y, w, h);
                        win_embed::set_child_visible(st.viber_hwnd, true);
                    }
                } else if let Some(wv) = st.tabs.get(&st.active_wv_key) {
                    let _ = wv.set_bounds(content_rect(ui.window(), st.collapsed));
                    let _ = wv.set_visible(true);
                }
            }

            if !overlay_open {
                let dims = content_dims(ui.window(), st.collapsed);
                if dims != st.last_bounds {
                    st.last_bounds = dims;
                    if st.active_item_id == "viber" && st.viber_hwnd != 0 {
                        #[cfg(target_os = "windows")]
                        win_embed::set_child_bounds(st.viber_hwnd, dims.0, dims.1, dims.2, dims.3);
                    } else if let Some(wv) = st.tabs.get(&st.active_wv_key) {
                        let _ = wv.set_bounds(Rect {
                            position: PhysicalPosition::new(dims.0, dims.1).into(),
                            size: PhysicalSize::new(dims.2 as u32, dims.3 as u32).into(),
                        });
                    }
                }
            }
        });
    }

    // --- 4s Timer: Poll Viber unread count from window title ---
    let viber_timer = Timer::default();
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        viber_timer.start(TimerMode::Repeated, Duration::from_secs(4), move || {
            #[cfg(target_os = "windows")]
            {
                let Some(ui) = ui_w.upgrade() else { return; };
                let mut st = st_c.borrow_mut();
                if st.current_session.is_none() {
                    return;
                }
                // Đọc số tin chưa đọc kể cả khi Viber không được nhúng (chạy nền / thu xuống khay).
                let embedded = (st.viber_hwnd != 0 && win_embed::is_valid(st.viber_hwnd))
                    .then(|| win_embed::window_title(st.viber_hwnd));
                let Some(title) = embedded.or_else(win_embed::viber_process_title) else { return; };
                ui.set_viber_status(SharedString::from(format!("Đang theo dõi Viber. Tiêu đề cửa sổ: “{}”", title)));
                let count = parse_title_count(&title);
                let prev = *st.unread.get("viber").unwrap_or(&0);
                let watching = st.active_item_id == "viber" && st.viber_hwnd != 0 && app_in_foreground(&ui);
                if count != prev {
                    if count > 0 && !watching {
                        st.unread.insert("viber".into(), count);
                    } else {
                        st.unread.remove("viber");
                    }
                    if count > prev && !watching {
                        let head = format!("Viber · {} tin chưa đọc", count);
                        st.toast_action_app = Some("viber".into());
                        st.toast_action_file = None;
                        show_toast_banner(&ui, &mut st, "#9B8CFF", &head, "Bấm để mở");
                        desktop_popup(&ui, "viber", &head, "Bấm để mở");
                    }
                    sync_ui_lists(&ui, &st);
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = (&ui_w, &st_c);
            }
        });
    }

    let _ = ui.run();

    #[cfg(target_os = "windows")]

    win_notify::remove();

    // Cleanly detach Viber when main window closes
    #[cfg(target_os = "windows")]
    {
        let st = state.borrow();
        if st.viber_hwnd != 0 {
            win_embed::detach_child(st.viber_hwnd, st.viber_orig_style);
        }
    }
}
