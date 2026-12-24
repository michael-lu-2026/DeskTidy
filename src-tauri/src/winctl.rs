use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::json;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::model::WindowFile;
use crate::platform;
use crate::state::{DeskState, EdgeRun};
use crate::store;

pub fn create_panel(app: &AppHandle, show: bool) -> Result<(), String> {
    let state = app.state::<DeskState>();
    let window_file = state.window_or_default();
    let width = window_file.panel.width.clamp(420.0, 4000.0);
    let height = window_file.panel.height.clamp(320.0, 3000.0);
    // 默认不置顶；仅锁定面板时才 always-on-top，未锁定时可被其他窗口遮挡
    let window = WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("panel.html".into()))
        .title("DeskTidy")
        .inner_size(width, height)
        .min_inner_size(420.0, 320.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(false)
        .skip_taskbar(true)
        .visible(false)
        .resizable(true)
        .shadow(true)
        .focused(false)
        // wry 自带拖放只认文件路径，AppsFolder 会被标成禁止；改由 filedrop.rs 统一处理
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| format!("无法创建面板：{e}"))?;
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        crate::platform::set_panel_hwnd(hwnd.0 as isize);
    }
    let app_handle = app.clone();
    window.on_window_event(move |event| handle_panel_event(&app_handle, event));
    apply_material_all(app);
    crate::filedrop::attach(app);
    if show {
        let _ = show_panel(app, "startup");
    }
    Ok(())
}

/// 仅「已锁定且未打开设置」时主面板置顶；打开设置时主面板/设置都可被其他窗口遮挡，但不失焦隐藏
pub fn apply_panel_topmost(app: &AppHandle) {
    let pinned = app.state::<DeskState>().panel_pinned.load(Ordering::SeqCst);
    let settings_open = app.get_webview_window("settings").is_some();
    if let Some(panel) = app.get_webview_window("panel") {
        let _ = panel.set_always_on_top(pinned && !settings_open);
    }
}

pub fn open_settings(app: &AppHandle, tab: Option<&str>) -> Result<(), String> {
    // 设置窗不置顶：可被其他应用遮挡；存在时由 maybe_blur_hide 保住主面板不收起
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.set_always_on_top(false);
        apply_panel_topmost(app);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        if let Some(tab) = tab {
            let _ = app.emit("settings:tab", tab);
        }
        return Ok(());
    }
    let url = match tab {
        Some(t) if !t.is_empty() => format!("settings.html?tab={t}"),
        _ => "settings.html".into(),
    };
    let window = WebviewWindowBuilder::new(app, "settings", WebviewUrl::App(url.into()))
        .title("设置")
        .inner_size(840.0, 600.0)
        .min_inner_size(640.0, 480.0)
        .center()
        .resizable(true)
        .always_on_top(false)
        .visible(true)
        .build()
        .map_err(|e| format!("无法打开设置：{e}"))?;
    apply_panel_topmost(app);
    let app_handle = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            apply_panel_topmost(&app_handle);
            if let Some(panel) = app_handle.get_webview_window("panel") {
                if panel.is_visible().unwrap_or(false) {
                    let _ = panel.set_focus();
                }
            }
            nudge_blur_hide(&app_handle);
        }
    });
    let _ = window.set_focus();
    Ok(())
}

pub fn ensure_floater(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window("floater").is_some() {
        return Ok(());
    }
    let _window = WebviewWindowBuilder::new(app, "floater", WebviewUrl::App("floater.html".into()))
        .title("DeskTidy")
        .inner_size(68.0, 68.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .visible(true)
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| e.to_string())?;
    place_floater(app, None, None);
    crate::filedrop::attach_floater(app);
    ensure_fx(app);
    Ok(())
}

// 小猫跃向面板的过场画在一个透明、鼠标穿透的置顶窗口里（fx.html）。
// 平时隐藏，点击悬浮窗时铺到「猫 + 面板」的范围上，播完再隐藏。
static FX_LOADED: AtomicBool = AtomicBool::new(false);
static FX_RUN: AtomicU32 = AtomicU32::new(0);
static FX_STAGE: AtomicU8 = AtomicU8::new(0);
const FX_READY: u8 = 1;
const FX_REVEAL: u8 = 2;
const FX_DONE: u8 = 3;

fn ensure_fx(app: &AppHandle) {
    if app.get_webview_window("fx").is_some() {
        return;
    }
    FX_LOADED.store(false, Ordering::SeqCst);
    let built = WebviewWindowBuilder::new(app, "fx", WebviewUrl::App("fx.html".into()))
        .title("DeskTidy")
        .inner_size(320.0, 240.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .disable_drag_drop_handler()
        .build();
    // 建不出来也不要紧：点击时会直接显示面板
    if let Ok(window) = built {
        let _ = window.set_ignore_cursor_events(true);
    }
}

/// 过场页面汇报进度：loaded 页面就绪；ready 已画出小猫；reveal 该显示面板了；done 播完
pub fn fx_report(run: u32, stage: &str) {
    let code = match stage {
        "loaded" => {
            FX_LOADED.store(true, Ordering::SeqCst);
            return;
        }
        "ready" => FX_READY,
        "reveal" => FX_REVEAL,
        "done" => FX_DONE,
        _ => return,
    };
    if run == FX_RUN.load(Ordering::SeqCst) {
        FX_STAGE.fetch_max(code, Ordering::SeqCst);
    }
}

fn wait_fx(stage: u8, timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while Instant::now() < deadline {
        if FX_STAGE.load(Ordering::SeqCst) >= stage {
            return true;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    FX_STAGE.load(Ordering::SeqCst) >= stage
}

/// 点击悬浮窗：小猫一跃到面板位置蹲下，化成粒子变成面板。
/// 过场播不了（关了动画、过场窗口没就绪等）时直接显示面板。
pub fn pounce_floater(app: &AppHandle, look: serde_json::Value) -> Result<(), String> {
    let floater = app.get_webview_window("floater");
    if let Some(floater) = floater.as_ref() {
        if play_pounce(app, floater, look) {
            return Ok(());
        }
        let _ = floater.hide();
    }
    show_panel(app, "floater")
}

fn play_pounce(app: &AppHandle, floater: &tauri::WebviewWindow, look: serde_json::Value) -> bool {
    let state = app.state::<DeskState>();
    if !(state.settings_or_default().appearance.animations && state.animations.load(Ordering::SeqCst)) {
        return false;
    }
    if !FX_LOADED.load(Ordering::SeqCst) {
        return false;
    }
    let (Some(fx), Some(panel)) = (app.get_webview_window("fx"), app.get_webview_window("panel")) else {
        return false;
    };
    if panel.is_visible().unwrap_or(false) {
        return false;
    }
    // 先把还没显示的面板摆到位，量出它真正会出现的位置，小猫就往那里跳
    if !state.geom_suspend.load(Ordering::SeqCst) {
        let saved = state.window_or_default();
        adopt_window_size(app, &saved);
        place_panel(app, "floater");
    }
    let (Ok(cat), Ok(panel_pos), Ok(panel_size)) =
        (floater.inner_position(), panel.inner_position(), panel.inner_size())
    else {
        return false;
    };
    let scale = floater.scale_factor().unwrap_or(1.0);
    let side = 68.0 * scale;
    let (cx, cy) = (cat.x as f64, cat.y as f64);
    let (px, py) = (panel_pos.x as f64, panel_pos.y as f64);
    let (pw, ph) = (panel_size.width as f64, panel_size.height as f64);
    // 过场窗口盖住猫和面板，四周留出跃起和粒子飞散的余量
    let left = cx.min(px) - 110.0 * scale;
    let top = cy.min(py) - 210.0 * scale;
    let right = (cx + side).max(px + pw) + 110.0 * scale;
    let bottom = (cy + side).max(py + ph) + 90.0 * scale;
    let _ = fx.set_position(PhysicalPosition::new(left, top));
    let _ = fx.set_size(PhysicalSize::new(right - left, bottom - top));
    let _ = fx.set_position(PhysicalPosition::new(left, top));
    let origin = fx
        .inner_position()
        .map(|p| (p.x as f64, p.y as f64))
        .unwrap_or((left.round(), top.round()));

    FX_STAGE.store(0, Ordering::SeqCst);
    let run = FX_RUN.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = fx.show();
    let _ = app.emit(
        "fx:pounce",
        json!({
            "run": run,
            "win": { "x": origin.0, "y": origin.1 },
            "cat": { "x": cx, "y": cy },
            "panel": { "x": px, "y": py, "w": pw, "h": ph },
            "look": look,
        }),
    );
    // 过场里的猫画出来以后才收起悬浮窗，交接时不会闪一下
    if !wait_fx(FX_READY, 700) {
        FX_RUN.fetch_add(1, Ordering::SeqCst);
        let _ = fx.hide();
        let _ = app.emit("fx:cancel", ());
        return false;
    }
    let _ = floater.hide();
    wait_fx(FX_REVEAL, 4000);
    let _ = show_panel_with(app, "floater", false);
    let _ = app.emit("fx:revealed", json!({ "run": run }));
    wait_fx(FX_DONE, 2500);
    let _ = fx.hide();
    true
}

pub fn restore_floater_if_enabled(app: &AppHandle) {
    let state = app.state::<DeskState>();
    if !state.settings_or_default().invoke.floater.enabled {
        return;
    }
    if state
        .floater_session_hidden
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    if let Some(floater) = app.get_webview_window("floater") {
        let _ = floater.show();
        let _ = app.emit("floater:appear", ());
    }
}

/// 展开悬浮球菜单：按工作区边缘夹紧位置，避免贴边显示不全。返回小球原始物理坐标以便关闭时还原。
pub fn prepare_floater_menu(app: &AppHandle, width: f64, height: f64) -> Result<(f64, f64), String> {
    let floater = app
        .get_webview_window("floater")
        .ok_or_else(|| "悬浮球窗口不存在".to_string())?;
    let pos = floater.outer_position().map_err(|e| e.to_string())?;
    let scale = floater.scale_factor().unwrap_or(1.0);
    let phys_w = (width * scale).round() as i32;
    let phys_h = (height * scale).round() as i32;
    let pad = (8.0 * scale).round() as i32;
    let (left, top, right, bottom) = work_area_at(pos.x, pos.y);
    let mut x = pos.x;
    let mut y = pos.y;
    // 右侧不够 → 向左展开；底部不够 → 向上展开
    if x + phys_w > right - pad {
        x = right - pad - phys_w;
    }
    if y + phys_h > bottom - pad {
        y = bottom - pad - phys_h;
    }
    if x < left + pad {
        x = left + pad;
    }
    if y < top + pad {
        y = top + pad;
    }
    let _ = floater.set_size(tauri::Size::Logical(LogicalSize::new(width, height)));
    let _ = floater.set_position(PhysicalPosition::new(x as f64, y as f64));
    Ok((pos.x as f64, pos.y as f64))
}

pub fn restore_floater_ball(app: &AppHandle, x: f64, y: f64) -> Result<(), String> {
    let floater = app
        .get_webview_window("floater")
        .ok_or_else(|| "悬浮球窗口不存在".to_string())?;
    let _ = floater.set_size(tauri::Size::Logical(LogicalSize::new(68.0, 68.0)));
    let _ = floater.set_position(PhysicalPosition::new(x, y));
    Ok(())
}

fn work_area_at(x: i32, y: i32) -> (i32, i32, i32, i32) {
    #[cfg(windows)]
    {
        use std::mem::size_of;
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        unsafe {
            let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut info).as_bool() {
                let r = info.rcWork;
                return (r.left, r.top, r.right, r.bottom);
            }
        }
    }
    // 回退：主屏全屏范围
    (0, 0, 1920, 1080)
}

pub fn close_floater(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("floater") {
        let _ = window.close();
    }
    if let Some(window) = app.get_webview_window("fx") {
        let _ = window.close();
    }
}

pub fn place_floater(app: &AppHandle, x: Option<f64>, y: Option<f64>) {
    let Some(window) = app.get_webview_window("floater") else { return };
    let (x, y) = match (x, y) {
        (Some(x), Some(y)) => (x, y),
        _ => default_floater_pos(app),
    };
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

fn default_floater_pos(app: &AppHandle) -> (f64, f64) {
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);
    let side = 68.0 * scale;
    let margin = 16.0 * scale;
    // 默认落在工作区右下角（任务栏右上方 / 托盘旁），避开任务栏
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let pos = monitor.position();
        let (left, top, right, bottom) = work_area_at(
            pos.x + (monitor.size().width as i32 / 2),
            pos.y + (monitor.size().height as i32 / 2),
        );
        let x = (right as f64 - side - margin).max(left as f64 + margin);
        let y = (bottom as f64 - side - margin).max(top as f64 + margin);
        return (x, y);
    }
    (40.0, 40.0)
}

pub fn move_floater(app: &AppHandle, x: f64, y: f64) -> Result<(), String> {
    place_floater(app, Some(x), Some(y));
    let state = app.state::<DeskState>();
    if state.window_locked.load(Ordering::SeqCst) {
        return Ok(());
    }
    let mut window = state.window_or_default();
    window.floater.x = Some(x);
    window.floater.y = Some(y);
    store::save_window(&state.paths, &window)?;
    *state.window_file.lock().unwrap() = Some(window);
    Ok(())
}

pub fn reset_floater(app: &AppHandle) -> Result<(), String> {
    let (x, y) = default_floater_pos(app);
    move_floater(app, x, y)
}

pub fn show_panel(app: &AppHandle, source: &str) -> Result<(), String> {
    show_panel_with(app, source, true)
}

/// place 为假时不再重新摆放：小猫过场已经提前把面板摆到位了
fn show_panel_with(app: &AppHandle, source: &str, place: bool) -> Result<(), String> {
    let Some(window) = app.get_webview_window("panel") else {
        return Err("面板还没有创建".into());
    };
    app.state::<DeskState>().hide_gen.fetch_add(1, Ordering::SeqCst);
    if source != "edge" {
        app.state::<DeskState>()
            .edge
            .lock()
            .unwrap()
            .as_ref()
            .map(|edge| edge.owned.store(false, Ordering::SeqCst));
    }
    // 皮肤坞等临时加宽时 geom_suspend 为真。文件对话框结束也会再调显示，
    // 这时不能套回已保存尺寸，否则主窗口会在皮肤坞还开着时突然缩回去。
    let suspended = app.state::<DeskState>().geom_suspend.load(Ordering::SeqCst);
    if !suspended && place {
        let saved = app.state::<DeskState>().window_or_default();
        adopt_window_size(app, &saved);
        place_panel(app, source);
    }
    let _ = window.show();
    apply_panel_topmost(app);
    crate::filedrop::attach(app);
    let _ = window.set_focus();
    let _ = app.emit("panel:shown", json!({ "source": source }));
    refresh_tray(app);
    Ok(())
}

/// 文件对话框结束后把焦点还给已经显示的面板，不改尺寸和位置。
pub fn focus_panel(app: &AppHandle) {
    let Some(window) = app.get_webview_window("panel") else { return };
    let _ = window.show();
    apply_panel_topmost(app);
    let _ = window.set_focus();
}

pub fn hide_panel(app: &AppHandle) {
    let state = app.state::<DeskState>();
    let animate = state.settings_or_default().appearance.animations && state.animations.load(Ordering::SeqCst);
    let gen = state.hide_gen.fetch_add(1, Ordering::SeqCst) + 1;
    if animate {
        let _ = app.emit("panel:hide-anim", ());
        let app2 = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(140));
            if app2.state::<DeskState>().hide_gen.load(Ordering::SeqCst) == gen {
                finish_hide(&app2);
            }
        });
    } else {
        finish_hide(app);
    }
}

fn finish_hide(app: &AppHandle) {
    let state = app.state::<DeskState>();
    if state.panel_pinned.swap(false, Ordering::SeqCst) {
        let _ = app.emit("panel:lock", json!({ "locked": false }));
    }
    // 主面板收起时关掉设置窗；下次呼出不再带着上次的设置/皮肤状态
    close_settings(app);
    // 隐藏前先还原为已保存尺寸，避免皮肤坞拉宽后带着大窗体消失
    let saved = state.window_or_default();
    adopt_window_size(app, &saved);
    if let Some(window) = app.get_webview_window("panel") {
        let _ = window.set_always_on_top(false);
        let _ = window.hide();
    }
    restore_floater_if_enabled(app);
    if let Some(edge) = app.state::<DeskState>().edge.lock().unwrap().as_ref() {
        edge.owned.store(false, Ordering::SeqCst);
    }
    let _ = app.emit("panel:hidden", json!({ "source": "hide" }));
    refresh_tray(app);
}

/// 关掉设置窗（若开着）。主面板隐藏时调用，避免下次呼出又跟着出现。
pub fn close_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.close();
    }
    apply_panel_topmost(app);
}

pub fn toggle_panel(app: &AppHandle, source: &str) -> Result<(), String> {
    let visible = app
        .get_webview_window("panel")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if visible {
        hide_panel(app);
        Ok(())
    } else {
        show_panel(app, source)
    }
}

pub fn panel_visible(app: &AppHandle) -> bool {
    app.get_webview_window("panel")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

fn place_panel(app: &AppHandle, source: &str) {
    let Some(window) = app.get_webview_window("panel") else { return };
    let state = app.state::<DeskState>();
    let settings = state.settings_or_default();
    let saved = state.window_or_default();
    if source == "edge" && settings.invoke.edge_dock.enabled {
        if let Some((x, y)) = edge_point(app, &settings.invoke.edge_dock.edge, &settings.invoke.edge_dock.monitor) {
            let _ = window.set_position(PhysicalPosition::new(x, y));
            return;
        }
    }
    let mode = position_mode_for_source(&settings, source);
    match mode.as_str() {
        "remember" => {
            if let (Some(x), Some(y)) = (saved.panel.x, saved.panel.y) {
                let _ = window.set_position(PhysicalPosition::new(x, y));
                return;
            }
            center_panel(app);
        }
        "cursor" => position_near_cursor(app, &settings.panel.cursor_anchor, &settings.panel.page_nav),
        _ => center_panel(app),
    }
}

/// 快捷键用 hotkey 配置；鼠标中键/悬浮球/托盘用 mouse；其余默认居中偏好跟鼠标
fn position_mode_for_source(settings: &crate::model::SettingsFile, source: &str) -> String {
    match source {
        "hotkey" => settings.panel.hotkey_position_mode.clone(),
        "middle" | "floater" | "tray" => settings.panel.mouse_position_mode.clone(),
        _ => {
            // startup / command / instance 等：优先记住位置，否则居中
            if settings.panel.mouse_position_mode == "remember"
                || settings.panel.hotkey_position_mode == "remember"
            {
                "remember".into()
            } else {
                "center".into()
            }
        }
    }
}

fn center_panel(app: &AppHandle) {
    let Some(window) = app.get_webview_window("panel") else { return };
    let monitor = cursor_monitor(app).or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else { return };
    let pos = monitor.position();
    let size = monitor.size();
    let outer = window.outer_size().unwrap_or(tauri::PhysicalSize::new(720, 520));
    let x = pos.x + (size.width as i32 - outer.width as i32) / 2;
    let y = pos.y + (size.height as i32 - outer.height as i32) / 2;
    let _ = window.set_position(PhysicalPosition::new(x as f64, y as f64));
}

fn position_near_cursor(app: &AppHandle, anchor: &str, page_nav: &str) {
    let Some(window) = app.get_webview_window("panel") else { return };
    let (cx, cy) = cursor_xy().unwrap_or((200, 200));
    let outer = window.outer_size().unwrap_or(tauri::PhysicalSize::new(720, 520));
    let scale = window.scale_factor().unwrap_or(1.0);
    let w = outer.width as f64;
    let h = outer.height as f64;
    // 顶栏约 48px；顶/底标签约 40px；侧栏约 120px
    let topbar = 48.0 * scale;
    let tab_h = 40.0 * scale;
    let side_w = 120.0 * scale;
    let (mut x, mut y) = match anchor {
        // 光标在面板上：第一行（顶栏）水平居中；兼容旧值 topRight
        "topRow" | "topRight" => (cx as f64 - w * 0.5, cy as f64 - topbar * 0.5),
        // 光标落在页面/分类导航条上
        "categoryBar" => match page_nav {
            "sidebar" => (cx as f64 - side_w * 0.5, cy as f64 - h * 0.5),
            "right" => (cx as f64 - (w - side_w * 0.5), cy as f64 - h * 0.5),
            "bottom" => (cx as f64 - w * 0.5, cy as f64 - (h - tab_h * 0.5)),
            _ => (cx as f64 - w * 0.5, cy as f64 - (topbar + tab_h * 0.5)),
        },
        // 光标为面板中心
        _ => (cx as f64 - w * 0.5, cy as f64 - h * 0.5),
    };
    let monitor = cursor_monitor(app).or_else(|| app.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let pos = monitor.position();
        let size = monitor.size();
        let max_x = pos.x as f64 + size.width as f64 - w - 8.0;
        let max_y = pos.y as f64 + size.height as f64 - h - 8.0;
        x = x.clamp(pos.x as f64 + 8.0, max_x.max(pos.x as f64));
        y = y.clamp(pos.y as f64 + 8.0, max_y.max(pos.y as f64));
    }
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

fn cursor_monitor(app: &AppHandle) -> Option<tauri::Monitor> {
    let (x, y) = cursor_xy()?;
    let monitors = app.available_monitors().ok()?;
    monitors.into_iter().find(|m| {
        let pos = m.position();
        let size = m.size();
        x >= pos.x && y >= pos.y && x < pos.x + size.width as i32 && y < pos.y + size.height as i32
    })
}

fn cursor_xy() -> Option<(i32, i32)> {
    #[cfg(windows)]
    unsafe {
        let mut pt = windows::Win32::Foundation::POINT::default();
        windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt).ok()?;
        return Some((pt.x, pt.y));
    }
    #[cfg(not(windows))]
    None
}

fn edge_point(app: &AppHandle, edge: &str, monitor_mode: &str) -> Option<(f64, f64)> {
    let window = app.get_webview_window("panel")?;
    let monitor = if monitor_mode == "cursor" {
        cursor_monitor(app).or_else(|| app.primary_monitor().ok().flatten())
    } else {
        app.primary_monitor().ok().flatten()
    }?;
    let pos = monitor.position();
    let size = monitor.size();
    let outer = window.outer_size().unwrap_or(tauri::PhysicalSize::new(720, 520));
    let x = match edge {
        "left" => pos.x as f64,
        "right" => pos.x as f64 + size.width as f64 - outer.width as f64,
        _ => pos.x as f64 + (size.width as f64 - outer.width as f64) / 2.0,
    };
    let y = if edge == "top" {
        pos.y as f64
    } else {
        pos.y as f64 + (size.height as f64 - outer.height as f64) / 2.0
    };
    Some((x, y))
}

pub fn apply_material_all(app: &AppHandle) {
    let settings = app.state::<DeskState>().settings_or_default();
    let info = platform::system_info();
    let mut material = settings.appearance.material.clone();
    // 液态/透明玻璃靠 CSS 折射，系统亚克力会整窗磨砂，必须关掉
    let texture = settings.appearance.texture.as_str();
    let liquid_like = matches!(texture, "liquid" | "clear" | "video" | "lens");
    if liquid_like {
        material = "none".into();
    }
    if material == "mica" && !info.mica {
        material = "acrylic".into();
    }
    if material == "acrylic" && (!info.acrylic || !info.transparency) {
        material = "none".into();
    }
    let dark = match settings.appearance.theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => info.dark,
    };
    for label in ["panel"] {
        if let Some(window) = app.get_webview_window(label) {
            if apply_material_window(&window, &material, dark).is_err() && material != "none" {
                let _ = apply_material_window(&window, "none", dark);
                let _ = app.emit("toast", json!({ "message": "当前系统用不了这种窗口材质，已改用纯色。" }));
            }
        }
    }
    app.state::<DeskState>().system_dark.store(dark, Ordering::SeqCst);
    app.state::<DeskState>().animations.store(info.animations, Ordering::SeqCst);
    app.state::<DeskState>().mica.store(info.mica, Ordering::SeqCst);
    app.state::<DeskState>().transparency.store(info.transparency, Ordering::SeqCst);
}

fn apply_material_window(window: &tauri::WebviewWindow, material: &str, _dark: bool) -> Result<(), String> {
    let _ = window_vibrancy::clear_mica(window);
    let _ = window_vibrancy::clear_acrylic(window);
    match material {
        // 使用极低 alpha 的系统亚克力毛玻璃，保证失焦也保持模糊，颜色和透明度完全交给前端滑杆与配色控制
        "mica" | "acrylic" => window_vibrancy::apply_acrylic(window, Some((0, 0, 0, 1))).map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

pub fn start_edge(app: &AppHandle) {
    if app.state::<DeskState>().edge.lock().unwrap().is_some() {
        // 线程已在运行，每次循环会自动读取最新的 edge_dock 配置，无需重启
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let owned = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let owned2 = owned.clone();
    let app2 = app.clone();
    let thread = std::thread::spawn(move || edge_loop(app2, stop2, owned2));
    app.state::<DeskState>().edge.lock().unwrap().replace(EdgeRun {
        stop,
        owned,
        thread: Some(thread),
    });
    log::info!("边缘吸附已开启");
}

pub fn stop_edge(app: &AppHandle) {
    if let Some(mut run) = app.state::<DeskState>().edge.lock().unwrap().take() {
        run.stop.store(true, Ordering::SeqCst);
        // 不在主线程 join，避免与后台线程里的窗口查询发生死锁；线程会在 50ms 内自行退出
        let _ = run.thread.take();
        log::info!("边缘吸附已关闭");
    }
}

fn edge_loop(app: AppHandle, stop: Arc<AtomicBool>, owned: Arc<AtomicBool>) {
    let mut since: Option<Instant> = None;
    let mut left_at: Option<Instant> = None;
    while !stop.load(Ordering::SeqCst) {
        let settings = app.state::<DeskState>().settings_or_default();
        let dock = settings.invoke.edge_dock;
        if !dock.enabled {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        }
        if let Some((x, y)) = cursor_xy() {
            let hit = cursor_on_edge(&app, x, y, &dock.edge, &dock.monitor);
            let inside = cursor_in_panel(&app, x, y);
            if hit {
                left_at = None;
                if since.is_none() {
                    since = Some(Instant::now());
                }
                let waited = since.unwrap_or_else(Instant::now).elapsed() >= Duration::from_millis(dock.hover_delay_ms as u64);
                if waited && !panel_visible(&app) {
                    owned.store(true, Ordering::SeqCst);
                    let _ = show_panel(&app, "edge");
                }
            } else if inside {
                since = None;
                left_at = None;
            } else {
                since = None;
                if owned.load(Ordering::SeqCst)
                    && panel_visible(&app)
                    && !app.state::<DeskState>().panel_pinned.load(Ordering::SeqCst)
                    && app.get_webview_window("settings").is_none()
                {
                    if left_at.is_none() {
                        left_at = Some(Instant::now());
                    }
                    if left_at.unwrap_or_else(Instant::now).elapsed() >= Duration::from_millis(280) {
                        hide_panel(&app);
                        owned.store(false, Ordering::SeqCst);
                        left_at = None;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn cursor_on_edge(app: &AppHandle, x: i32, y: i32, edge: &str, monitor_mode: &str) -> bool {
    let monitor = if monitor_mode == "cursor" {
        cursor_monitor(app)
    } else {
        app.primary_monitor().ok().flatten()
    };
    let Some(monitor) = monitor else { return false };
    let pos = monitor.position();
    let size = monitor.size();
    let right = pos.x + size.width as i32 - 1;
    let bottom = pos.y + size.height as i32 - 1;
    let on_monitor = x >= pos.x && x <= right && y >= pos.y && y <= bottom;
    if monitor_mode == "cursor" && !on_monitor {
        return false;
    }
    match edge {
        "left" => (x - pos.x).abs() <= 2 && y >= pos.y && y <= bottom,
        "right" => (right - x).abs() <= 2 && y >= pos.y && y <= bottom,
        "top" => (y - pos.y).abs() <= 2 && x >= pos.x && x <= right,
        _ => false,
    }
}

fn left_mouse_down() -> bool {
    #[cfg(windows)]
    unsafe {
        (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x01) as u16 & 0x8000) != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn cursor_in_panel(app: &AppHandle, x: i32, y: i32) -> bool {
    let Some(window) = app.get_webview_window("panel") else { return false };
    let Ok(pos) = window.outer_position() else { return false };
    let Ok(size) = window.outer_size() else { return false };
    x >= pos.x - 8 && y >= pos.y - 8 && x <= pos.x + size.width as i32 + 8 && y <= pos.y + size.height as i32 + 8
}

fn handle_panel_event(app: &AppHandle, event: &tauri::WindowEvent) {
    match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_panel(app);
        }
        tauri::WindowEvent::Focused(false) => {
            let app2 = app.clone();
            std::thread::spawn(move || {
                // 如果鼠标左键正按住（例如从桌面拖图标过来），等到鼠标抬起后再判断是否隐藏
                let mut waited_drag = false;
                let mut ticks = 0u32;
                while left_mouse_down() && ticks < 750 {
                    waited_drag = true;
                    ticks += 1;
                    std::thread::sleep(Duration::from_millis(40));
                }
                std::thread::sleep(Duration::from_millis(120));
                if waited_drag {
                    if let Some((x, y)) = cursor_xy() {
                        if cursor_in_panel(&app2, x, y) {
                            return;
                        }
                    }
                }
                maybe_blur_hide(&app2);
            });
        }
        tauri::WindowEvent::Resized(size) => {
            if size.width > 0 && size.height > 0 {
                remember_size(app, size.width, size.height);
            }
        }
        tauri::WindowEvent::Moved(pos) => remember_position(app, pos.x as f64, pos.y as f64),
        tauri::WindowEvent::DragDrop(drop) => handle_drop(app, drop),
        tauri::WindowEvent::ThemeChanged(theme) => {
            let dark = matches!(theme, tauri::Theme::Dark);
            app.state::<DeskState>().system_dark.store(dark, Ordering::SeqCst);
            let _ = app.emit("theme:changed", if dark { "dark" } else { "light" });
        }
        _ => {}
    }
}

pub fn nudge_blur_hide(app: &AppHandle) {
    maybe_blur_hide(app);
}

fn maybe_blur_hide(app: &AppHandle) {
    let state = app.state::<DeskState>();
    if !state.settings_or_default().general.hide_panel_on_blur {
        return;
    }
    if state.blur_suspend.load(Ordering::SeqCst) || state.panel_pinned.load(Ordering::SeqCst) {
        return;
    }
    if let Some(panel) = app.get_webview_window("panel") {
        if panel.is_focused().unwrap_or(false) {
            return;
        }
    }
    if app.get_webview_window("settings").is_some() {
        return;
    }
    for label in ["floater"] {
        if let Some(window) = app.get_webview_window(label) {
            if window.is_focused().unwrap_or(false) {
                return;
            }
        }
    }
    if panel_visible(app) {
        hide_panel(app);
    }
}

fn remember_size(app: &AppHandle, width: u32, height: u32) {
    let state = app.state::<DeskState>();
    if state.window_locked.load(Ordering::SeqCst) || state.geom_suspend.load(Ordering::SeqCst) {
        return;
    }
    let Some(window) = app.get_webview_window("panel") else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    // Resized 给的是客户区物理像素；与 create_panel / set_size 的 inner 口径一致
    let logical_w = ((width as f64 / scale) * 10.0).round() / 10.0;
    let logical_h = ((height as f64 / scale) * 10.0).round() / 10.0;
    if logical_w < 420.0 || logical_h < 320.0 {
        return;
    }
    let mut file = state.window_or_default();
    if (file.panel.width - logical_w).abs() < 0.5 && (file.panel.height - logical_h).abs() < 0.5 {
        return;
    }
    file.panel.width = logical_w.clamp(420.0, 4000.0);
    file.panel.height = logical_h.clamp(320.0, 3000.0);
    if store::save_window(&state.paths, &file).is_ok() {
        *state.window_file.lock().unwrap() = Some(file);
    }
}

fn remember_position(app: &AppHandle, x: f64, y: f64) {
    let state = app.state::<DeskState>();
    if state.window_locked.load(Ordering::SeqCst) || state.geom_suspend.load(Ordering::SeqCst) {
        return;
    }
    let panel = &state.settings_or_default().panel;
    if panel.mouse_position_mode != "remember" && panel.hotkey_position_mode != "remember" {
        return;
    }
    let mut file = state.window_or_default();
    file.panel.x = Some(x);
    file.panel.y = Some(y);
    if store::save_window(&state.paths, &file).is_ok() {
        *state.window_file.lock().unwrap() = Some(file);
    }
}

fn handle_drop(app: &AppHandle, drop: &tauri::DragDropEvent) {
    let Some(window) = app.get_webview_window("panel") else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    match drop {
        tauri::DragDropEvent::Enter { position, .. } => {
            let _ = app.emit("drop:hover", json!({ "x": position.x / scale, "y": position.y / scale }));
        }
        tauri::DragDropEvent::Over { position } => {
            let _ = app.emit("drop:hover", json!({ "x": position.x / scale, "y": position.y / scale }));
        }
        tauri::DragDropEvent::Drop { .. } => {
            // 拖入文件由 filedrop.rs 的 COM 目标统一处理（emit drop:files），
            // 这里不再重复发送，否则同一次拖放会添加两个图标。
        }
        tauri::DragDropEvent::Leave => {
            let _ = app.emit("drop:leave", json!({}));
        }
        _ => {}
    }
}

pub fn adopt_window_size(app: &AppHandle, file: &WindowFile) {
    let Some(window) = app.get_webview_window("panel") else { return };
    let state = app.state::<DeskState>();
    let width = file.panel.width.clamp(420.0, 4000.0);
    let height = file.panel.height.clamp(320.0, 3000.0);
    // 程序化套尺寸时不要回写，否则会把临时几何锁进配置
    let was = state.geom_suspend.swap(true, Ordering::SeqCst);
    let _ = window.set_size(LogicalSize::new(width, height));
    state.geom_suspend.store(was, Ordering::SeqCst);
}

fn refresh_tray(app: &AppHandle) {
    crate::tray::refresh(app);
}

pub fn _join(thread: JoinHandle<()>) {
    let _ = thread;
}
