#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;
use tao::dpi::{PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{Rect, WebContext, WebView, WebViewBuilder};

const SIDEBAR_OPEN_W: f64 = 236.0;
const SIDEBAR_CLOSED_W: f64 = 64.0;
const TOAST_W: f64 = 330.0;
const TOAST_H: f64 = 82.0;
const EDGE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

const LOGIN_HTML: &str = include_str!("login.html");
const SIDEBAR_HTML: &str = include_str!("sidebar.html");
const DSP_ASST_HTML: &str = include_str!("dsp_asst.html");
const WINDY_HTML: &str = include_str!("windy.html");
const TOAST_HTML: &str = include_str!("toast.html");

#[derive(Debug, Clone)]
enum UserEvent {
    IpcLogin(String),
    IpcSidebar(String),
    IpcToast(String),
    IpcNotify(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SessionData {
    username: String,
    role: String,
    permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppItem {
    id: String,
    name: String,
    subtitle: String,
    icon: String,
    color: String,
    group: String,
    url: String,
    kind: String, // "dsp" | "windy" | "url"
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
    username: &'a str,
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
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/");

                let (status, body): (&str, &[u8]) = match path {
                    "/login.html" => ("200 OK", LOGIN_HTML.as_bytes()),
                    "/sidebar.html" => ("200 OK", SIDEBAR_HTML.as_bytes()),
                    "/dsp_asst.html" | "/" => ("200 OK", DSP_ASST_HTML.as_bytes()),
                    "/windy.html" => ("200 OK", WINDY_HTML.as_bytes()),
                    "/toast.html" => ("200 OK", TOAST_HTML.as_bytes()),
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
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("WorkHub");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn session_path() -> PathBuf { data_dir().join("session.json") }
fn custom_apps_path() -> PathBuf { data_dir().join("apps.json") }

fn load_saved_session() -> Option<SessionData> {
    fs::read_to_string(session_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}
fn save_session(s: &SessionData) {
    if let Ok(json) = serde_json::to_string_pretty(s) { let _ = fs::write(session_path(), json); }
}
fn clear_session() { let _ = fs::remove_file(session_path()); }

fn authenticate(u: &str, p: &str) -> Option<SessionData> {
    match (u.trim().to_lowercase().as_str(), p) {
        ("admin", "admin") => Some(SessionData {
            username: "admin".into(),
            role: "admin".into(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("admin1", "admin1") => Some(SessionData {
            username: "admin1".into(),
            role: "admin1".into(),
            permissions: vec!["filter".into()],
        }),
        _ => None,
    }
}

fn builtin_apps(role: &str) -> Vec<AppItem> {
    let mut apps = vec![
        AppItem {
            id: "dsp_filter".into(), name: "Lọc chuyến bay".into(), subtitle: "Duty Sequences".into(),
            icon: "✈".into(), color: "#E30613".into(), group: "dsp".into(),
            url: String::new(), kind: "dsp".into(), dsp_page: Some("filter".into()), removable: false,
        },
    ];
    if role == "admin" {
        apps.push(AppItem {
            id: "dsp_print".into(), name: "Check Route / In".into(), subtitle: "Tài liệu chuyến bay".into(),
            icon: "🖨".into(), color: "#C62828".into(), group: "dsp".into(),
            url: String::new(), kind: "dsp".into(), dsp_page: Some("print".into()), removable: false,
        });
        apps.push(AppItem {
            id: "dsp_ofp".into(), name: "In OFP".into(), subtitle: "Operational Flight Plan".into(),
            icon: "📋".into(), color: "#AD1457".into(), group: "dsp".into(),
            url: String::new(), kind: "dsp".into(), dsp_page: Some("ofp".into()), removable: false,
        });
        apps.push(AppItem {
            id: "dsp_pib".into(), name: "Check PIB / MET".into(), subtitle: "NOTAM · METAR · TAF".into(),
            icon: "🌦".into(), color: "#D48E0A".into(), group: "dsp".into(),
            url: String::new(), kind: "dsp".into(), dsp_page: Some("pib".into()), removable: false,
        });
    }
    apps.extend(vec![
        AppItem {
            id: "outlook".into(), name: "Outlook Mail".into(), subtitle: "Microsoft 365 SSO".into(),
            icon: "M".into(), color: "#0F6CBD".into(), group: "comm".into(),
            url: "https://outlook.office.com".into(), kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "teams".into(), name: "Microsoft Teams".into(), subtitle: "Tự đăng nhập theo Outlook".into(),
            icon: "T".into(), color: "#5B5FC7".into(), group: "comm".into(),
            url: "https://teams.microsoft.com/v2/".into(), kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "viber".into(), name: "Viber Web".into(), subtitle: "Tin nhắn & Nhắc việc".into(),
            icon: "V".into(), color: "#7360F2".into(), group: "comm".into(),
            url: "https://chats.viber.com/".into(), kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "calendar".into(), name: "Outlook Calendar".into(), subtitle: "Lịch làm việc M365".into(),
            icon: "C".into(), color: "#0078D4".into(), group: "comm".into(),
            url: "https://outlook.office.com/calendar".into(), kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "sharepoint".into(), name: "DailyOFP SharePoint".into(), subtitle: "SPQAirways · DailyOFP".into(),
            icon: "S".into(), color: "#038387".into(), group: "comm".into(),
            url: "https://sungroupcomvn.sharepoint.com/sites/SPQAirways/DailyOFP".into(), kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "fr24".into(), name: "Flightradar24".into(), subtitle: "Live Radar · PQC".into(),
            icon: "📡".into(), color: "#E09600".into(), group: "tools".into(),
            url: "https://www.flightradar24.com/10.17,103.99/8".into(), kind: "url".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "windy".into(), name: "Windy Thời tiết".into(), subtitle: "VVPQ · FL / Radar".into(),
            icon: "🌬".into(), color: "#D48E0A".into(), group: "tools".into(),
            url: String::new(), kind: "windy".into(), dsp_page: None, removable: false,
        },
        AppItem {
            id: "youtube".into(), name: "YouTube".into(), subtitle: "Xem trực tiếp như web".into(),
            icon: "▶".into(), color: "#CC0000".into(), group: "tools".into(),
            url: "https://www.youtube.com".into(), kind: "url".into(), dsp_page: None, removable: false,
        },
    ]);
    apps
}

fn load_custom_apps() -> Vec<AppItem> {
    fs::read_to_string(custom_apps_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<AppItem>>(&s).ok())
        .unwrap_or_default()
}
fn save_custom_apps(apps: &[AppItem]) {
    let custom: Vec<&AppItem> = apps.iter().filter(|a| a.removable).collect();
    if let Ok(json) = serde_json::to_string_pretty(&custom) { let _ = fs::write(custom_apps_path(), json); }
}
fn load_all_apps(role: &str) -> Vec<AppItem> {
    let mut apps = builtin_apps(role);
    apps.extend(load_custom_apps());
    apps
}

fn sidebar_px(window: &tao::window::Window, collapsed: bool) -> u32 {
    let w = if collapsed { SIDEBAR_CLOSED_W } else { SIDEBAR_OPEN_W };
    (w * window.scale_factor()).round().max(1.0) as u32
}

fn full_rect(window: &tao::window::Window) -> Rect {
    let sz = window.inner_size();
    Rect {
        position: PhysicalPosition::new(0i32, 0i32).into(),
        size: PhysicalSize::new(sz.width.max(1), sz.height.max(1)).into(),
    }
}

fn sidebar_rect(window: &tao::window::Window, collapsed: bool) -> Rect {
    let sz = window.inner_size();
    Rect {
        position: PhysicalPosition::new(0i32, 0i32).into(),
        size: PhysicalSize::new(sidebar_px(window, collapsed), sz.height.max(1)).into(),
    }
}

fn content_rect(window: &tao::window::Window, collapsed: bool) -> Rect {
    let sz = window.inner_size();
    let sb = sidebar_px(window, collapsed);
    Rect {
        position: PhysicalPosition::new(sb as i32, 0i32).into(),
        size: PhysicalSize::new(sz.width.saturating_sub(sb).max(1), sz.height.max(1)).into(),
    }
}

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
            let lastCount = -1;
            let lastTitle = '';
            function check() {{
                try {{
                    const t = document.title || '';
                    const m = t.match(/\((\d+)\)/);
                    const count = m ? parseInt(m[1], 10) : 0;
                    if (count !== lastCount || (count > 0 && t !== lastTitle)) {{
                        lastCount = count;
                        lastTitle = t;
                        if (window.ipc) {{
                            window.ipc.postMessage(JSON.stringify({{
                                cmd: 'unread',
                                id: '{}',
                                count: count,
                                title: t
                            }}));
                        }}
                    }}
                }} catch (e) {{}}
            }}
            setInterval(check, 4000);
            setTimeout(check, 2500);
        }})();"#,
        app_id
    )
}

fn tab_webview_key(app: &AppItem) -> String {
    if app.kind == "dsp" { "dsp".into() } else { app.id.clone() }
}

fn create_tab_webview(
    window: &tao::window::Window,
    web_context: &mut WebContext,
    port: u16,
    app: &AppItem,
    session: &SessionData,
    collapsed: bool,
    notify_proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) -> Option<WebView> {
    let rect = content_rect(window, collapsed);
    let target_url = match app.kind.as_str() {
        "dsp" => {
            let p = app.dsp_page.as_deref().unwrap_or("filter");
            format!("http://127.0.0.1:{}/dsp_asst.html?u={}&page={}", port, session.username, p)
        }
        "windy" => format!("http://127.0.0.1:{}/windy.html", port),
        _ => app.url.clone(),
    };

    let mut builder = WebViewBuilder::with_web_context(web_context)
        .with_bounds(rect)
        .with_visible(true)
        .with_user_agent(EDGE_UA)
        .with_url(&target_url);

    if matches!(app.id.as_str(), "outlook" | "teams" | "viber") {
        let watcher = unread_watcher_js(&app.id);
        builder = builder
            .with_initialization_script(&watcher)
            .with_ipc_handler(move |req| {
                let _ = notify_proxy.send_event(UserEvent::IpcNotify(req.body().clone()));
            });
    }

    builder.build_as_child(window).ok()
}

fn sync_sidebar(
    sidebar_wv: &WebView,
    apps: &[AppItem],
    active_id: &str,
    tabs: &HashMap<String, WebView>,
    unread: &HashMap<String, u32>,
    collapsed: bool,
    session: &SessionData,
) {
    let loaded: Vec<String> = tabs.keys().cloned().collect();
    let state = SidebarState {
        apps, active: active_id, loaded, unread, collapsed,
        username: &session.username, role: &session.role,
    };
    if let Ok(json) = serde_json::to_string(&state) {
        if let Ok(escaped) = serde_json::to_string(&json) {
            let _ = sidebar_wv.evaluate_script(&format!("window.__updateSidebar && window.__updateSidebar({});", escaped));
        }
    }
}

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
    target_item_id: &str,
    session: &SessionData,
    sidebar_wv: &WebView,
    notify_proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
) {
    if let Some(app) = apps.iter().find(|a| a.id == target_item_id) {
        let key = tab_webview_key(app);
        if !tabs.contains_key(&key) {
            if let Some(wv) = create_tab_webview(window, web_context, port, app, session, collapsed, notify_proxy.clone()) {
                tabs.insert(key.clone(), wv);
            }
        }
        if *active_wv_key != key {
            if let Some(old_wv) = tabs.get(active_wv_key) {
                let _ = old_wv.set_visible(false);
            }
        }
        if let Some(new_wv) = tabs.get(&key) {
            let _ = new_wv.set_bounds(content_rect(window, collapsed));
            let _ = new_wv.set_visible(true);
            if app.kind == "dsp" {
                if let Some(ref page) = app.dsp_page {
                    let _ = new_wv.evaluate_script(&format!("window.__workhubOpenPage && window.__workhubOpenPage('{}');", page));
                }
            }
        }
        unread.remove(&app.id);
        *active_item_id = target_item_id.to_string();
        *active_wv_key = key;
        sync_sidebar(sidebar_wv, apps, active_item_id, tabs, unread, collapsed, session);
    }
}

fn main() {
    let port = start_local_server();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy_login = event_loop.create_proxy();
    let proxy_sidebar = event_loop.create_proxy();
    let proxy_toast = event_loop.create_proxy();
    let proxy_notify = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("SUN PhuQuoc Airways · WorkHub v5")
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
    let mut collapsed = false;
    let mut tabs: HashMap<String, WebView> = HashMap::new();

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

    let toast_wv = WebViewBuilder::with_web_context(&mut web_context)
        .with_bounds(toast_rect(&window))
        .with_visible(false)
        .with_url(&format!("http://127.0.0.1:{}/toast.html", port))
        .with_ipc_handler(move |req| { let _ = proxy_toast.send_event(UserEvent::IpcToast(req.body().clone())); })
        .build_as_child(&window)
        .expect("Failed to create toast WebView");

    if let Some(ref s) = current_session {
        switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, "dsp_filter", s, &sidebar_wv, &proxy_notify);
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => *control_flow = ControlFlow::Exit,
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    if current_session.is_none() {
                        let _ = login_wv.set_bounds(full_rect(&window));
                    } else {
                        let _ = sidebar_wv.set_bounds(sidebar_rect(&window, collapsed));
                        if let Some(wv) = tabs.get(&active_wv_key) {
                            let _ = wv.set_bounds(content_rect(&window, collapsed));
                        }
                        let _ = toast_wv.set_bounds(toast_rect(&window));
                    }
                }
                _ => {}
            },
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
                            tabs.clear();
                            unread.clear();
                            let _ = login_wv.set_visible(false);
                            let _ = sidebar_wv.set_bounds(sidebar_rect(&window, collapsed));
                            let _ = sidebar_wv.set_visible(true);
                            switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, "dsp_filter", &session, &sidebar_wv, &proxy_notify);
                        } else {
                            let _ = login_wv.evaluate_script("window.__showLoginError('Sai tài khoản hoặc mật khẩu (admin/admin hoặc admin1/admin1).');");
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcNotify(body)) => {
                let Some(ref session) = current_session.clone() else { return; };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    if v.get("cmd").and_then(|c| c.as_str()) == Some("unread") {
                        let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
                        let count = v.get("count").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                        let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
                        let prev = *unread.get(id).unwrap_or(&0);
                        if id != active_item_id {
                            if count > 0 { unread.insert(id.to_string(), count); } else { unread.remove(id); }
                            sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, session);
                            if count > prev {
                                let (icon, label) = match id {
                                    "outlook" => ("M", "Outlook Mail · Thư mới"),
                                    "teams" => ("T", "Microsoft Teams · Tin nhắn mới"),
                                    "viber" => ("V", "Viber · Tin nhắn mới"),
                                    _ => ("🔔", "Thông báo mới"),
                                };
                                let payload = serde_json::json!({
                                    "id": id, "icon": icon, "title": format!("{} ({})", label, count), "msg": title
                                });
                                if let Ok(json) = serde_json::to_string(&payload) {
                                    if let Ok(escaped) = serde_json::to_string(&json) {
                                        let _ = toast_wv.set_bounds(toast_rect(&window));
                                        let _ = toast_wv.evaluate_script(&format!("window.__showToast && window.__showToast({});", escaped));
                                        let _ = toast_wv.set_visible(true);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcToast(body)) => {
                let Some(ref session) = current_session.clone() else { return; };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "dismiss" => { let _ = toast_wv.set_visible(false); }
                        "open" => {
                            let _ = toast_wv.set_visible(false);
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, id, session, &sidebar_wv, &proxy_notify);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcSidebar(body)) => {
                let Some(ref session) = current_session.clone() else { return; };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "ready" => sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, session),
                        "toggle_sidebar" => {
                            collapsed = !collapsed;
                            let _ = sidebar_wv.set_bounds(sidebar_rect(&window, collapsed));
                            if let Some(wv) = tabs.get(&active_wv_key) {
                                let _ = wv.set_bounds(content_rect(&window, collapsed));
                            }
                            sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, session);
                        }
                        "switch" => {
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, id, session, &sidebar_wv, &proxy_notify);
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
                                    icon: name.chars().next().unwrap_or('W').to_uppercase().to_string(),
                                    color: "#2E3440".into(), group: "custom".into(), url: url.to_string(),
                                    kind: "url".into(), dsp_page: None, removable: true,
                                });
                                save_custom_apps(&apps);
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, &id, session, &sidebar_wv, &proxy_notify);
                            }
                        }
                        "remove_app" => {
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                apps.retain(|a| a.id != id || !a.removable);
                                tabs.remove(id);
                                save_custom_apps(&apps);
                                if active_item_id == id {
                                    switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_item_id, &mut active_wv_key, &mut unread, collapsed, "dsp_filter", session, &sidebar_wv, &proxy_notify);
                                } else {
                                    sync_sidebar(&sidebar_wv, &apps, &active_item_id, &tabs, &unread, collapsed, session);
                                }
                            }
                        }
                        "logout" => {
                            clear_session();
                            current_session = None;
                            tabs.clear();
                            unread.clear();
                            let _ = toast_wv.set_visible(false);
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
