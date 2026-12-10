use std::collections::HashMap;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::state::{DeskState, HotAction};
use crate::util::{accelerator, canonical_hotkey, modifier_only_mask};

fn dispatch_action(app: &AppHandle, action: HotAction) {
    match action {
        HotAction::TogglePanel => {
            let _ = crate::winctl::toggle_panel(app, "hotkey");
        }
        HotAction::OpenSearch => {
            let _ = crate::winctl::show_panel(app, "hotkey");
            let _ = app.emit("panel:focus-search", ());
        }
        HotAction::Launch(id) => {
            let _ = crate::launch::launch_by_id(app, &id, false, false);
            let _ = app.emit("hotkey:triggered", serde_json::json!({ "itemId": id }));
        }
    }
}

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
                Some(action) => dispatch_action(app, action),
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
    let search_raw = settings.search.hotkey.trim();
    if !search_raw.is_empty() {
        match canonical_hotkey(search_raw) {
            Ok(key) if !wanted.contains_key(&key) => {
                wanted.insert(key, HotAction::OpenSearch);
            }
            Ok(key) => warnings.push(format!("呼出搜索快捷键 {key} 冲突，未注册")),
            Err(err) => warnings.push(format!("呼出搜索快捷键无效：{err}")),
        }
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
    let mut mod_only: HashMap<u8, HotAction> = HashMap::new();
    for (key, action) in wanted {
        if let Some(mask) = modifier_only_mask(&key) {
            mod_only.insert(mask, action.clone());
            registered.insert(key, action);
            continue;
        }
        match register_one(app, &key) {
            Ok(id) => {
                by_id.insert(id, action.clone());
                registered.insert(key, action);
            }
            Err(err) => warnings.push(err),
        }
    }
    mod_hook::sync(app, mod_only);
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

/// 纯修饰键全局快捷键（如 Ctrl+Alt、Ctrl+Shift）：
/// Windows RegisterHotKey 不支持无主键组合，这里按需挂一个低级键盘钩子，
/// 在没有按下其他主键、松开第一个修饰键时触发。
#[cfg(windows)]
mod mod_hook {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::sync::{Mutex, OnceLock};

    use tauri::AppHandle;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU,
        VK_RSHIFT, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
        WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    use super::dispatch_action;
    use crate::state::HotAction;

    struct HookState {
        app: Option<AppHandle>,
        bindings: HashMap<u8, HotAction>,
        thread_id: Option<u32>,
    }

    static STATE: OnceLock<Mutex<HookState>> = OnceLock::new();
    static HELD: AtomicU8 = AtomicU8::new(0);
    static PEAK: AtomicU8 = AtomicU8::new(0);
    static DIRTY: AtomicBool = AtomicBool::new(false);

    fn state() -> &'static Mutex<HookState> {
        STATE.get_or_init(|| {
            Mutex::new(HookState {
                app: None,
                bindings: HashMap::new(),
                thread_id: None,
            })
        })
    }

    pub fn sync(app: &AppHandle, bindings: HashMap<u8, HotAction>) {
        let mut guard = state().lock().unwrap();
        guard.app = Some(app.clone());
        let want_running = !bindings.is_empty();
        guard.bindings = bindings;
        if want_running && guard.thread_id.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || unsafe {
                let tid = GetCurrentThreadId();
                let _ = tx.send(tid);
                let module = GetModuleHandleW(None).ok().map(Into::into);
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_proc), module, 0);
                let Ok(hook) = hook else {
                    if let Ok(mut g) = state().lock() {
                        g.thread_id = None;
                    }
                    return;
                };
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
            });
            if let Ok(tid) = rx.recv_timeout(std::time::Duration::from_secs(2)) {
                guard.thread_id = Some(tid);
            }
        } else if !want_running {
            if let Some(tid) = guard.thread_id.take() {
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
            HELD.store(0, Ordering::SeqCst);
            PEAK.store(0, Ordering::SeqCst);
            DIRTY.store(false, Ordering::SeqCst);
        }
    }

    fn mod_bit(vk: u32) -> u8 {
        if vk == VK_LCONTROL.0 as u32 || vk == VK_RCONTROL.0 as u32 || vk == VK_CONTROL.0 as u32 {
            1
        } else if vk == VK_LMENU.0 as u32 || vk == VK_RMENU.0 as u32 || vk == VK_MENU.0 as u32 {
            2
        } else if vk == VK_LSHIFT.0 as u32 || vk == VK_RSHIFT.0 as u32 || vk == VK_SHIFT.0 as u32 {
            4
        } else if vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32 {
            8
        } else {
            0
        }
    }

    unsafe extern "system" fn kbd_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam.0 != 0 {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let msg = wparam.0 as u32;
            let bit = mod_bit(info.vkCode);
            match msg {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    if bit != 0 {
                        HELD.fetch_or(bit, Ordering::SeqCst);
                        PEAK.fetch_or(bit, Ordering::SeqCst);
                    } else {
                        DIRTY.store(true, Ordering::SeqCst);
                    }
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    if bit != 0 {
                        let prev_held = HELD.fetch_and(!bit, Ordering::SeqCst);
                        let now_held = prev_held & !bit;
                        if !DIRTY.load(Ordering::SeqCst) {
                            let peak = PEAK.load(Ordering::SeqCst);
                            let matched = state().lock().ok().and_then(|g| {
                                let act = g.bindings.get(&peak).cloned()?;
                                let app = g.app.clone()?;
                                Some((app, act))
                            });
                            if let Some((app, act)) = matched {
                                DIRTY.store(true, Ordering::SeqCst);
                                let handle = app.clone();
                                let _ = app.run_on_main_thread(move || dispatch_action(&handle, act));
                            }
                        }
                        if now_held == 0 {
                            PEAK.store(0, Ordering::SeqCst);
                            DIRTY.store(false, Ordering::SeqCst);
                        }
                    }
                }
                _ => {}
            }
        }
        CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam)
    }
}

#[cfg(not(windows))]
mod mod_hook {
    use std::collections::HashMap;
    use tauri::AppHandle;
    use crate::state::HotAction;

    pub fn sync(_app: &AppHandle, _bindings: HashMap<u8, HotAction>) {}
}
