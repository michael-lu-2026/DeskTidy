mod backdrop;
mod browsers;
mod commands;
mod explorer_menu;
mod filedrop;
mod hotkeys;
mod i18n_tray;
mod launch;
mod logsetup;
mod model;
mod paths;
mod platform;
mod shell;
mod state;
mod store;
mod tray;
mod update;
mod util;
mod watch;
mod winctl;

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Mutex;

use tauri::Manager;

use crate::paths::Paths;
use crate::state::DeskState;

/// NSIS 安装程序语言编号 → 软件界面语言代码（18 种）。
fn app_language_from_nsis_id(id: &str) -> Option<&'static str> {
    Some(match id.trim() {
        "2052" => "zh-CN",
        "1028" => "zh-TW",
        "1033" => "en",
        "1036" => "fr",
        "1031" => "de",
        "1034" => "es",
        "1046" => "pt",
        "1040" => "it",
        "1043" => "nl",
        "1045" => "pl",
        "1049" => "ru",
        "1055" => "tr",
        "1041" => "ja",
        "1042" => "ko",
        "1066" => "vi",
        "1054" => "th",
        "1057" => "id",
        "1081" => "hi",
        _ => return None,
    })
}

/// 读取 NSIS 安装程序在首次安装时记下的语言（HKCU\Software\desktidy\DeskTidy 的 "DeskTidy Install Language"）。
#[cfg(windows)]
fn installer_language_marker() -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let sub: Vec<u16> = "Software\\desktidy\\DeskTidy".encode_utf16().chain(std::iter::once(0)).collect();
    let val: Vec<u16> = "DeskTidy Install Language".encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = vec![0u16; 64];
    let mut size = (buf.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
        .is_ok()
    };
    if !ok {
        return None;
    }
    let n = (size as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]))
}

#[cfg(not(windows))]
fn installer_language_marker() -> Option<String> {
    None
}

/// 首次安装后第一次启动：还没有 settings.json（也没有它的备份）时，
/// 把安装时选择的语言作为软件界面语言并保存。之后以软件内的设置为准。
fn adopt_installer_language(paths: &Paths, state: &DeskState, first_launch: bool) {
    if !first_launch || paths.portable {
        return;
    }
    let Some(raw) = installer_language_marker() else {
        return;
    };
    let Some(code) = app_language_from_nsis_id(&raw) else {
        log::warn!("安装程序记录的语言 {raw} 无法识别，保持默认界面语言");
        return;
    };
    let snapshot = {
        let mut guard = state.settings.lock().unwrap();
        let Some(settings) = guard.as_mut() else {
            return;
        };
        settings.general.language = code.to_string();
        settings.clone()
    };
    match store::save_settings(paths, &snapshot) {
        Ok(()) => log::info!("首次启动，界面语言采用安装时选择的 {code}"),
        Err(e) => log::warn!("保存安装时选择的界面语言失败：{e}"),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let added = explorer_menu::paths_from_args(&args);
            if !added.is_empty() {
                // 右键菜单「添加到」：交给 explorer_menu 合并后统一呼出面板
                explorer_menu::enqueue(app, added);
                return;
            }
            let app = app.clone();
            let panel = app.clone();
            let _ = app.run_on_main_thread(move || {
                let _ = winctl::show_panel(&panel, "instance");
            });
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(hotkeys::install_handler())
        .setup(|app| {
            let paths = Paths::resolve();
            if let Err(err) = paths.ensure() {
                log::error!("{err}");
            }
            logsetup::FileLog::init(paths.logs());
            log::info!("DeskTidy 启动，便携模式 {}", paths.portable);
            // 在 boot 创建默认 settings.json 之前判断是否首次启动
            let first_launch = !paths.settings_file().exists()
                && !paths.settings_file().with_file_name("settings.json.bak").exists();
            let boot = store::boot(&paths);
            let info = platform::system_info();
            let state = DeskState {
                paths: paths.clone(),
                gate: Mutex::new(()),
                data: Mutex::new(None),
                settings: Mutex::new(None),
                window_file: Mutex::new(None),
                notices: Mutex::new(Vec::new()),
                data_locked: AtomicBool::new(false),
                settings_locked: AtomicBool::new(false),
                window_locked: AtomicBool::new(false),
                blur_suspend: AtomicBool::new(false),
                geom_suspend: AtomicBool::new(false),
                panel_pinned: AtomicBool::new(false),
                hotkeys: Mutex::new(std::collections::HashMap::new()),
                hotkey_ids: Mutex::new(std::collections::HashMap::new()),
                warnings: Mutex::new(Vec::new()),
                edge: Mutex::new(None),
                hook: Mutex::new(None),
                system_dark: AtomicBool::new(info.dark),
                animations: AtomicBool::new(info.animations),
                mica: AtomicBool::new(info.mica),
                transparency: AtomicBool::new(info.transparency),
                hide_gen: AtomicU64::new(0),
                app_cache: Mutex::new(None),
                floater_session_hidden: AtomicBool::new(false),
            };
            commands::adopt(&state, boot);
            adopt_installer_language(&paths, &state, first_launch);
            if paths.desktop_lock().exists() {
                match platform::restore_locked_desktop(&paths) {
                    Ok(message) => state.notices.lock().unwrap().push(store::Notice {
                        level: "warning".into(),
                        file: "desktop".into(),
                        code: "desktop_restored".into(),
                        message,
                        bak_available: false,
                    }),
                    Err(message) => state.notices.lock().unwrap().push(store::Notice {
                        level: "error".into(),
                        file: "desktop".into(),
                        code: "desktop_restored".into(),
                        message,
                        bak_available: false,
                    }),
                }
                if let Some(settings) = state.settings.lock().unwrap().as_mut() {
                    settings.desktop.hide_icons = false;
                    let _ = store::save_settings(&paths, settings);
                }
            }
            // 旧版本里指向外部文件的自定义图标：迁移为程序目录下的副本
            {
                let hotkey = state
                    .settings
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|s| s.invoke.toggle_panel_hotkey.clone())
                    .unwrap_or_default();
                if let Some(data) = state.data.lock().unwrap().as_mut() {
                    let mut changed = false;
                    for page in data.pages.iter_mut() {
                        for cat in page.categories.iter_mut() {
                            for item in cat.items.iter_mut() {
                                let Some(icon) = item.custom_icon.clone().filter(|s| !s.trim().is_empty()) else {
                                    continue;
                                };
                                if std::path::Path::new(&icon).starts_with(paths.custom_icons()) {
                                    continue;
                                }
                                if let Ok(copy) = shell::import_custom_icon(&paths, &icon) {
                                    item.custom_icon = Some(copy);
                                    changed = true;
                                }
                            }
                        }
                    }
                    if changed {
                        let _ = store::save_data(&paths, data, &hotkey);
                    }
                }
            }
            if let Some(data) = state.data.lock().unwrap().clone() {
                shell::purge_unused_icons(&paths, &data);
                shell::purge_custom_icons(&paths, &data);
            }
            app.manage(state);
            commands::refresh_all_icons(app.handle());
            if let Err(err) = tray::install(app.handle()) {
                log::error!("{err}");
            }
            let hidden = std::env::args().any(|arg| arg == "--hidden");
            if let Err(err) = winctl::create_panel(app.handle(), !hidden) {
                log::error!("{err}");
            }
            let window_file = app.state::<DeskState>().window_or_default();
            winctl::adopt_window_size(app.handle(), &window_file);
            let settings = app.state::<DeskState>().settings_or_default();
            if settings.invoke.floater.enabled {
                let _ = winctl::ensure_floater(app.handle());
                winctl::place_floater(app.handle(), window_file.floater.x, window_file.floater.y);
            }
            if settings.invoke.edge_dock.enabled {
                winctl::start_edge(app.handle());
            }
            if settings.invoke.middle_click.mode != "off" {
                let _ = platform::start_hook(app.handle());
            }
            let _ = sync_autostart(app.handle(), settings.general.autostart);
            explorer_menu::sync(app.handle());
            // 由右键菜单「添加到」首次拉起程序时，参数里带着路径
            let launch_args: Vec<String> = std::env::args().collect();
            explorer_menu::enqueue(app.handle(), explorer_menu::paths_from_args(&launch_args));
            let _ = hotkeys::sync(app.handle());
            watch::sync(app.handle());
            winctl::apply_material_all(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::startup_state,
            commands::startup_resolve,
            commands::data_load,
            commands::page_create,
            commands::page_rename,
            commands::page_delete,
            commands::page_reorder,
            commands::category_create,
            commands::category_ensure_default,
            commands::category_rename,
            commands::category_delete,
            commands::category_place,
            commands::category_reorder,
            commands::category_set_collapsed,
            explorer_menu::explorer_add_take,
            commands::item_add_paths,
            commands::item_add_url,
            commands::item_add_apps,
            commands::item_add_system_action,
            commands::item_import_folder,
            commands::page_sync_folder,
            commands::page_auto_arrange,
            commands::page_set_auto_arrange,
            commands::item_add_folder_mirror,
            commands::icon_preview,
            commands::item_update,
            commands::item_remove,
            commands::item_place,
            commands::item_move,
            commands::item_launch,
            commands::item_reveal,
            commands::item_copy_path,
            commands::item_paste,
            commands::folder_mirror_list,
            commands::folder_mirror_open,
            commands::open_http,
            commands::browsers_list,
            commands::app_library_scan,
            commands::icons_for_items,
            commands::settings_get,
            commands::settings_update,
            commands::bg_image_set,
            commands::skin_list,
            commands::skin_import,
            commands::skin_export,
            commands::skin_delete,
            commands::panel_show,
            commands::panel_focus,
            commands::panel_hide,
            commands::panel_toggle,
            commands::hotkey_set,
            commands::autostart_set,
            commands::desktop_icons_set,
            commands::desktop_icons_restore,
            commands::data_export,
            commands::data_import,
            commands::backup_list,
            commands::backup_restore,
            commands::open_data_dir,
            commands::browse_initial_dir,
            update::update_check,
            update::update_install,
            commands::open_settings,
            commands::app_quit,
            commands::blur_set,
            commands::geom_persist_set,
            commands::panel_lock_set,
            commands::floater_pounce,
            commands::fx_report,
            commands::floater_move,
            commands::floater_reset,
            commands::floater_menu_state,
            commands::floater_session_set,
            commands::floater_prepare_menu,
            commands::floater_restore_ball,
            commands::onboarding_done,
            commands::system_info,
            commands::panel_backdrop_luma,
            commands::cursor_move_to
        ])
        .build(context)
        .expect("DeskTidy 启动失败");

    app.run(|app, event| {
        if let tauri::RunEvent::ExitRequested { .. } = event {
            platform::stop_hook(app);
            winctl::stop_edge(app);
            let paths = app.state::<DeskState>().paths.clone();
            let _ = platform::restore_locked_desktop(&paths);
            log::info!("DeskTidy 退出");
        }
    });
}

fn sync_autostart(app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    if enabled {
        app.autolaunch().enable().map_err(|e| e.to_string())
    } else {
        app.autolaunch().disable().map_err(|e| e.to_string())
    }
}
