#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{Rect, WebContext, WebView, WebViewBuilder};

const SIDEBAR_WIDTH: f64 = 232.0;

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

fn data_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("WorkHub");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn session_path() -> PathBuf {
    data_dir().join("session.json")
}

fn custom_apps_path() -> PathBuf {
    data_dir().join("apps.json")
}

fn load_saved_session() -> Option<SessionData> {
    let raw = fs::read_to_string(session_path()).ok()?;
    serde_json::from_str(&raw).ok()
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
    match (username, password) {
        ("admin", "admin") => Some(SessionData {
            username: "admin".to_string(),
            role: "admin".to_string(),
            permissions: vec!["filter".into(), "print".into(), "ofp".into(), "pib".into()],
        }),
        ("admin1", "admin1") => Some(SessionData {
            username: "admin1".to_string(),
            role: "admin1".to_string(),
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
            subtitle: "Crewlist · OFP · PIB".into(),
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
            url: "https://teams.microsoft.com".into(),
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
            id: "windy".into(),
            name: "Windy Thời tiết".into(),
            subtitle: "VVPQ / PQC · FL / Radar".into(),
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

fn full_rect(window: &tao::window::Window) -> Rect {
    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<f64>(scale);
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(size.width.max(1.0), size.height.max(1.0)).into(),
    }
}

fn sidebar_rect(window: &tao::window::Window) -> Rect {
    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<f64>(scale);
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(SIDEBAR_WIDTH, size.height.max(1.0)).into(),
    }
}

fn content_rect(window: &tao::window::Window) -> Rect {
    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<f64>(scale);
    Rect {
        position: LogicalPosition::new(SIDEBAR_WIDTH, 0.0).into(),
        size: LogicalSize::new((size.width - SIDEBAR_WIDTH).max(1.0), size.height.max(1.0)).into(),
    }
}

fn build_dsp_auth_script(session: &SessionData) -> String {
    let perms_json = serde_json::to_string(&session.permissions).unwrap_or_else(|_| "[]".into());
    let payload = serde_json::json!({
        "username": session.username,
        "role": session.role,
        "token": format!("workhub-sso-{}", session.username),
        "loginAt": "2026-01-01T00:00:00.000Z",
        "permissions": serde_json::from_str::<serde_json::Value>(&perms_json).unwrap_or(serde_json::json!([]))
    });
    let payload_str = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
    let escaped = serde_json::to_string(&payload_str).unwrap_or_else(|_| "\"{}\"".into());
    format!(
        "try {{ sessionStorage.setItem('sunpq_auth_v2', {}); }} catch(e) {{}}",
        escaped
    )
}

fn create_tab_webview(
    window: &tao::window::Window,
    web_context: &mut WebContext,
    app: &AppItem,
    session: &SessionData,
) -> Option<WebView> {
    let rect = content_rect(window);
    let mut builder = WebViewBuilder::with_web_context(web_context)
        .with_bounds(rect)
        .with_visible(true);

    builder = match app.kind.as_str() {
        "dsp" => builder
            .with_initialization_script(&build_dsp_auth_script(session))
            .with_html(DSP_ASST_HTML),
        "windy" => builder.with_html(WINDY_HTML),
        "youtube" => builder.with_html(YOUTUBE_HTML),
        _ => builder.with_url(&app.url),
    };

    builder.build_as_child(window).ok()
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
    tabs: &mut HashMap<String, WebView>,
    apps: &[AppItem],
    active_id: &mut String,
    target_id: &str,
    session: &SessionData,
    sidebar_wv: &WebView,
) {
    if let Some(app) = apps.iter().find(|a| a.id == target_id) {
        if !tabs.contains_key(target_id) {
            if let Some(wv) = create_tab_webview(window, web_context, app, session) {
                tabs.insert(target_id.to_string(), wv);
            }
        }
        let rect = content_rect(window);
        for (id, wv) in tabs.iter() {
            let _ = wv.set_bounds(rect);
            let _ = wv.set_visible(id == target_id);
        }
        *active_id = target_id.to_string();
        sync_sidebar(sidebar_wv, apps, active_id, tabs, session);
    }
}

fn main() {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy_login = event_loop.create_proxy();
    let proxy_sidebar = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("SUN PhuQuoc Airways · WorkHub v3")
        .with_inner_size(LogicalSize::new(1380.0, 860.0))
        .with_min_inner_size(LogicalSize::new(980.0, 620.0))
        .build(&event_loop)
        .expect("Failed to create window");

    // Shared persistent WebView2 profile:
    // Logging into Outlook Mail automatically shares Microsoft 365 cookies
    // with Microsoft Teams, Outlook Calendar, and SharePoint DailyOFP!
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
        .with_html(LOGIN_HTML)
        .with_ipc_handler(move |req| {
            let _ = proxy_login.send_event(UserEvent::IpcLogin(req.body().clone()));
        })
        .build_as_child(&window)
        .expect("Failed to create login WebView");

    let sidebar_wv = WebViewBuilder::with_web_context(&mut web_context)
        .with_bounds(sidebar_rect(&window))
        .with_visible(current_session.is_some())
        .with_html(SIDEBAR_HTML)
        .with_ipc_handler(move |req| {
            let _ = proxy_sidebar.send_event(UserEvent::IpcSidebar(req.body().clone()));
        })
        .build_as_child(&window)
        .expect("Failed to create sidebar WebView");

    if let Some(ref s) = current_session {
        switch_tab(
            &window,
            &mut web_context,
            &mut tabs,
            &apps,
            &mut active_id,
            "dsp",
            s,
            &sidebar_wv,
        );
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => {
                    *control_flow = ControlFlow::Exit;
                }
                WindowEvent::Resized(_) => {
                    if current_session.is_none() {
                        let _ = login_wv.set_bounds(full_rect(&window));
                    } else {
                        let _ = sidebar_wv.set_bounds(sidebar_rect(&window));
                        let rect = content_rect(&window);
                        for wv in tabs.values() {
                            let _ = wv.set_bounds(rect);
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
                            if rem {
                                save_session(&session);
                            } else {
                                clear_session();
                            }
                            current_session = Some(session.clone());
                            let _ = login_wv.set_visible(false);
                            let _ = sidebar_wv.set_bounds(sidebar_rect(&window));
                            let _ = sidebar_wv.set_visible(true);
                            tabs.clear();
                            switch_tab(
                                &window,
                                &mut web_context,
                                &mut tabs,
                                &apps,
                                &mut active_id,
                                "dsp",
                                &session,
                                &sidebar_wv,
                            );
                        } else {
                            let _ = login_wv.evaluate_script(
                                "window.__showLoginError('Tài khoản hoặc mật khẩu chưa đúng (admin/admin hoặc admin1/admin1).');"
                            );
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::IpcSidebar(body)) => {
                let Some(ref session) = current_session.clone() else {
                    return;
                };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                    let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
                    match cmd {
                        "ready" => {
                            sync_sidebar(&sidebar_wv, &apps, &active_id, &tabs, session);
                        }
                        "switch" => {
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                switch_tab(
                                    &window,
                                    &mut web_context,
                                    &mut tabs,
                                    &apps,
                                    &mut active_id,
                                    id,
                                    session,
                                    &sidebar_wv,
                                );
                            }
                        }
                        "back" => {
                            if let Some(wv) = tabs.get(&active_id) {
                                let _ = wv.evaluate_script("history.back()");
                            }
                        }
                        "forward" => {
                            if let Some(wv) = tabs.get(&active_id) {
                                let _ = wv.evaluate_script("history.forward()");
                            }
                        }
                        "reload" => {
                            if let Some(wv) = tabs.get(&active_id) {
                                let _ = wv.evaluate_script("location.reload()");
                            }
                        }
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
                                switch_tab(
                                    &window,
                                    &mut web_context,
                                    &mut tabs,
                                    &apps,
                                    &mut active_id,
                                    &id,
                                    session,
                                    &sidebar_wv,
                                );
                            }
                        }
                        "remove_app" => {
                            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                                apps.retain(|a| a.id != id || !a.removable);
                                tabs.remove(id);
                                save_custom_apps(&apps);
                                if active_id == id {
                                    switch_tab(
                                        &window,
                                        &mut web_context,
                                        &mut tabs,
                                        &apps,
                                        &mut active_id,
                                        "dsp",
                                        session,
                                        &sidebar_wv,
                                    );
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
