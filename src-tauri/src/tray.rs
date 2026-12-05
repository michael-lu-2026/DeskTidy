use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::DeskState;
use crate::winctl;

pub fn install(app: &AppHandle) -> Result<(), String> {
    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png")).map_err(|e| format!("托盘图标无效：{e}"))?;
    let menu = build_menu(app)?;
    let _tray = TrayIconBuilder::with_id("main")
        .icon(icon)
        .menu(&menu)
        .tooltip("DeskTidy")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let toggle = app.state::<DeskState>().settings_or_default().invoke.tray_click_toggle;
                if toggle {
                    let _ = winctl::toggle_panel(app, "tray");
                } else {
                    let _ = winctl::show_panel(app, "tray");
                }
            }
        })
        .build(app)
        .map_err(|e| format!("无法创建托盘：{e}"))?;
    Ok(())
}

pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("main") else { return };
    if let Ok(menu) = build_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "show-floater" => {
            let _ = set_floater_session(app, true);
        }
        "floater" => {
            let _ = toggle_floater_setting(app);
        }
        "show" => {
            if winctl::panel_visible(app) {
                winctl::hide_panel(app);
            } else {
                let _ = winctl::show_panel(app, "tray");
            }
            refresh(app);
        }
        "settings" => {
            let app2 = app.clone();
            std::thread::spawn(move || {
                let _ = winctl::open_settings(&app2, None);
            });
        }
        "autostart" => {
            let enabled = !app.state::<DeskState>().settings_or_default().general.autostart;
            let _ = crate::commands::set_autostart(app, enabled);
        }
        "restore-icons" => {
            let _ = crate::commands::restore_icons_menu(app);
        }
        "quit" => {
            crate::platform::stop_hook(app);
            winctl::stop_edge(app);
            let paths = app.state::<DeskState>().paths.clone();
            let _ = crate::platform::restore_locked_desktop(&paths);
            app.exit(0);
        }
        _ => {}
    }
}

/// 托盘勾选「悬浮窗」：与设置页开关一致；勾选=显示，取消=关闭并写入设置
fn toggle_floater_setting(app: &AppHandle) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let state = app.state::<DeskState>();
    let session_hidden = state.floater_session_hidden.load(Ordering::SeqCst);
    let turn_on = {
        let mut guard = state.settings.lock().unwrap();
        let settings = guard.as_mut().ok_or_else(|| "设置尚未加载".to_string())?;
        let currently_on = settings.invoke.floater.enabled && !session_hidden;
        let turn_on = !currently_on;
        settings.invoke.floater.enabled = turn_on;
        if turn_on {
            state.floater_session_hidden.store(false, Ordering::SeqCst);
        }
        crate::store::save_settings(&state.paths, settings)?;
        let snapshot = settings.clone();
        drop(guard);
        let _ = app.emit("settings:changed", &snapshot);
        turn_on
    };
    if turn_on {
        let pos = state.window_or_default().floater;
        let app2 = app.clone();
        std::thread::spawn(move || {
            let _ = winctl::ensure_floater(&app2);
            winctl::place_floater(&app2, pos.x, pos.y);
            winctl::restore_floater_if_enabled(&app2);
        });
    } else {
        state.floater_session_hidden.store(false, Ordering::SeqCst);
        winctl::close_floater(app);
    }
    refresh(app);
    let _ = app.emit("floater:session", serde_json::json!({ "hidden": false }));
    Ok(())
}

/// 本次运行内开关悬浮球。关掉只隐藏，不改设置文件。
pub fn set_floater_session(app: &AppHandle, enabled: bool) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    use tauri::Size;
    let state = app.state::<DeskState>();
    if enabled {
        state.floater_session_hidden.store(false, Ordering::SeqCst);
        if !state.settings_or_default().invoke.floater.enabled {
            if let Some(settings) = state.settings.lock().unwrap().as_mut() {
                settings.invoke.floater.enabled = true;
                let _ = crate::store::save_settings(&state.paths, settings);
                let _ = app.emit("settings:changed", settings.clone());
            }
        }
        let pos = state.window_or_default().floater;
        let app2 = app.clone();
        std::thread::spawn(move || {
            let _ = winctl::ensure_floater(&app2);
            if let Some(floater) = app2.get_webview_window("floater") {
                let _ = floater.set_size(Size::Logical(tauri::LogicalSize::new(68.0, 68.0)));
            }
            winctl::place_floater(&app2, pos.x, pos.y);
            winctl::restore_floater_if_enabled(&app2);
        });
    } else {
        state.floater_session_hidden.store(true, Ordering::SeqCst);
        if let Some(floater) = app.get_webview_window("floater") {
            let _ = floater.set_size(Size::Logical(tauri::LogicalSize::new(68.0, 68.0)));
            let _ = floater.hide();
        }
    }
    refresh(app);
    let _ = app.emit(
        "floater:session",
        serde_json::json!({ "hidden": !enabled }),
    );
    Ok(())
}

fn build_menu(app: &AppHandle) -> Result<Menu<tauri::Wry>, String> {
    let state = app.state::<DeskState>();
    let settings = state.settings_or_default();
    let lang = settings.general.language.as_str();
    let tr = |key: &str| crate::i18n_tray::t(lang, key);
    let session_hidden = state
        .floater_session_hidden
        .load(std::sync::atomic::Ordering::SeqCst);
    let floater_on = settings.invoke.floater.enabled && !session_hidden;
    let show_floater;
    let show_label = if winctl::panel_visible(app) {
        tr("隐藏面板")
    } else {
        tr("显示面板")
    };
    let show = MenuItem::with_id(app, "show", show_label, true, None::<&str>).map_err(|e| e.to_string())?;
    let floater = CheckMenuItem::with_id(app, "floater", tr("悬浮窗"), true, floater_on, None::<&str>)
        .map_err(|e| e.to_string())?;
    let settings_item =
        MenuItem::with_id(app, "settings", tr("设置…"), true, None::<&str>).map_err(|e| e.to_string())?;
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        tr("开机启动"),
        true,
        settings.general.autostart,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let sep = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let quit = MenuItem::with_id(app, "quit", tr("退出"), true, None::<&str>).map_err(|e| e.to_string())?;
    let mut items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = Vec::new();
    // 本次关掉悬浮球后，托盘提供入口把它再打开
    if session_hidden && settings.invoke.floater.enabled {
        show_floater = MenuItem::with_id(app, "show-floater", tr("显示悬浮球"), true, None::<&str>)
            .map_err(|e| e.to_string())?;
        items.push(&show_floater);
    }
    items.push(&show);
    items.push(&floater);
    items.push(&settings_item);
    items.push(&autostart);
    let restore;
    if settings.desktop.hide_icons || state.paths.desktop_lock().exists() {
        restore = MenuItem::with_id(app, "restore-icons", tr("恢复桌面图标"), true, None::<&str>)
            .map_err(|e| e.to_string())?;
        items.push(&restore);
    }
    items.push(&sep);
    items.push(&quit);
    Menu::with_items(app, &items).map_err(|e| e.to_string())
}
