#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde::{Deserialize, Serialize};
use slint::{Color, ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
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

const SIDEBAR_OPEN_W: f64 = 240.0;
const SIDEBAR_CLOSED_W: f64 = 64.0;
const EDGE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

const DSP_ASST_HTML: &str = include_str!("dsp_asst.html");
const WINDY_HTML: &str = include_str!("windy.html");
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
    flight: String,
    time: String,
    target_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CrewMember {
    role: String,
    name: String,
    badge_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FlightData {
    date: String,
    flt: String,
    reg: String,
    dep: String,
    arr: String,
    std_vn: String,
    std_utc: String,
    brf_time: String,
    brf_rule: String,
    status_kind: String,
    status_label: String,
    status_detail: String,
    aircraft: String,
    fr24_headline: String,
    fr24_meta: String,
    crew: Vec<CrewMember>,
}

#[derive(Debug, Clone)]
struct PibData {
    flt: String,
    std_vn: String,
    date: String,
    dep: String,
    arr: String,
    ofp_ok: bool,
    gd_ok: bool,
    pib_ok: bool,
    met_ok: bool,
}

#[derive(Debug, Clone)]
struct ActivityEntry {
    time: String,
    msg: String,
    level: String,
}

struct AppState {
    port: u16,
    web_context: WebContext,
    current_session: Option<SessionData>,
    apps: Vec<AppItem>,
    active_item_id: String,
    active_wv_key: String,
    unread: HashMap<String, u32>,
    downloads: Vec<DownloadedFile>,
    collapsed: bool,
    light_mode: bool,
    tabs: HashMap<String, WebView>,
    viber_hwnd: isize,
    viber_orig_style: isize,
    brf_target: Option<BrfTarget>,
    toast_action_app: Option<String>,
    toast_action_file: Option<(String, bool)>,
    toast_hide_at_ms: i64,
    last_bounds: (i32, i32, i32, i32),
    last_wv_hidden_for_overlay: bool,

    // Native dashboard state
    flights: Vec<FlightData>,
    selected_flt: String,
    dsp_station: String,
    dsp_search: String,
    dsp_crew_mode: String,
    pib_items: Vec<PibData>,
    pib_filter: String,
    pib_search: String,
    pib_activity: Vec<ActivityEntry>,
}

thread_local! {
    static APP_STATE: RefCell<Option<Rc<RefCell<AppState>>>> = const { RefCell::new(None) };
}

fn with_state<F: FnOnce(&Rc<RefCell<AppState>>)>(f: F) {
    let rc_opt = APP_STATE.with(|slot| slot.borrow().clone());
    if let Some(rc) = rc_opt {
        f(&rc);
    }
}

#[allow(dead_code)]
fn sample_flights() -> Vec<FlightData> {
    let default_crew = || vec![
        CrewMember { role: "CP+".into(), name: "NGUYEN MINH TUAN".into(), badge_kind: "cp".into() },
        CrewMember { role: "FO".into(), name: "LE HOANG NAM".into(), badge_kind: "fo".into() },
        CrewMember { role: "CM".into(), name: "TRAN THI LAN".into(), badge_kind: "cm".into() },
        CrewMember { role: "CA1".into(), name: "PHAM THUY LINH".into(), badge_kind: "ca".into() },
        CrewMember { role: "CA2".into(), name: "VO QUOC KHANH".into(), badge_kind: "ca".into() },
        CrewMember { role: "CA3".into(), name: "DOAN NGOC ANH".into(), badge_kind: "ca".into() },
    ];
    vec![
        FlightData {
            date: "25/12/2026".into(), flt: "9G808".into(), reg: "VN-A969".into(),
            dep: "PQC".into(), arr: "SGN".into(), std_vn: "07:30".into(), std_utc: "00:30Z".into(),
            brf_time: "06:05".into(), brf_rule: "-1h25".into(),
            status_kind: "airborne".into(), status_label: "AIRBORNE".into(),
            status_detail: "Còn 24p · ETA 08:35 ICT".into(), aircraft: "A321neo".into(),
            fr24_headline: "Còn 24p · ETA 08:35 ICT".into(),
            fr24_meta: "FL340 · 462 KT · FR24".into(), crew: default_crew(),
        },
        FlightData {
            date: "25/12/2026".into(), flt: "9G452".into(), reg: "VN-A901".into(),
            dep: "SGN".into(), arr: "PQC".into(), std_vn: "09:15".into(), std_utc: "02:15Z".into(),
            brf_time: "07:50".into(), brf_rule: "-1h25".into(),
            status_kind: "landed".into(), status_label: "LANDED".into(),
            status_detail: "Đã đáp 10:18 ICT".into(), aircraft: "A321neo".into(),
            fr24_headline: "Đã hạ cánh · Block-on 10:18".into(),
            fr24_meta: "Gate 4 · PQC".into(),
            crew: vec![
                CrewMember { role: "CP+".into(), name: "HOANG ANH DUC".into(), badge_kind: "cp".into() },
                CrewMember { role: "FO".into(), name: "NGO THANH DAT".into(), badge_kind: "fo".into() },
                CrewMember { role: "CM".into(), name: "BUI MY LINH".into(), badge_kind: "cm".into() },
            ],
        },
        FlightData {
            date: "25/12/2026".into(), flt: "9G454".into(), reg: "VN-A902".into(),
            dep: "PQC".into(), arr: "HAN".into(), std_vn: "10:40".into(), std_utc: "03:40Z".into(),
            brf_time: "09:15".into(), brf_rule: "-1h25".into(),
            status_kind: "approaching".into(), status_label: "APPROACHING".into(),
            status_detail: "Còn 09p · ETA 12:48 ICT".into(), aircraft: "A321neo".into(),
            fr24_headline: "Đang tiếp cận · RWY 11R".into(),
            fr24_meta: "FL090 · 245 KT · FR24".into(), crew: default_crew(),
        },
        FlightData {
            date: "25/12/2026".into(), flt: "9G308".into(), reg: "VN-A905".into(),
            dep: "PQC".into(), arr: "DAD".into(), std_vn: "11:55".into(), std_utc: "04:55Z".into(),
            brf_time: "10:30".into(), brf_rule: "-1h25".into(),
            status_kind: "delay".into(), status_label: "DELAY".into(),
            status_detail: "ETD 12:15 (+20p)".into(), aircraft: "A320".into(),
            fr24_headline: "Chậm +20p · Chờ Slot ATC".into(),
            fr24_meta: "ETD 12:15 ICT · PQC".into(), crew: default_crew(),
        },
        FlightData {
            date: "25/12/2026".into(), flt: "9G412".into(), reg: "VN-A906".into(),
            dep: "PQC".into(), arr: "CXR".into(), std_vn: "13:20".into(), std_utc: "06:20Z".into(),
            brf_time: "11:55".into(), brf_rule: "-1h25".into(),
            status_kind: "scheduled".into(), status_label: "SCHEDULED".into(),
            status_detail: "STD 13:20 ICT".into(), aircraft: "A320".into(),
            fr24_headline: "Theo kế hoạch · STD 13:20".into(),
            fr24_meta: "Nội địa (-1h25 BRF)".into(), crew: default_crew(),
        },
        FlightData {
            date: "25/12/2026".into(), flt: "9G516".into(), reg: "VN-A969".into(),
            dep: "PQC".into(), arr: "HKG".into(), std_vn: "14:50".into(), std_utc: "07:50Z".into(),
            brf_time: "13:10".into(), brf_rule: "-1h40".into(),
            status_kind: "scheduled".into(), status_label: "SCHEDULED".into(),
            status_detail: "STD 14:50 ICT (QT -1h40)".into(), aircraft: "A321neo".into(),
            fr24_headline: "Quốc tế · BRF 13:10 (-1h40)".into(),
            fr24_meta: "VVPQ → VHHH · EET 02:35".into(), crew: default_crew(),
        },
        FlightData {
            date: "25/12/2026".into(), flt: "9G620".into(), reg: "VN-A909".into(),
            dep: "PQC".into(), arr: "ICN".into(), std_vn: "17:15".into(), std_utc: "10:15Z".into(),
            brf_time: "15:35".into(), brf_rule: "-1h40".into(),
            status_kind: "scheduled".into(), status_label: "SCHEDULED".into(),
            status_detail: "STD 17:15 ICT (QT -1h40)".into(), aircraft: "A321neo".into(),
            fr24_headline: "Quốc tế · BRF 15:35 (-1h40)".into(),
            fr24_meta: "VVPQ → RKSI · EET 05:10".into(), crew: default_crew(),
        },
    ]
}

fn sample_pib() -> Vec<PibData> {
    vec![
        PibData { flt: "9G808".into(), std_vn: "07:30".into(), date: "25/12/2026".into(), dep: "PQC".into(), arr: "SGN".into(), ofp_ok: true, gd_ok: true, pib_ok: true, met_ok: true },
        PibData { flt: "9G452".into(), std_vn: "09:15".into(), date: "25/12/2026".into(), dep: "SGN".into(), arr: "PQC".into(), ofp_ok: true, gd_ok: true, pib_ok: true, met_ok: true },
        PibData { flt: "9G454".into(), std_vn: "10:40".into(), date: "25/12/2026".into(), dep: "PQC".into(), arr: "HAN".into(), ofp_ok: true, gd_ok: true, pib_ok: true, met_ok: false },
        PibData { flt: "9G308".into(), std_vn: "11:55".into(), date: "25/12/2026".into(), dep: "PQC".into(), arr: "DAD".into(), ofp_ok: true, gd_ok: false, pib_ok: false, met_ok: true },
        PibData { flt: "9G412".into(), std_vn: "13:20".into(), date: "25/12/2026".into(), dep: "PQC".into(), arr: "CXR".into(), ofp_ok: true, gd_ok: true, pib_ok: true, met_ok: true },
        PibData { flt: "9G516".into(), std_vn: "14:50".into(), date: "25/12/2026".into(), dep: "PQC".into(), arr: "HKG".into(), ofp_ok: false, gd_ok: true, pib_ok: true, met_ok: false },
        PibData { flt: "9G620".into(), std_vn: "17:15".into(), date: "25/12/2026".into(), dep: "PQC".into(), arr: "ICN".into(), ofp_ok: true, gd_ok: true, pib_ok: true, met_ok: true },
    ]
}

fn sample_activity() -> Vec<ActivityEntry> {
    vec![
        ActivityEntry { time: "07:05:12".into(), msg: "Đã quét SharePoint: 7 chuyến bay (4/7 đủ bộ).".into(), level: "info".into() },
        ActivityEntry { time: "07:04:50".into(), msg: "9G308 (DAD): Thiếu GD và PIB/NOTAM.".into(), level: "warn".into() },
        ActivityEntry { time: "07:04:48".into(), msg: "9G516 (HKG): Thiếu OFP và MET/WX.".into(), level: "bad".into() },
        ActivityEntry { time: "07:04:45".into(), msg: "9G454 (HAN): Thiếu MET/WX.".into(), level: "warn".into() },
        ActivityEntry { time: "07:04:40".into(), msg: "9G808, 9G452, 9G412, 9G620: Đủ bộ 4/4.".into(), level: "ok".into() },
    ]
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
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/");
                let (status, body): (&str, &[u8]) = match path {
                    "/dsp_asst.html" | "/" => ("200 OK", DSP_ASST_HTML.as_bytes()),
                    "/windy.html" => ("200 OK", WINDY_HTML.as_bytes()),
                    "/ai_assistant.html" => ("200 OK", AI_HTML.as_bytes()),
                    _ => ("404 Not Found", b"Not Found"),
                };
                let header = format!(
                    "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
                    status,
                    body.len()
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
fn last_flights_path() -> PathBuf { data_dir().join("last_flights.json") }
fn load_last_flights() -> Vec<FlightData> {
    fs::read_to_string(last_flights_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
fn save_last_flights(rows: &[FlightData]) {
    if let Ok(json) = serde_json::to_string(rows) {
        let _ = fs::write(last_flights_path(), json);
    }
}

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
    let mut apps = vec![
        AppItem {
            id: "dsp_filter".into(), name: "Lọc chuyến bay".into(), subtitle: "DATE · FLT · BRF · CP+".into(),
            color: "#E30613".into(), group: "dsp".into(), url: String::new(),
            kind: "dsp".into(), dsp_page: Some("filter".into()), removable: false,
        },
        AppItem {
            id: "schedule_web".into(), name: "Lịch trực OCD".into(), subtitle: "Web lịch & Đăng ký off".into(),
            color: "#D97706".into(), group: "dsp".into(),
            url: "https://dispatchpqc.github.io/crewlist-dsp-asst/schedule.html".into(),
            kind: "url".into(), dsp_page: None, removable: false,
        },
    ];
    if role == "admin" {
        apps.push(AppItem {
            id: "dsp_print".into(), name: "Check Route / In".into(), subtitle: "Tài liệu chuyến bay".into(),
            color: "#DC2626".into(), group: "dsp".into(), url: String::new(),
            kind: "dsp".into(), dsp_page: Some("print".into()), removable: false,
        });
        apps.push(AppItem {
            id: "dsp_ofp".into(), name: "In OFP".into(), subtitle: "Operational Flight Plan".into(),
            color: "#BE123C".into(), group: "dsp".into(), url: String::new(),
            kind: "dsp".into(), dsp_page: Some("ofp".into()), removable: false,
        });
        apps.push(AppItem {
            id: "dsp_pib".into(), name: "Check PIB / MET".into(), subtitle: "OFP · GD · PIB · MET".into(),
            color: "#D97706".into(), group: "dsp".into(), url: String::new(),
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
            id: "teams".into(), name: "Microsoft Teams".into(), subtitle: "Chat & điều hành ca".into(),
            color: "#5B5FC7".into(), group: "comm".into(), url: "https://teams.microsoft.com/v2/".into(),
            kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "viber".into(), name: "Viber Desktop".into(), subtitle: "Win32 Native Host".into(),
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
            id: "ai".into(), name: "AI Offline".into(), subtitle: "Quy trình · MET · Mail".into(),
            color: "#9B1C1C".into(), group: "tools".into(), url: String::new(),
            kind: "ai".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "downloads".into(), name: "Tệp đã tải".into(), subtitle: "PDF / OFP / Briefing".into(),
            color: "#15803D".into(), group: "files".into(), url: String::new(),
            kind: "downloads".into(), dsp_page: None, removable: false,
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
    format!("file:///{}", path.replace('\\', "/").replace(' ', "%20"))
}
fn open_external(path: &str) {
    let _ = Command::new("cmd").args(["/C", "start", "", path]).spawn();
}

fn parse_hex_color(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(0xE3);
        let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(0x06);
        let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(0x13);
        Color::from_rgb_u8(r, g, b)
    } else {
        Color::from_rgb_u8(0xE3, 0x06, 0x13)
    }
}

fn group_title(group: &str) -> &'static str {
    match group {
        "dsp" => "DSP OPERATIONS",
        "comm" => "COMMUNICATIONS",
        "tools" => "RADAR · MET · TOOLS",
        "files" => "FILES",
        _ => "CUSTOM APPS",
    }
}

fn app_glyph(app: &AppItem) -> &'static str {
    match app.id.as_str() {
        "dsp_filter" => "FLT",
        "schedule_web" => "RST",
        "dsp_print" => "PRT",
        "dsp_ofp" => "OFP",
        "dsp_pib" => "MET",
        "outlook" => "M",
        "teams" => "T",
        "viber" => "V",
        "sharepoint" => "SP",
        "fr24" => "FR",
        "windy" => "W",
        "youtube" => "YT",
        "ai" => "AI",
        "downloads" => "DL",
        _ => "APP",
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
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
                            window.ipc.postMessage(JSON.stringify({{ cmd: 'unread', id: '{app_id}', count: c, title: lastTitle }}));
                        }}
                    }} catch (e) {{}}
                }}
            }}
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
            function readCount() {{
                const t = document.title || '';
                const m1 = t.match(/[\(\[]\s*(\d+)\s*[\)\]]/);
                if (m1) return parseInt(m1[1], 10);
                if (typeof appBadgeCount === 'number' && appBadgeCount >= 0) return appBadgeCount;
                return 0;
            }}
            function check() {{
                try {{ emit(readCount(), document.title || ''); }} catch (e) {{}}
            }}
            setInterval(check, 2500);
            setTimeout(check, 2000);
        }})();"#,
        app_id = app_id
    )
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
        let key = tab_webview_key(app);
        let is_live = state.tabs.contains_key(&key)
            || (app.kind == "viber" && state.viber_hwnd != 0);
        let unread = *state.unread.get(&app.id).unwrap_or(&0) as i32;
        let shortcut = if idx < 9 { format!("{}", idx + 1) } else { String::new() };
        rows.push(AppRow {
            id: SharedString::from(app.id.as_str()),
            name: SharedString::from(app.name.as_str()),
            subtitle: SharedString::from(app.subtitle.as_str()),
            group: SharedString::from(app.group.as_str()),
            group_title: SharedString::from(group_title(&app.group)),
            show_group_header: show_hdr,
            shortcut: SharedString::from(shortcut),
            glyph: SharedString::from(app_glyph(app)),
            accent: parse_hex_color(&app.color),
            is_active: app.id == state.active_item_id,
            is_live,
            unread,
            removable: app.removable,
        });
    }
    rows
}

fn sync_dsp_dashboard(ui: &AppWindow, state: &AppState) {
    let q = state.dsp_search.trim().to_lowercase();
    let st_filter = state.dsp_station.as_str();

    let mut total = 0;
    let mut airborne = 0;
    let mut landed = 0;
    let mut delay = 0;
    let mut rows = Vec::new();
    let mut selected_data: Option<&FlightData> = None;

    for f in &state.flights {
        if st_filter != "ALL" && f.dep != st_filter && f.arr != st_filter {
            continue;
        }
        if !q.is_empty()
            && !f.flt.to_lowercase().contains(&q)
            && !f.reg.to_lowercase().contains(&q)
            && !f.dep.to_lowercase().contains(&q)
            && !f.arr.to_lowercase().contains(&q)
        {
            continue;
        }
        total += 1;
        match f.status_kind.as_str() {
            "airborne" | "approaching" => airborne += 1,
            "landed" => landed += 1,
            "delay" => delay += 1,
            _ => {}
        }
        let is_sel = f.flt == state.selected_flt;
        if is_sel {
            selected_data = Some(f);
        }
        rows.push(FlightRow {
            date: SharedString::from(f.date.as_str()),
            flt: SharedString::from(f.flt.as_str()),
            reg: SharedString::from(f.reg.as_str()),
            dep: SharedString::from(f.dep.as_str()),
            arr: SharedString::from(f.arr.as_str()),
            std_vn: SharedString::from(f.std_vn.as_str()),
            std_utc: SharedString::from(f.std_utc.as_str()),
            brf_time: SharedString::from(f.brf_time.as_str()),
            brf_rule: SharedString::from(f.brf_rule.as_str()),
            status_kind: SharedString::from(f.status_kind.as_str()),
            status_label: SharedString::from(f.status_label.as_str()),
            status_detail: SharedString::from(f.status_detail.as_str()),
            aircraft: SharedString::from(f.aircraft.as_str()),
            fr24_headline: SharedString::from(f.fr24_headline.as_str()),
            fr24_meta: SharedString::from(f.fr24_meta.as_str()),
            is_selected: is_sel,
        });
    }

    ui.set_kpi_total_flt(SharedString::from(total.to_string()));
    ui.set_kpi_airborne(SharedString::from(airborne.to_string()));
    ui.set_kpi_landed(SharedString::from(landed.to_string()));
    ui.set_kpi_delay(SharedString::from(delay.to_string()));
    ui.set_flights(ModelRc::from(Rc::new(VecModel::from(rows))));

    let sel = selected_data.or_else(|| state.flights.first());
    if let Some(f) = sel {
        ui.set_sel_flt(SharedString::from(f.flt.as_str()));
        ui.set_sel_reg(SharedString::from(f.reg.as_str()));
        ui.set_sel_route(SharedString::from(format!("{} -> {}", f.dep, f.arr)));
        ui.set_sel_aircraft(SharedString::from(f.aircraft.as_str()));
        ui.set_sel_status_kind(SharedString::from(f.status_kind.as_str()));
        ui.set_sel_status_label(SharedString::from(f.status_label.as_str()));
        ui.set_sel_fr24_headline(SharedString::from(f.fr24_headline.as_str()));
        ui.set_sel_fr24_meta(SharedString::from(f.fr24_meta.as_str()));
        ui.set_sel_std_pair(SharedString::from(format!("{} / {}", f.std_utc, f.std_vn)));
        ui.set_sel_brf_pair(SharedString::from(format!("{} ({})", f.brf_time, f.brf_rule)));
        ui.set_sel_crew_title(SharedString::from(format!("DANH SÁCH TỔ BAY ({})", f.crew.len())));
        let crew_rows: Vec<CrewRow> = f
            .crew
            .iter()
            .map(|c| CrewRow {
                role: SharedString::from(c.role.as_str()),
                name: SharedString::from(c.name.as_str()),
                badge_kind: SharedString::from(c.badge_kind.as_str()),
            })
            .collect();
        ui.set_sel_crew(ModelRc::from(Rc::new(VecModel::from(crew_rows))));
    } else {
        ui.set_sel_flt(SharedString::from("--"));
        ui.set_sel_reg(SharedString::from(""));
        ui.set_sel_route(SharedString::from("Chưa chọn chuyến bay"));
        ui.set_sel_aircraft(SharedString::from("—"));
        ui.set_sel_status_kind(SharedString::from("scheduled"));
        ui.set_sel_status_label(SharedString::from("WAITING"));
        ui.set_sel_fr24_headline(SharedString::from("Bấm 'Chọn Crewlist' để nạp Excel"));
        ui.set_sel_fr24_meta(SharedString::from("Hỗ trợ .xlsx · .xls · .csv"));
        ui.set_sel_std_pair(SharedString::from("-- / --"));
        ui.set_sel_brf_pair(SharedString::from("--"));
        ui.set_sel_crew_title(SharedString::from("DANH SÁCH TỔ BAY (0)"));
        ui.set_sel_crew(ModelRc::from(Rc::new(VecModel::<CrewRow>::default())));
    }
}

fn sync_pib_dashboard(ui: &AppWindow, state: &AppState) {
    let total = state.pib_items.len();
    let mut full = 0;
    let mut no_ofp = 0;
    let mut no_gd = 0;
    let mut no_pib = 0;
    let mut no_met = 0;

    let q_tokens: Vec<String> = state
        .pib_search
        .to_lowercase()
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();

    let mut rows = Vec::new();
    for p in &state.pib_items {
        let count = (p.ofp_ok as u8) + (p.gd_ok as u8) + (p.pib_ok as u8) + (p.met_ok as u8);
        if count == 4 { full += 1; }
        if !p.ofp_ok { no_ofp += 1; }
        if !p.gd_ok { no_gd += 1; }
        if !p.pib_ok { no_pib += 1; }
        if !p.met_ok { no_met += 1; }

        let flt_low = p.flt.to_lowercase();
        if !q_tokens.is_empty() && !q_tokens.iter().any(|tok| flt_low.contains(tok)) {
            continue;
        }
        let pass = match state.pib_filter.as_str() {
            "missing" => count < 4,
            "ok" => count == 4,
            "no-ofp" => !p.ofp_ok,
            "no-gd" => !p.gd_ok,
            "no-pib" => !p.pib_ok,
            "no-met" => !p.met_ok,
            _ => true,
        };
        if !pass {
            continue;
        }
        let score_level = if count == 4 { "full" } else if count == 3 { "warn" } else { "bad" };
        rows.push(PibRow {
            flt: SharedString::from(p.flt.as_str()),
            std_vn: SharedString::from(p.std_vn.as_str()),
            date: SharedString::from(p.date.as_str()),
            dep: SharedString::from(p.dep.as_str()),
            arr: SharedString::from(p.arr.as_str()),
            ofp_ok: p.ofp_ok,
            gd_ok: p.gd_ok,
            pib_ok: p.pib_ok,
            met_ok: p.met_ok,
            score_text: SharedString::from(format!("{}/4", count)),
            score_level: SharedString::from(score_level),
        });
    }

    ui.set_pib_kpi_total(SharedString::from(total.to_string()));
    ui.set_pib_kpi_full(SharedString::from(full.to_string()));
    ui.set_pib_kpi_no_ofp(SharedString::from(no_ofp.to_string()));
    ui.set_pib_kpi_no_gd(SharedString::from(no_gd.to_string()));
    ui.set_pib_kpi_no_pib(SharedString::from(no_pib.to_string()));
    ui.set_pib_kpi_no_met(SharedString::from(no_met.to_string()));
    ui.set_pib_rows(ModelRc::from(Rc::new(VecModel::from(rows))));

    let acts: Vec<ActivityRow> = state
        .pib_activity
        .iter()
        .map(|a| ActivityRow {
            time: SharedString::from(a.time.as_str()),
            msg: SharedString::from(a.msg.as_str()),
            level: SharedString::from(a.level.as_str()),
        })
        .collect();
    ui.set_pib_activity(ModelRc::from(Rc::new(VecModel::from(acts))));
}

fn sync_ui_lists(ui: &AppWindow, state: &AppState) {
    let rows = build_app_rows(state, "");
    ui.set_apps(ModelRc::from(Rc::new(VecModel::from(rows))));
    let q = ui.get_cmd_query();
    let filtered = build_app_rows(state, q.as_str());
    ui.set_filtered_apps(ModelRc::from(Rc::new(VecModel::from(filtered))));

    let dls: Vec<DownloadRow> = state
        .downloads
        .iter()
        .map(|d| DownloadRow {
            name: SharedString::from(d.name.as_str()),
            path: SharedString::from(d.path.as_str()),
            is_inline: is_inline_viewable(&d.name),
        })
        .collect();
    ui.set_downloads(ModelRc::from(Rc::new(VecModel::from(dls))));

    if let Some(ref s) = state.current_session {
        let dname = if s.display_name.is_empty() { s.username.as_str() } else { s.display_name.as_str() };
        let initial = dname.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "U".into());
        ui.set_display_name(SharedString::from(dname));
        ui.set_user_initial(SharedString::from(initial));
        ui.set_user_role(SharedString::from(s.role.as_str()));
        ui.set_username(SharedString::from(s.username.as_str()));
    }
}

fn show_toast_banner(
    ui: &AppWindow,
    state: &mut AppState,
    icon: &str,
    hex_color: &str,
    title: &str,
    msg: &str,
) {
    ui.set_toast_icon(SharedString::from(icon));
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
                ("NOW".to_string(), "urgent")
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
            let st = if diff_s <= 1800 { "urgent" } else { "warn" };
            (txt, st)
        };
        ui.set_brf_state(SharedString::from(state_str));
        ui.set_brf_text(SharedString::from(format!("BRF {}: {}", t.time, t.flight)));
        ui.set_brf_countdown(SharedString::from(countdown));
        ui.set_brf_flight(SharedString::from(t.flight.as_str()));
    } else {
        ui.set_brf_state(SharedString::from("warn"));
        ui.set_brf_text(SharedString::from("BRF: 2 cảnh báo"));
        ui.set_brf_countdown(SharedString::from("06:05"));
        ui.set_brf_flight(SharedString::from("9G808"));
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

fn create_tab_webview(
    ui_weak: slint::Weak<AppWindow>,
    state_rc: Rc<RefCell<AppState>>,
    window: &slint::Window,
    app: &AppItem,
    username: &str,
    port: u16,
    collapsed: bool,
) -> Option<WebView> {
    let rect = content_rect(window, collapsed);
    let target_url = match app.kind.as_str() {
        "dsp" => format!(
            "http://127.0.0.1:{}/dsp_asst.html?u={}&page={}",
            port,
            username,
            app.dsp_page.as_deref().unwrap_or("filter")
        ),
        "windy" => format!("http://127.0.0.1:{}/windy.html", port),
        "ai" => format!("http://127.0.0.1:{}/ai_assistant.html", port),
        _ => app.url.clone(),
    };

    let dl_ui = ui_weak.clone();
    let mut st_mut = state_rc.borrow_mut();
    let mut builder = WebViewBuilder::with_web_context(&mut st_mut.web_context)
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
                    let p_str = p.to_string_lossy().to_string();
                    let ui_c = dl_ui.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        with_state(|st_c| {
                            if let Some(ui) = ui_c.upgrade() {
                                let mut st = st_c.borrow_mut();
                                st.downloads.insert(0, DownloadedFile { name: name.clone(), path: p_str.clone() });
                                st.toast_action_app = None;
                                st.toast_action_file = Some((p_str, is_inline_viewable(&name)));
                                show_toast_banner(&ui, &mut st, "↓", "#15803D", "Đã tải xong tệp", &name);
                                sync_ui_lists(&ui, &st);
                            }
                        });
                    });
                }
            }
        });

    if app.kind == "dsp" {
        let brf_ui = ui_weak.clone();
        builder = builder.with_ipc_handler(move |req| {
            let body = req.body().clone();
            let ui_c = brf_ui.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
                    if cmd == "brf_update" {
                        let parsed = v.get("next").and_then(|n| {
                            if n.is_null() { return None; }
                            let target_ms = n.get("targetMs").and_then(|x| x.as_i64())
                                .or_else(|| n.get("targetMs").and_then(|x| x.as_f64()).map(|f| f as i64))?;
                            Some(BrfTarget {
                                flight: n.get("flight").and_then(|x| x.as_str()).unwrap_or("BRF").to_string(),
                                time: n.get("time").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                target_ms,
                            })
                        });
                        with_state(|st_c| {
                            if let Some(ui) = ui_c.upgrade() {
                                let mut st = st_c.borrow_mut();
                                st.brf_target = parsed;
                                update_brf_ui(&ui, &st.brf_target);
                            }
                        });
                    } else if cmd == "flights_update" {
                        let mode = v.get("mode").and_then(|x| x.as_str()).unwrap_or("CP+").to_string();
                        if let Some(arr) = v.get("rows").and_then(|x| x.as_array()) {
                            let mut parsed_rows = Vec::with_capacity(arr.len());
                            for r in arr {
                                let crew_vec: Vec<CrewMember> = r.get("crew").and_then(|x| x.as_array()).map(|ca| {
                                    ca.iter().map(|c| CrewMember {
                                        role: c.get("role").and_then(|x| x.as_str()).unwrap_or("CRW").to_string(),
                                        name: c.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                        badge_kind: c.get("badge_kind").and_then(|x| x.as_str()).unwrap_or("ca").to_string(),
                                    }).collect()
                                }).unwrap_or_default();
                                parsed_rows.push(FlightData {
                                    date: r.get("date").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    flt: r.get("flt").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    reg: r.get("reg").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    dep: r.get("dep").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    arr: r.get("arr").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    std_vn: r.get("std_vn").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    std_utc: r.get("std_utc").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    brf_time: r.get("brf_time").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    brf_rule: r.get("brf_rule").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    status_kind: r.get("status_kind").and_then(|x| x.as_str()).unwrap_or("scheduled").to_string(),
                                    status_label: r.get("status_label").and_then(|x| x.as_str()).unwrap_or("SCHEDULED").to_string(),
                                    status_detail: r.get("status_detail").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                    aircraft: r.get("aircraft").and_then(|x| x.as_str()).unwrap_or("A321neo").to_string(),
                                    fr24_headline: format!("STD {} · {}", r.get("std_vn").and_then(|x| x.as_str()).unwrap_or(""), r.get("status_detail").and_then(|x| x.as_str()).unwrap_or("")),
                                    fr24_meta: format!("{} → {} · {}", r.get("dep").and_then(|x| x.as_str()).unwrap_or(""), r.get("arr").and_then(|x| x.as_str()).unwrap_or(""), r.get("reg").and_then(|x| x.as_str()).unwrap_or("")),
                                    crew: crew_vec,
                                });
                            }
                            if !parsed_rows.is_empty() {
                                save_last_flights(&parsed_rows);
                                with_state(|st_c| {
                                    if let Some(ui) = ui_c.upgrade() {
                                        let mut st = st_c.borrow_mut();
                                        let count = parsed_rows.len();
                                        st.selected_flt = parsed_rows[0].flt.clone();
                                        st.pib_items = parsed_rows.iter().map(|f| PibData {
                                            flt: f.flt.clone(),
                                            std_vn: f.std_vn.clone(),
                                            date: f.date.clone(),
                                            dep: f.dep.clone(),
                                            arr: f.arr.clone(),
                                            ofp_ok: false, gd_ok: false, pib_ok: false, met_ok: false,
                                        }).collect();
                                        st.flights = parsed_rows;
                                        st.dsp_crew_mode = mode.clone();
                                        ui.set_dsp_crew_mode(SharedString::from(mode.as_str()));
                                        ui.set_dsp_using_live_data(true);
                                        sync_dsp_dashboard(&ui, &st);
                                        sync_pib_dashboard(&ui, &st);
                                        show_toast_banner(&ui, &mut st, "FLT", "#15803D", "Đã nạp Excel Crewlist", &format!("{} chuyến bay ({})", count, mode));
                                    }
                                });
                            }
                        }
                    }
                }
            });
        });
    } else if app.kind == "ai" {
        builder = builder.with_ipc_handler(move |req| {
            let body = req.body().clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "ready" => {
                            if let Ok(raw) = fs::read_to_string(ai_kb_path()) {
                                with_state(|st_c| {
                                    let st = st_c.borrow();
                                    if let Some(wv) = st.tabs.get("ai") {
                                        if let Ok(esc) = serde_json::to_string(&raw) {
                                            let _ = wv.evaluate_script(&format!("window.__loadKB && window.__loadKB({});", esc));
                                        }
                                    }
                                });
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
            });
        });
    } else if matches!(app.id.as_str(), "outlook" | "teams") {
        let watcher = unread_watcher_js(&app.id);
        let n_ui = ui_weak.clone();
        builder = builder
            .with_initialization_script(&watcher)
            .with_ipc_handler(move |req| {
                let body = req.body().clone();
                let ui_c = n_ui.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                        let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
                        let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
                        with_state(|st_c| {
                            if let Some(ui) = ui_c.upgrade() {
                                let mut st = st_c.borrow_mut();
                                if cmd == "unread" {
                                    let count = v.get("count").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                                    let prev = *st.unread.get(id).unwrap_or(&0);
                                    if count > 0 { st.unread.insert(id.to_string(), count); } else { st.unread.remove(id); }
                                    if count > prev && id != st.active_item_id {
                                        let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
                                        let (icon, label, bg) = match id {
                                            "outlook" => ("M", "Outlook Mail", "#0F6CBD"),
                                            "teams" => ("T", "Microsoft Teams", "#5B5FC7"),
                                            _ => ("!", "Thông báo", "#E30613"),
                                        };
                                        st.toast_action_app = Some(id.to_string());
                                        st.toast_action_file = None;
                                        show_toast_banner(&ui, &mut st, icon, bg, &format!("{} ({})", label, count), title);
                                    }
                                    sync_ui_lists(&ui, &st);
                                }
                            }
                        });
                    }
                });
            });
    }

    let wh = window.window_handle();
    builder.build_as_child(&wh).ok()
}

fn ensure_dsp_engine_hidden(ui_weak: slint::Weak<AppWindow>, state_rc: Rc<RefCell<AppState>>) {
    let Some(ui) = ui_weak.upgrade() else { return; };
    let (needs_create, username, port, collapsed) = {
        let st = state_rc.borrow();
        let Some(ref session) = st.current_session else { return; };
        (!st.tabs.contains_key("dsp"), session.username.clone(), st.port, st.collapsed)
    };
    if needs_create {
        let app = AppItem {
            id: "dsp_filter".into(),
            name: "DSP Engine".into(),
            subtitle: "Background".into(),
            color: "#E30613".into(),
            group: "dsp".into(),
            url: String::new(),
            kind: "dsp".into(),
            dsp_page: Some("filter".into()),
            removable: false,
        };
        if let Some(wv) = create_tab_webview(ui_weak, state_rc.clone(), ui.window(), &app, &username, port, collapsed) {
            let _ = wv.set_visible(false);
            state_rc.borrow_mut().tabs.insert("dsp".into(), wv);
        }
    }
}

fn open_dsp_web_engine(ui_weak: slint::Weak<AppWindow>, state_rc: Rc<RefCell<AppState>>, page: &str) {
    let Some(ui) = ui_weak.upgrade() else { return; };
    let (app_opt, username, port, collapsed) = {
        let st = state_rc.borrow();
        let Some(ref session) = st.current_session else { return; };
        let app = AppItem {
            id: format!("dsp_{}", page),
            name: "DSP Assistant".into(),
            subtitle: "Web Engine".into(),
            color: "#E30613".into(),
            group: "dsp".into(),
            url: String::new(),
            kind: "dsp".into(),
            dsp_page: Some(page.to_string()),
            removable: false,
        };
        (Some(app), session.username.clone(), st.port, st.collapsed)
    };
    let Some(app) = app_opt else { return; };
    let key = "dsp".to_string();

    ui.set_active_native_view(SharedString::from("none"));
    let needs_create = {
        let mut st = state_rc.borrow_mut();
        hide_viber(st.viber_hwnd);
        !st.tabs.contains_key(&key)
    };
    if needs_create {
        if let Some(wv) = create_tab_webview(ui_weak.clone(), state_rc.clone(), ui.window(), &app, &username, port, collapsed) {
            state_rc.borrow_mut().tabs.insert(key.clone(), wv);
        }
    }
    let mut st = state_rc.borrow_mut();
    let rect = content_rect(ui.window(), st.collapsed);
    if let Some(wv) = st.tabs.get(&key) {
        let _ = wv.set_bounds(rect);
        let _ = wv.set_visible(true);
        let _ = wv.evaluate_script(&format!("window.__workhubOpenPage && window.__workhubOpenPage('{}');", page));
    }
    st.active_wv_key = key;
    sync_ui_lists(&ui, &st);
}

fn switch_app(ui_weak: slint::Weak<AppWindow>, state_rc: Rc<RefCell<AppState>>, target_id: &str) {
    let Some(ui) = ui_weak.upgrade() else { return; };
    let (app_opt, username, port, collapsed) = {
        let st = state_rc.borrow();
        let Some(ref session) = st.current_session else { return; };
        (st.apps.iter().find(|a| a.id == target_id).cloned(), session.username.clone(), st.port, st.collapsed)
    };
    let Some(app) = app_opt else { return; };

    let key = tab_webview_key(&app);
    {
        let st = state_rc.borrow();
        hide_all_webviews(&st);
    }

    // Native Slint Views for dsp_filter, dsp_pib, downloads, viber
    if app.id == "dsp_filter" {
        let mut st = state_rc.borrow_mut();
        st.active_item_id = app.id;
        st.active_wv_key = key;
        st.unread.remove("dsp_filter");
        ui.set_active_native_view(SharedString::from("dsp_filter"));
        sync_dsp_dashboard(&ui, &st);
        sync_ui_lists(&ui, &st);
        return;
    }
    if app.id == "dsp_pib" {
        let mut st = state_rc.borrow_mut();
        st.active_item_id = app.id;
        st.active_wv_key = key;
        st.unread.remove("dsp_pib");
        ui.set_active_native_view(SharedString::from("dsp_pib"));
        sync_pib_dashboard(&ui, &st);
        sync_ui_lists(&ui, &st);
        return;
    }
    if app.kind == "downloads" {
        let mut st = state_rc.borrow_mut();
        st.unread.remove(&app.id);
        st.active_item_id = app.id;
        st.active_wv_key = key;
        ui.set_active_native_view(SharedString::from("downloads"));
        sync_ui_lists(&ui, &st);
        return;
    }
    if app.kind == "viber" {
        let mut st = state_rc.borrow_mut();
        let attached = try_attach_viber(ui.window(), &mut st);
        ui.set_active_native_view(SharedString::from(if attached { "none" } else { "viber" }));
        st.unread.remove(&app.id);
        st.active_item_id = app.id;
        st.active_wv_key = key;
        sync_ui_lists(&ui, &st);
        return;
    }

    // WebView2 tab (Print, OFP, Outlook, Teams, SharePoint, FR24, Windy, YouTube, AI, custom)
    ui.set_active_native_view(SharedString::from("none"));
    let needs_create = !state_rc.borrow().tabs.contains_key(&key);
    if needs_create {
        if let Some(wv) = create_tab_webview(ui_weak.clone(), state_rc.clone(), ui.window(), &app, &username, port, collapsed) {
            state_rc.borrow_mut().tabs.insert(key.clone(), wv);
        }
    }
    let mut st = state_rc.borrow_mut();
    let rect = content_rect(ui.window(), st.collapsed);
    if let Some(wv) = st.tabs.get(&key) {
        let _ = wv.set_bounds(rect);
        let _ = wv.set_visible(true);
        if app.kind == "dsp" {
            if let Some(ref page) = app.dsp_page {
                let _ = wv.evaluate_script(&format!("window.__workhubOpenPage && window.__workhubOpenPage('{}');", page));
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
    if low == "admin" || low == "admin1" || low.is_empty() { return; }
    thread::spawn(move || {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() + 7 * 3600;
        let days = (secs / 86400) as i64;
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
        let url = format!("https://api.github.com/repos/dispatchpqc/crewlist-dsp-asst/contents/data/{}/{:02}.{}?ref=main", year, m, year);
        let out = Command::new("curl").args(["-s", "-m", "8", "-H", "Accept: application/vnd.github.raw", &url]).output();
        let Ok(o) = out else { return; };
        if !o.status.success() { return; }
        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&o.stdout) else { return; };
        let name_key = match low.as_str() {
            "thanhtai" => "tài",
            "ducloc" => "lộc",
            "thanhnghia" => "nghĩa",
            "tanphuoc" => "phước",
            _ => return,
        };
        let day_key = format!("{:02}", d);
        let mut found = String::new();
        if let Some(arr) = json.as_array() {
            for row in arr {
                let rname = row.get("name").or_else(|| row.get("Name")).and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
                if rname.contains(name_key) {
                    if let Some(v) = row.get(&day_key).or_else(|| row.get(&d.to_string())).and_then(|x| x.as_str()) {
                        found = v.trim().to_uppercase();
                        break;
                    }
                }
            }
        }
        if !found.is_empty() {
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_shift_code(SharedString::from(found));
                }
            });
        }
    });
}

fn main() {
    let port = start_local_server();
    let profile_dir = data_dir().join("webview_profile");
    let _ = fs::create_dir_all(&profile_dir);
    let web_context = WebContext::new(Some(profile_dir));

    let light_mode = load_theme_light();
    let current_session = load_saved_session();
    let apps = load_all_apps(current_session.as_ref().map(|s| s.role.as_str()).unwrap_or("admin"));

    let ui = AppWindow::new().expect("Failed to create Slint AppWindow");
    ui.global::<Theme>().set_light_mode(light_mode);

    let state = Rc::new(RefCell::new(AppState {
        port,
        web_context,
        current_session: current_session.clone(),
        apps,
        active_item_id: "dsp_filter".into(),
        active_wv_key: "dsp".into(),
        unread: HashMap::new(),
        downloads: Vec::new(),
        collapsed: false,
        light_mode,
        tabs: HashMap::new(),
        viber_hwnd: 0,
        viber_orig_style: 0,
        brf_target: None,
        toast_action_app: None,
        toast_action_file: None,
        toast_hide_at_ms: 0,
        last_bounds: (0, 0, 0, 0),
        last_wv_hidden_for_overlay: false,
        flights: load_last_flights(),
        selected_flt: String::new(),
        dsp_station: "ALL".into(),
        dsp_search: String::new(),
        dsp_crew_mode: "CP+".into(),
        pib_items: sample_pib(),
        pib_filter: "all".into(),
        pib_search: String::new(),
        pib_activity: sample_activity(),
    }));

    APP_STATE.with(|slot| { *slot.borrow_mut() = Some(state.clone()); });

    let (vn, utc) = format_clocks();
    ui.set_clock_vn(SharedString::from(vn));
    ui.set_clock_utc(SharedString::from(utc));
    update_brf_ui(&ui, &None);

    {
        let mut st = state.borrow_mut();
        if !st.flights.is_empty() {
            st.selected_flt = st.flights[0].flt.clone();
            ui.set_dsp_using_live_data(true);
        }
        sync_dsp_dashboard(&ui, &st);
        sync_pib_dashboard(&ui, &st);
        sync_ui_lists(&ui, &st);
    }

    if let Some(ref s) = current_session {
        ui.set_logged_in(true);
        ui.set_active_native_view(SharedString::from("dsp_filter"));
        ensure_dsp_engine_hidden(ui.as_weak(), state.clone());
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
                    st.active_item_id = "dsp_filter".into();
                    sync_dsp_dashboard(&ui, &st);
                    sync_pib_dashboard(&ui, &st);
                    sync_ui_lists(&ui, &st);
                }
                ui.set_login_error(SharedString::from(""));
                ui.set_active_native_view(SharedString::from("dsp_filter"));
                ui.set_logged_in(true);
                ensure_dsp_engine_hidden(ui_w.clone(), st_c.clone());
                trigger_shift_refresh(ui_w.clone(), session.username);
            } else {
                ui.set_login_error(SharedString::from("Sai tài khoản hoặc mật khẩu. Dùng thanhtai/ducloc/thanhnghia/tanphuoc (MK: 123) hoặc admin/admin."));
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
            }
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
            } else if ui.get_active_native_view().as_str() == "none" {
                if let Some(wv) = st.tabs.get(&st.active_wv_key) {
                    let _ = wv.set_bounds(rect);
                }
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
            if let Some(wv) = st_c.borrow().tabs.get(&st_c.borrow().active_wv_key) { let _ = wv.evaluate_script("history.back()"); }
        });
    }
    {
        let st_c = state.clone();
        ui.on_nav_forward(move || {
            if let Some(wv) = st_c.borrow().tabs.get(&st_c.borrow().active_wv_key) { let _ = wv.evaluate_script("history.forward()"); }
        });
    }
    {
        let st_c = state.clone();
        ui.on_nav_reload(move || {
            if let Some(wv) = st_c.borrow().tabs.get(&st_c.borrow().active_wv_key) { let _ = wv.evaluate_script("location.reload()"); }
        });
    }

    // Native Dashboard callbacks
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_dsp_set_crew_mode(move |m| {
            if let Some(ui) = ui_w.upgrade() {
                let mode_str = m.to_string();
                st_c.borrow_mut().dsp_crew_mode = mode_str.clone();
                ui.set_dsp_crew_mode(m);
                ensure_dsp_engine_hidden(ui_w.clone(), st_c.clone());
                if let Some(wv) = st_c.borrow().tabs.get("dsp") {
                    let js = format!("window.__workhubSetCrewMode && window.__workhubSetCrewMode('{}');", mode_str);
                    let _ = wv.evaluate_script(&js);
                }
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_dsp_set_station(move |s| {
            if let Some(ui) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.dsp_station = s.to_string();
                ui.set_dsp_station_filter(s);
                sync_dsp_dashboard(&ui, &st);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_dsp_search_changed(move |q| {
            if let Some(ui) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.dsp_search = q.to_string();
                sync_dsp_dashboard(&ui, &st);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_dsp_select_flight(move |flt| {
            if let Some(ui) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.selected_flt = flt.to_string();
                sync_dsp_dashboard(&ui, &st);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_dsp_pick_crewlist(move || {
            ensure_dsp_engine_hidden(ui_w.clone(), st_c.clone());
            if let Some(wv) = st_c.borrow().tabs.get("dsp") {
                let _ = wv.evaluate_script("window.__workhubPickCrewlist && window.__workhubPickCrewlist();");
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_dsp_open_web_engine(move |page| {
            open_dsp_web_engine(ui_w.clone(), st_c.clone(), page.as_str());
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_dsp_sync_fr24(move || {
            if let Some(ui) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                show_toast_banner(&ui, &mut st, "FR", "#E09600", "Flightradar24", "Đã làm mới trạng thái chuyến bay.");
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_pib_set_filter(move |f| {
            if let Some(ui) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.pib_filter = f.to_string();
                ui.set_pib_filter(f);
                sync_pib_dashboard(&ui, &st);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_pib_search_changed(move |q| {
            if let Some(ui) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.pib_search = q.to_string();
                sync_pib_dashboard(&ui, &st);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_pib_refresh(move || {
            if let Some(ui) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                let (vn, _) = format_clocks();
                st.pib_activity.insert(0, ActivityEntry {
                    time: vn, msg: "Đã làm mới bảng đối chiếu OFP/GD/PIB/MET.".into(), level: "info".into(),
                });
                sync_pib_dashboard(&ui, &st);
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
            let id = format!("custom_{}", now_ms());
            {
                let mut st = st_c.borrow_mut();
                st.apps.push(AppItem {
                    id: id.clone(), name: n, subtitle: u.replace("https://", "").replace("http://", ""),
                    color: "#2E3440".into(), group: "custom".into(), url: u,
                    kind: "url".into(), dsp_page: None, removable: true,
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
                if !s { sync_ui_lists(&ui, &st); }
                s
            };
            if need_switch { switch_app(ui_w.clone(), st_c.clone(), "dsp_filter"); }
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

    ui.on_open_downloads_folder(|| { open_external(&downloads_dir().to_string_lossy()); });
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_view_download(move |path| {
            let Some(ui) = ui_w.upgrade() else { return; };
            let p = path.to_string();
            let mut st = st_c.borrow_mut();
            hide_all_webviews(&st);
            st.tabs.remove("file_viewer");
            let rect = content_rect(ui.window(), st.collapsed);
            let wh = ui.window().window_handle();
            if let Ok(wv) = WebViewBuilder::with_web_context(&mut st.web_context)
                .with_bounds(rect).with_visible(true).with_url(&path_to_file_url(&p)).build_as_child(&wh)
            {
                st.tabs.insert("file_viewer".into(), wv);
                st.active_wv_key = "file_viewer".into();
                ui.set_active_native_view(SharedString::from("none"));
            }
        });
    }
    ui.on_open_download_external(|path| { open_external(path.as_str()); });

    {
        let ui_w = ui.as_weak();
        ui.on_launch_viber(move || {
            open_external("viber://");
            if let Some(ui) = ui_w.upgrade() {
                ui.set_viber_status(SharedString::from("Đã gửi lệnh mở Viber Desktop. Chờ cửa sổ hiện lên rồi bấm '2. Nhúng ngay'."));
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
                ui.set_viber_status(SharedString::from("Chưa tìm thấy cửa sổ Viber đang mở. Hãy bật Viber trước rồi bấm lại."));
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
            if let Some(app_id) = app_opt { switch_app(ui_w.clone(), st_c.clone(), &app_id); }
            else if let Some((path, inline)) = file_opt {
                if inline { ui.invoke_view_download(SharedString::from(path)); } else { open_external(&path); }
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        ui.on_toast_dismiss(move || { if let Some(ui) = ui_w.upgrade() { ui.set_toast_visible(false); } });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_cmd_palette(move || {
            if let Some(ui) = ui_w.upgrade() {
                let filtered = build_app_rows(&st_c.borrow(), "");
                ui.set_filtered_apps(ModelRc::from(Rc::new(VecModel::from(filtered))));
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_cmd_filter_changed(move |q| {
            if let Some(ui) = ui_w.upgrade() {
                let filtered = build_app_rows(&st_c.borrow(), q.as_str());
                ui.set_filtered_apps(ModelRc::from(Rc::new(VecModel::from(filtered))));
            }
        });
    }

    // 1s Clock + BRF Timer
    let clock_timer = Timer::default();
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        clock_timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            let (vn, utc) = format_clocks();
            ui.set_clock_vn(SharedString::from(vn));
            ui.set_clock_utc(SharedString::from(utc));
            let st = st_c.borrow();
            if st.brf_target.is_some() {
                update_brf_ui(&ui, &st.brf_target);
            }
            if ui.get_toast_visible() && st.toast_hide_at_ms > 0 && now_ms() >= st.toast_hide_at_ms {
                ui.set_toast_visible(false);
            }
        });
    }

    // 150ms Layout/Overlay sync Timer
    let layout_timer = Timer::default();
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        layout_timer.start(TimerMode::Repeated, Duration::from_millis(150), move || {
            let Some(ui) = ui_w.upgrade() else { return; };
            let mut st = st_c.borrow_mut();
            if st.current_session.is_none() { return; }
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

    // 4s Viber unread poller
    let viber_timer = Timer::default();
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        viber_timer.start(TimerMode::Repeated, Duration::from_secs(4), move || {
            #[cfg(target_os = "windows")]
            {
                let Some(ui) = ui_w.upgrade() else { return; };
                let mut st = st_c.borrow_mut();
                if st.current_session.is_some()
                    && st.viber_hwnd != 0
                    && win_embed::is_valid(st.viber_hwnd)
                    && st.active_item_id != "viber"
                {
                    let title = win_embed::window_title(st.viber_hwnd);
                    let count = parse_title_count(&title);
                    let prev = *st.unread.get("viber").unwrap_or(&0);
                    if count != prev {
                        if count > 0 { st.unread.insert("viber".into(), count); } else { st.unread.remove("viber"); }
                        if count > prev {
                            st.toast_action_app = Some("viber".into());
                            st.toast_action_file = None;
                            show_toast_banner(&ui, &mut st, "V", "#7360F2", &format!("Viber · Tin mới ({})", count), &title);
                        }
                        sync_ui_lists(&ui, &st);
                    }
                }
            }
            #[cfg(not(target_os = "windows"))]
            { let _ = (&ui_w, &st_c); }
        });
    }

    let _ = ui.run();

    #[cfg(target_os = "windows")]
    {
        let st = state.borrow();
        if st.viber_hwnd != 0 {
            win_embed::detach_child(st.viber_hwnd, st.viber_orig_style);
        }
    }
}
