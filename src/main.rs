// Ẩn cửa sổ dòng lệnh đen khi chạy workhub.exe trên Windows
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

const SIDEBAR_WIDTH: f64 = 220.0;
const SIDEBAR_HTML: &str = include_str!("sidebar.html");

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppEntry {
    id: String,
    name: String,
    url: String,
    icon: String,
    #[serde(default)]
    builtin: bool,
}

#[derive(Debug, Serialize)]
struct SidebarState<'a> {
    apps: &'a [AppEntry],
    #[serde(rename = "activeId")]
    active_id: &'a str,
    #[serde(rename = "loadedIds")]
    loaded_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum SidebarCmd {
    Ready,
    Select { id: String },
    Add { name: String, url: String, icon: String },
    Remove { id: String },
    Back,
    Forward,
    Reload,
}

enum UserEvent {
    Sidebar(SidebarCmd),
}

fn app_data_root() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let path = base.join("WorkHub");
    let _ = fs::create_dir_all(&path);
    path
}

fn profile_dir() -> PathBuf {
    let path = app_data_root().join("webview_profile");
    let _ = fs::create_dir_all(&path);
    path
}

fn apps_file() -> PathBuf {
    app_data_root().join("apps.json")
}

fn default_apps() -> Vec<AppEntry> {
    vec![
        AppEntry {
            id: "outlook".into(),
            name: "Outlook Mail".into(),
            url: "https://outlook.office.com".into(),
            icon: "📧".into(),
            builtin: true,
        },
        AppEntry {
            id: "teams".into(),
            name: "Microsoft Teams".into(),
            url: "https://teams.microsoft.com".into(),
            icon: "💬".into(),
            builtin: true,
        },
        AppEntry {
            id: "calendar".into(),
            name: "Outlook Calendar".into(),
            url: "https://outlook.office.com/calendar".into(),
            icon: "📅".into(),
            builtin: true,
        },
        AppEntry {
            id: "zalo".into(),
            name: "Zalo Web".into(),
            url: "https://chat.zalo.me".into(),
            icon: "💙".into(),
            builtin: true,
        },
        AppEntry {
            id: "gmail".into(),
            name: "Gmail".into(),
            url: "https://mail.google.com".into(),
            icon: "✉️".into(),
            builtin: true,
        },
    ]
}

fn load_apps() -> Vec<AppEntry> {
    if let Ok(raw) = fs::read_to_string(apps_file()) {
        if let Ok(parsed) = serde_json::from_str::<Vec<AppEntry>>(&raw) {
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    let defaults = default_apps();
    save_apps(&defaults);
    defaults
}

fn save_apps(apps: &[AppEntry]) {
    if let Ok(json) = serde_json::to_string_pretty(apps) {
        let _ = fs::write(apps_file(), json);
    }
}

fn content_rect(window: &tao::window::Window) -> Rect {
    let logical = window.inner_size().to_logical::<f64>(window.scale_factor());
    let cw = (logical.width - SIDEBAR_WIDTH).max(120.0);
    let ch = logical.height.max(120.0);
    Rect {
        position: LogicalPosition::new(SIDEBAR_WIDTH, 0.0).into(),
        size: LogicalSize::new(cw, ch).into(),
    }
}

fn sidebar_rect(window: &tao::window::Window) -> Rect {
    let logical = window.inner_size().to_logical::<f64>(window.scale_factor());
    let ch = logical.height.max(120.0);
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(SIDEBAR_WIDTH, ch).into(),
    }
}

fn sync_sidebar(sidebar: &WebView, apps: &[AppEntry], active_id: &str, views: &HashMap<String, WebView>) {
    let loaded_ids: Vec<String> = views.keys().cloned().collect();
    let payload = SidebarState {
        apps,
        active_id,
        loaded_ids,
    };
    if let Ok(json) = serde_json::to_string(&payload) {
        let script = format!("window.__updateSidebar && window.__updateSidebar({});", json);
        let _ = sidebar.evaluate_script(&script);
    }
}

fn switch_to_app(
    app_id: &str,
    apps: &[AppEntry],
    active_id: &mut String,
    views: &mut HashMap<String, WebView>,
    window: &tao::window::Window,
    web_context: &mut WebContext,
    sidebar: &WebView,
) {
    let Some(target) = apps.iter().find(|a| a.id == app_id) else {
        return;
    };

    // Ẩn tất cả các tab khác (giữ nguyên trạng thái, không reload lại!)
    for (id, wv) in views.iter() {
        let _ = wv.set_visible(id == app_id);
    }

    // Nếu tab chưa mở lần nào thì tạo WebView mới
    if !views.contains_key(app_id) {
        let rect = content_rect(window);
        if let Ok(wv) = WebViewBuilder::new_with_web_context(web_context)
            .with_bounds(rect)
            .with_url(&target.url)
            .build_as_child(window)
        {
            let _ = wv.set_visible(true);
            views.insert(app_id.to_string(), wv);
        }
    } else if let Some(wv) = views.get(app_id) {
        let _ = wv.set_bounds(content_rect(window));
        let _ = wv.set_visible(true);
    }

    *active_id = app_id.to_string();
    sync_sidebar(sidebar, apps, active_id, views);
}

fn main() -> wry::Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("WorkHub — All-in-One Workspace")
        .with_inner_size(LogicalSize::new(1380.0, 880.0))
        .with_min_inner_size(LogicalSize::new(920.0, 620.0))
        .build(&event_loop)
        .expect("Không thể tạo cửa sổ WorkHub");

    let mut web_context = WebContext::new(Some(profile_dir()));
    let mut apps = load_apps();
    let mut active_id = apps[0].id.clone();
    let mut views: HashMap<String, WebView> = HashMap::new();

    let sidebar = WebViewBuilder::new()
        .with_bounds(sidebar_rect(&window))
        .with_html(SIDEBAR_HTML)
        .with_ipc_handler(move |req| {
            if let Ok(cmd) = serde_json::from_str::<SidebarCmd>(req.body()) {
                let _ = proxy.send_event(UserEvent::Sidebar(cmd));
            }
        })
        .build_as_child(&window)?;

    // Mở sẵn tab đầu tiên (Outlook Mail)
    switch_to_app(
        &active_id.clone(),
        &apps,
        &mut active_id,
        &mut views,
        &window,
        &mut web_context,
        &sidebar,
    );

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,

            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                let _ = sidebar.set_bounds(sidebar_rect(&window));
                let crect = content_rect(&window);
                for wv in views.values() {
                    let _ = wv.set_bounds(crect);
                }
            }

            Event::UserEvent(UserEvent::Sidebar(cmd)) => match cmd {
                SidebarCmd::Ready => {
                    sync_sidebar(&sidebar, &apps, &active_id, &views);
                }
                SidebarCmd::Select { id } => {
                    switch_to_app(
                        &id,
                        &apps,
                        &mut active_id,
                        &mut views,
                        &window,
                        &mut web_context,
                        &sidebar,
                    );
                }
                SidebarCmd::Add { name, url, icon } => {
                    let ts = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0);
                    let id = format!("custom_{}", ts);
                    apps.push(AppEntry {
                        id: id.clone(),
                        name,
                        url,
                        icon,
                        builtin: false,
                    });
                    save_apps(&apps);
                    switch_to_app(
                        &id,
                        &apps,
                        &mut active_id,
                        &mut views,
                        &window,
                        &mut web_context,
                        &sidebar,
                    );
                }
                SidebarCmd::Remove { id } => {
                    apps.retain(|a| a.id != id || a.builtin);
                    save_apps(&apps);
                    views.remove(&id);
                    if active_id == id {
                        if let Some(first) = apps.first() {
                            let next_id = first.id.clone();
                            switch_to_app(
                                &next_id,
                                &apps,
                                &mut active_id,
                                &mut views,
                                &window,
                                &mut web_context,
                                &sidebar,
                            );
                        }
                    } else {
                        sync_sidebar(&sidebar, &apps, &active_id, &views);
                    }
                }
                SidebarCmd::Back => {
                    if let Some(wv) = views.get(&active_id) {
                        let _ = wv.evaluate_script("window.history.back()");
                    }
                }
                SidebarCmd::Forward => {
                    if let Some(wv) = views.get(&active_id) {
                        let _ = wv.evaluate_script("window.history.forward()");
                    }
                }
                SidebarCmd::Reload => {
                    if let Some(wv) = views.get(&active_id) {
                        let _ = wv.evaluate_script("window.location.reload()");
                    }
                }
            },

            _ => {}
        }
    });
}
