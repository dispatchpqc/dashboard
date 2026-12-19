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

const SIDEBAR_LOGICAL_WIDTH: f64 = 232.0;
const EDGE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

const LOGIN_HTML: &str = include_str!("login.html");
const SIDEBAR_HTML: &str = include_str!("sidebar.html");
const DSP_ASST_HTML: &str = include_str!("dsp_asst.html");
const WINDY_HTML: &str = include_str!("windy.html");
const YOUTUBE_HTML: &str = include_str!("youtube.html");

#[derive(Debug, Clone)]
enum UserEvent {
    IpcLogin(String),
    IpcSidebar(String),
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
    kind: String, // "dsp" | "windy" | "youtube" | "url"
    removable: bool,
}

#[derive(Debug, Serialize)]
struct SidebarState<'a> {
    apps: &'a [AppItem],
    active: &'a str,
    loaded: Vec<String>,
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

                let body: &[u8] = match path {
                    "/login.html" => LOGIN_HTML.as_bytes(),
                    "/sidebar.html" => SIDEBAR_HTML.as_bytes(),
                    "/dsp_asst.html" | "/" => DSP_ASST_HTML.as_bytes(),
                    "/windy.html" => WINDY_HTML.as_bytes(),
                    "/youtube.html" => YOUTUBE_HTML.as_bytes(),
                    _ => b"Not Found",
                };
                let status = if path == "/login.html"
                    || path == "/sidebar.html"
                    || path == "/dsp_asst.html"
                    || path == "/"
                    || path == "/windy.html"
                    || path == "/youtube.html"
                {
                    "200 OK"
                } else {
                    "404 Not Found"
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
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = fs::write(session_path(), json);
    }
}

fn clear_session() {
    let _ = fs::remove_file(session_path());
}

fn authenticate(username: &str, password: &str) -> Option<SessionData> {
    match (username.trim().to_lowercase().as_str(), password) {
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

fn builtin_apps() -> Vec<AppItem> {
    vec![
        AppItem {
            id: "dsp".into(),
            name: "DSP ASST".into(),
            subtitle: "Lọc CB · In · OFP · PIB/MET".into(),
            icon: "✈".into(),
            color: "#E30613".into(),
            group: "ops".into(),
            url: String::new(),
            kind: "dsp".into(),
            removable: false,
        },
        AppItem {
            id: "outlook".into(),
            name: "Outlook Mail".into(),
            subtitle: "Microsoft 365 SSO".into(),
            icon: "M".into(),
            color: "#0F6CBD".into(),
            group: "m365".into(),
            url: "https://outlook.office.com".into(),
            kind: "url".into(),
            removable: false,
        },
        AppItem {
            id: "teams".into(),
            name: "Microsoft Teams".into(),
            subtitle: "Tự đăng nhập theo Outlook".into(),
            icon: "T".into(),
            color: "#5B5FC7".into(),
            group: "m365".into(),
            url: "https://teams.microsoft.com/v2/".into(),
            kind: "url".into(),
            removable: false,
        },
        AppItem {
            id: "calendar".into(),
            name: "Outlook Calendar".into(),
            subtitle: "Lịch làm việc M365".into(),
            icon: "C".into(),
            color: "#0078D4".into(),
            group: "m365".into(),
            url: "https://outlook.office.com/calendar".into(),
            kind: "url".into(),
            removable: false,
        },
        AppItem {
            id: "sharepoint".into(),
            name: "DailyOFP SharePoint".into(),
            subtitle: "SPQAirways · DailyOFP".into(),
            icon: "S".into(),
            color: "#038387".into(),
            group: "m365".into(),
            url: "https://sungroupcomvn.sharepoint.com/sites/SPQAirways/DailyOFP".into(),
            kind: "url".into(),
            removable: false,
        },
        AppItem {
            id: "fr24".into(),
            name: "Flightradar24".into(),
            subtitle: "Live Radar · PQC / VVPQ".into(),
            icon: "📡".into(),
            color: "#E09600".into(),
            group: "tools".into(),
            url: "https://www.flightradar24.com/10.17,103.99/8".into(),
            kind: "url".into(),
            removable: false,
        },
        AppItem {
            id: "windy".into(),
            name: "Windy Thời tiết".into(),
            subtitle: "VVPQ · FL / Radar / Gió".into(),
            icon: "🌬".into(),
            color: "#D48E0A".into(),
            group: "tools".into(),
            url: String::new(),
            kind: "windy".into(),
            removable: false,
        },
        AppItem {
            id: "youtube".into(),
            name: "YouTube Player".into(),
            subtitle: "Nhúng gọn giải trí".into(),
            icon: "▶".into(),
            color: "#CC0000".into(),
            group: "tools".into(),
            url: String::new(),
            kind: "youtube".into(),
            removable: false,
        },
    ]
}

fn load_custom_apps() -> Vec<AppItem> {
    fs::read_to_string(custom_apps_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<AppItem>>(&s).ok())
        .unwrap_or_default()
}

fn save_custom_apps(apps: &[AppItem]) {
    let custom: Vec<&AppItem> = apps.iter().filter(|a| a.removable).collect();
    if let Ok(json) = serde_json::to_string_pretty(&custom) {
        let _ = fs::write(custom_apps_path(), json);
    }
}

fn load_all_apps() -> Vec<AppItem> {
    let mut apps = builtin_apps();
    apps.extend(load_custom_apps());
    apps
}

fn sidebar_px(window: &tao::window::Window) -> u32 {
    (SIDEBAR_LOGICAL_WIDTH * window.scale_factor()).round().max(1.0) as u32
}

fn full_rect(window: &tao::window::Window) -> Rect {
    let sz = window.inner_size();
    Rect {
        position: PhysicalPosition::new(0i32, 0i32).into(),
        size: PhysicalSize::new(sz.width.max(1), sz.height.max(1)).into(),
    }
}

fn sidebar_rect(window: &tao::window::Window) -> Rect {
    let sz = window.inner_size();
    Rect {
        position: PhysicalPosition::new(0i32, 0i32).into(),
        size: PhysicalSize::new(sidebar_px(window), sz.height.max(1)).into(),
    }
}

fn content_rect(window: &tao::window::Window) -> Rect {
    let sz = window.inner_size();
    let sb = sidebar_px(window);
    Rect {
        position: PhysicalPosition::new(sb as i32, 0i32).into(),
        size: PhysicalSize::new(sz.width.saturating_sub(sb).max(1), sz.height.max(1)).into(),
    }
}

fn create_tab_webview(
    window: &tao::window::Window,
    web_context: &mut WebContext,
    port: u16,
    app: &AppItem,
    session: &SessionData,
) -> Option<WebView> {
    let rect = content_rect(window);
    let target_url = match app.kind.as_str() {
        "dsp" => format!("http://127.0.0.1:{}/dsp_asst.html?u={}", port, session.username),
        "windy" => format!("http://127.0.0.1:{}/windy.html", port),
        "youtube" => format!("http://127.0.0.1:{}/youtube.html", port),
        _ => app.url.clone(),
    };

    WebViewBuilder::with_web_context(web_context)
        .with_bounds(rect)
        .with_visible(true)
        .with_user_agent(EDGE_UA)
        .with_url(&target_url)
        .build_as_child(window)
        .ok()
}

fn sync_sidebar(
    sidebar_wv: &WebView,
    apps: &[AppItem],
    active_id: &str,
    tabs: &HashMap<String, WebView>,
    session: &SessionData,
) {
    let loaded: Vec<String> = tabs.keys().cloned().collect();
    let state = SidebarState {
        apps,
        active: active_id,
        loaded,
        username: &session.username,
        role: &session.role,
    };
    if let Ok(json) = serde_json::to_string(&state) {
        if let Ok(escaped) = serde_json::to_string(&json) {
            let js = format!("window.__updateSidebar && window.__updateSidebar({});", escaped);
            let _ = sidebar_wv.evaluate_script(&js);
        }
    }
}

fn switch_tab(
    window: &tao::window::Window,
    web_context: &mut WebContext,
    port: u16,
    tabs: &mut HashMap<String, WebView>,
    apps: &[AppItem],
    active_id: &mut String,
    target_id: &str,
    session: &SessionData,
    sidebar_wv: &WebView,
) {
    if let Some(app) = apps.iter().find(|a| a.id == target_id) {
        let old_id = active_id.clone();
        if !tabs.contains_key(target_id) {
            if let Some(wv) = create_tab_webview(window, web_context, port, app, session) {
                tabs.insert(target_id.to_string(), wv);
            }
        }
        if old_id != target_id {
            if let Some(old_wv) = tabs.get(&old_id) {
                let _ = old_wv.set_visible(false);
            }
        }
        if let Some(new_wv) = tabs.get(target_id) {
            let _ = new_wv.set_bounds(content_rect(window));
            let _ = new_wv.set_visible(true);
        }
        *active_id = target_id.to_string();
        sync_sidebar(sidebar_wv, apps, active_id, tabs, session);
    }
}

fn main() {
    let port = start_local_server();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy_login = event_loop.create_proxy();
    let proxy_sidebar = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("SUN PhuQuoc Airways · WorkHub v4")
        .with_inner_size(tao::dpi::LogicalSize::new(1380.0, 860.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(980.0, 620.0))
        .build(&event_loop)
        .expect("Failed to create window");

    let profile_dir = data_dir().join("webview_profile");
    let _ = fs::create_dir_all(&profile_dir);
    let mut web_context = WebContext::new(Some(profile_dir));

    let mut current_session: Option<SessionData> = load_saved_session();
    let mut apps = load_all_apps();
    let mut active_id = String::from("dsp");
    let mut tabs: HashMap<String, WebView> = HashMap::new();

    let login_wv = WebViewBuilder::with_web_context(&mut web_context)
        .with_bounds(full_rect(&window))
        .with_visible(current_session.is_none())
        .with_url(&format!("http://127.0.0.1:{}/login.html", port))
        .with_ipc_handler(move |req| {
            let _ = proxy_login.send_event(UserEvent::IpcLogin(req.body().clone()));
        })
        .build_as_child(&window)
        .expect("Failed to create login WebView");

    let sidebar_wv = WebViewBuilder::with_web_context(&mut web_context)
        .with_bounds(sidebar_rect(&window))
        .with_visible(current_session.is_some())
        .with_url(&format!("http://127.0.0.1:{}/sidebar.html", port))
        .with_ipc_handler(move |req| {
            let _ = proxy_sidebar.send_event(UserEvent::IpcSidebar(req.body().clone()));
        })
        .build_as_child(&window)
        .expect("Failed to create sidebar WebView");

    if let Some(ref s) = current_session {
        switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_id, "dsp", s, &sidebar_wv);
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
                        let _ = sidebar_wv.set_bounds(sidebar_rect(&window));
                        if let Some(wv) = tabs.get(&active_id) {
                            let _ = wv.set_bounds(content_rect(&window));
                        }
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
                            current_session = Some(session.clone());
                            let _ = login_wv.set_visible(false);
                            let _ = sidebar_wv.set_bounds(sidebar_rect(&window));
                            let _ = sidebar_wv.set_visible(true);
                            tabs.clear();
                            switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_id, "dsp", &session, &sidebar_wv);
                        } else {
                            let _ = login_wv.evaluate_script(
                                "window.__showLoginError('Sai tài khoản hoặc mật khẩu (admin/admin hoặc admin1/admin1).');"
                            );
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcSidebar(body)) => {
                let Some(ref session) = current_session.clone() else { return; };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    match v.get("cmd").and_then(|c| c.as_str()).unwrap_or("") {
                        "ready" => sync_sidebar(&sidebar_wv, &apps, &active_id, &tabs, session),
                        "switch" => {
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_id, id, session, &sidebar_wv);
                            }
                        }
                        "back" => { if let Some(wv) = tabs.get(&active_id) { let _ = wv.evaluate_script("history.back()"); } }
                        "forward" => { if let Some(wv) = tabs.get(&active_id) { let _ = wv.evaluate_script("history.forward()"); } }
                        "reload" => { if let Some(wv) = tabs.get(&active_id) { let _ = wv.evaluate_script("location.reload()"); } }
                        "add_app" => {
                            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").trim();
                            let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").trim();
                            if !name.is_empty() && !url.is_empty() {
                                let id = format!(
                                    "custom_{}",
                                    std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.as_millis())
                                        .unwrap_or(0)
                                );
                                apps.push(AppItem {
                                    id: id.clone(),
                                    name: name.to_string(),
                                    subtitle: url.replace("https://", "").replace("http://", ""),
                                    icon: name.chars().next().unwrap_or('W').to_uppercase().to_string(),
                                    color: "#2E3440".into(),
                                    group: "custom".into(),
                                    url: url.to_string(),
                                    kind: "url".into(),
                                    removable: true,
                                });
                                save_custom_apps(&apps);
                                switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_id, &id, session, &sidebar_wv);
                            }
                        }
                        "remove_app" => {
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                apps.retain(|a| a.id != id || !a.removable);
                                tabs.remove(id);
                                save_custom_apps(&apps);
                                if active_id == id {
                                    switch_tab(&window, &mut web_context, port, &mut tabs, &apps, &mut active_id, "dsp", session, &sidebar_wv);
                                } else {
                                    sync_sidebar(&sidebar_wv, &apps, &active_id, &tabs, session);
                                }
                            }
                        }
                        "logout" => {
                            clear_session();
                            current_session = None;
                            tabs.clear();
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
