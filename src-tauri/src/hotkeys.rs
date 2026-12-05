use std::collections::HashMap;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::state::{DeskState, HotAction};
use crate::util::{accelerator, canonical_hotkey};

pub fn install_handler() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let state = app.state::<DeskState>();
            // 用 shortcut.id() 匹配，避免 into_string() 格式与我们的 Ctrl+Alt+… 不一致导致呼出失效
            let action = state.hotkey_ids.lock().unwrap().get(&shortcut.id()).cloned();
            let action = action.or_else(|| {
                let key = normalize_plugin_shortcut(shortcut);
                state.hotkeys.lock().unwrap().get(&key).cloned()
            });
            match action {
                Some(HotAction::TogglePanel) => {
                    let _ = crate::winctl::toggle_panel(app, "hotkey");
                }
                Some(HotAction::Launch(id)) => {
                    let _ = crate::launch::launch_by_id(app, &id, false, false);
                    let _ = app.emit("hotkey:triggered", serde_json::json!({ "itemId": id }));
                }
                None => log::debug!("未绑定的快捷键 id={}", shortcut.id()),
            }
        })
        .build()
}

pub fn sync(app: &AppHandle) -> Vec<String> {
    let state = app.state::<DeskState>();
    let settings = state.settings_or_default();
    let data = state.data_ref_clone();
    let mut wanted: HashMap<String, HotAction> = HashMap::new();
    let mut warnings = Vec::new();
    if let Ok(key) = canonical_hotkey(&settings.invoke.toggle_panel_hotkey) {
        wanted.insert(key, HotAction::TogglePanel);
    } else {
        warnings.push(format!(
            "呼出快捷键无效：{}",
            settings.invoke.toggle_panel_hotkey
        ));
    }
    if let Some(data) = data {
        for page in &data.pages {
            for cat in &page.categories {
                for item in &cat.items {
                    if let Some(raw) = item.hotkey.as_ref() {
                        match canonical_hotkey(raw) {
                            Ok(key) if !wanted.contains_key(&key) => {
                                wanted.insert(key, HotAction::Launch(item.id.clone()));
                            }
                            Ok(key) => warnings.push(format!("快捷键 {key} 冲突，未注册")),
                            Err(err) => warnings.push(format!("项目「{}」的快捷键无效：{err}", item.name)),
                        }
                    }
                }
            }
        }
    }
    let _ = app.global_shortcut().unregister_all();
    let mut registered = HashMap::new();
    let mut by_id = HashMap::new();
    for (key, action) in wanted {
        match register_one(app, &key) {
            Ok(id) => {
                by_id.insert(id, action.clone());
                registered.insert(key, action);
            }
            Err(err) => warnings.push(err),
        }
    }
    *state.hotkeys.lock().unwrap() = registered;
    *state.hotkey_ids.lock().unwrap() = by_id;
    *state.warnings.lock().unwrap() = warnings.clone();
    if !warnings.is_empty() {
        log::warn!("快捷键：{}", warnings.join("；"));
        let _ = app.emit(
            "toast",
            serde_json::json!({ "message": format!("部分快捷键未能注册：{}", warnings.join("；")) }),
        );
    }
    warnings
}

pub fn register_one(app: &AppHandle, canonical: &str) -> Result<u32, String> {
    let accel = accelerator(canonical);
    let shortcut: Shortcut = accel
        .parse()
        .map_err(|e| format!("无法识别快捷键 {canonical}（{e}）"))?;
    let id = shortcut.id();
    // 先查是否已注册（parse 两份，避免 move）
    let probe: Shortcut = accel
        .parse()
        .map_err(|e| format!("无法识别快捷键 {canonical}（{e}）"))?;
    if app.global_shortcut().is_registered(probe) {
        return Ok(id);
    }
    app.global_shortcut()
        .register(shortcut)
        .map_err(|_| format!("快捷键 {canonical} 可能被其他程序占用，请换一组（例如 Ctrl+Alt+D）"))?;
    Ok(id)
}

/// 把插件回报的 `control+alt+KeyP` / `alt+Space` 等转成我们的 `Ctrl+Alt+P`
fn normalize_plugin_shortcut(shortcut: &Shortcut) -> String {
    let raw = shortcut.to_string();
    if let Ok(c) = canonical_hotkey(&raw) {
        return c;
    }
    let mut mapped = raw.replace("Key", "");
    for (a, b) in [
        ("Digit", ""),
        ("control", "Ctrl"),
        ("Control", "Ctrl"),
        ("alt", "Alt"),
        ("Alt", "Alt"),
        ("shift", "Shift"),
        ("Shift", "Shift"),
        ("super", "Win"),
        ("Super", "Win"),
        ("meta", "Win"),
        ("Meta", "Win"),
    ] {
        mapped = mapped.replace(a, b);
    }
    canonical_hotkey(&mapped).unwrap_or(mapped)
}
