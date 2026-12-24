use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;

use serde::Serialize;
use serde_json::json;
use std::io::Read;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::model::*;
use crate::shell::{self, AppEntry};
use crate::state::DeskState;
use crate::store::{self, ItemPatch};
use crate::util::{canonical_hotkey, validate_name};
use crate::{hotkeys, platform, watch, winctl};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupPayload {
    pub data: Option<AppData>,
    pub settings: SettingsFile,
    pub window: WindowFile,
    pub notices: Vec<store::Notice>,
    pub data_locked: bool,
    pub settings_locked: bool,
    pub window_locked: bool,
    pub hotkey_warnings: Vec<String>,
    pub system: platform::SystemInfo,
    pub icons: Vec<IconRef>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconRef {
    pub item_id: String,
    pub path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddPayload {
    pub added: Vec<Item>,
    pub failed: Vec<FailRow>,
    pub data: AppData,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailRow {
    pub path: String,
    pub reason: String,
}

fn commit(app: &AppHandle, mutate: impl FnOnce(&mut AppData) -> Result<(), String>) -> Result<AppData, String> {
    let state = app.state::<DeskState>();
    let _gate = state.gate.lock().unwrap();
    if state.data_locked.load(Ordering::SeqCst) {
        return Err("数据文件还没通过校验。请先处理启动提示，或退出后用编辑器修好再打开。".into());
    }
    let hotkey = state.settings_or_default().invoke.toggle_panel_hotkey.clone();
    {
        let mut guard = state.data.lock().unwrap();
        let data = guard.as_mut().ok_or("数据尚未加载")?;
        mutate(data)?;
        store::validate_data(data, &hotkey)?;
        store::save_data(&state.paths, data, &hotkey)?;
    }
    let snapshot = state.data_ref_clone().ok_or("数据尚未加载")?;
    let _ = app.emit("data:changed", ());
    watch::sync(app);
    Ok(snapshot)
}

/// 启动时检查所有项目的图标：版本或尺寸变了就重新提取，否则直接用缓存。
pub fn refresh_all_icons(app: &AppHandle) {
    let ids: Vec<String> = {
        let state = app.state::<DeskState>();
        let guard = state.data.lock().unwrap();
        guard
            .as_ref()
            .map(|d| {
                d.pages
                    .iter()
                    .flat_map(|p| p.categories.iter())
                    .flat_map(|c| c.items.iter())
                    .map(|i| i.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    };
    queue_icons(app, ids);
}

fn queue_icons(app: &AppHandle, ids: Vec<String>) {
    let app = app.clone();
    std::thread::spawn(move || {
        for id in ids {
            let state = app.state::<DeskState>();
            let item = state.data.lock().unwrap().as_ref().and_then(|d| store::find_item(d, &id).cloned());
            let Some(item) = item else { continue };
            let appearance = state.settings_or_default().appearance;
            let px = match appearance.icon_size.as_str() {
                "small" => 64,
                "large" => 128,
                "custom" => {
                    let n = appearance.icon_px.clamp(24, 96);
                    (n * 2).clamp(48, 160)
                }
                _ => 96,
            };
            let Some(key) = shell::ensure_item_icon(&state.paths, &item, px) else { continue };
            let hotkey = state.settings_or_default().invoke.toggle_panel_hotkey.clone();
            let _gate = state.gate.lock().unwrap();
            if let Some(data) = state.data.lock().unwrap().as_mut() {
                let changed = match store::find_item_mut(data, &id) {
                    Some(found) if found.icon_key.as_deref() != Some(key.as_str()) => {
                        found.icon_key = Some(key.clone());
                        true
                    }
                    _ => false,
                };
                if changed {
                    let _ = store::save_data(&state.paths, data, &hotkey);
                }
            }
            if let Some(path) = shell::icon_path(&state.paths, &key) {
                let _ = app.emit("icon:ready", json!({ "itemId": id, "path": path }));
            }
        }
    });
}

fn icons_of(state: &DeskState, data: &AppData) -> Vec<IconRef> {
    let mut icons = Vec::new();
    for page in &data.pages {
        for cat in &page.categories {
            for item in &cat.items {
                if let Some(key) = &item.icon_key {
                    if let Some(path) = shell::icon_path(&state.paths, key) {
                        icons.push(IconRef { item_id: item.id.clone(), path });
                    }
                }
            }
        }
    }
    icons
}

#[tauri::command]
pub fn startup_state(state: State<DeskState>) -> StartupPayload {
    let data = state.data_ref_clone();
    let icons = data.as_ref().map(|d| icons_of(&state, d)).unwrap_or_default();
    StartupPayload {
        data,
        settings: state.settings_or_default(),
        window: state.window_or_default(),
        notices: state.notices.lock().unwrap().clone(),
        data_locked: state.data_locked.load(Ordering::SeqCst),
        settings_locked: state.settings_locked.load(Ordering::SeqCst),
        window_locked: state.window_locked.load(Ordering::SeqCst),
        hotkey_warnings: state.warnings.lock().unwrap().clone(),
        system: platform::system_info(),
        icons,
    }
}

#[tauri::command]
pub fn startup_resolve(app: AppHandle, file: String, action: String) -> Result<StartupPayload, String> {
    let state = app.state::<DeskState>();
    if action == "quit" {
        app.exit(0);
        return Ok(startup_state(app.state()));
    }
    match action.as_str() {
        "bak" => store::recover_from_bak(&state.paths, &file)?,
        "default" => store::use_default_file(&state.paths, &file)?,
        _ => return Err("未知的处理方式".into()),
    }
    reload_from_disk(&app)?;
    apply_runtime(&app);
    Ok(startup_state(app.state()))
}

pub fn reload_from_disk(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<DeskState>();
    let boot = store::boot(&state.paths);
    adopt(state.inner(), boot);
    Ok(())
}

pub fn adopt(state: &DeskState, boot: store::Boot) {
    match boot.data {
        store::Loaded::Ready(value) => {
            *state.data.lock().unwrap() = Some(value);
            state.data_locked.store(false, Ordering::SeqCst);
        }
        store::Loaded::Rejected { .. } => {
            *state.data.lock().unwrap() = None;
            state.data_locked.store(true, Ordering::SeqCst);
        }
    }
    match boot.settings {
        store::Loaded::Ready(value) => {
            *state.settings.lock().unwrap() = Some(value);
            state.settings_locked.store(false, Ordering::SeqCst);
        }
        store::Loaded::Rejected { .. } => {
            *state.settings.lock().unwrap() = None;
            state.settings_locked.store(true, Ordering::SeqCst);
        }
    }
    match boot.window {
        store::Loaded::Ready(value) => {
            *state.window_file.lock().unwrap() = Some(value);
            state.window_locked.store(false, Ordering::SeqCst);
        }
        store::Loaded::Rejected { .. } => {
            *state.window_file.lock().unwrap() = None;
            state.window_locked.store(true, Ordering::SeqCst);
        }
    }
    *state.notices.lock().unwrap() = boot.notices;
}

fn apply_runtime(app: &AppHandle) {
    let settings = app.state::<DeskState>().settings_or_default();
    if settings.invoke.edge_dock.enabled {
        winctl::start_edge(app);
    } else {
        winctl::stop_edge(app);
    }
    if settings.invoke.middle_click.mode != "off" {
        let _ = platform::start_hook(app);
    } else {
        platform::stop_hook(app);
    }
    if settings.invoke.floater.enabled {
        let state = app.state::<DeskState>();
        if state
            .floater_session_hidden
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            if let Some(floater) = app.get_webview_window("floater") {
                let _ = floater.hide();
            }
        } else {
            let pos = state.window_or_default().floater;
            let app2 = app.clone();
            std::thread::spawn(move || {
                let _ = winctl::ensure_floater(&app2);
                winctl::place_floater(&app2, pos.x, pos.y);
            });
        }
    } else {
        app.state::<DeskState>()
            .floater_session_hidden
            .store(false, std::sync::atomic::Ordering::SeqCst);
        winctl::close_floater(app);
    }
    let _ = set_autostart_flag(app, settings.general.autostart);
    crate::explorer_menu::sync(app);
    winctl::apply_material_all(app);
    let _ = hotkeys::sync(app);
    watch::sync(app);
    crate::tray::refresh(app);
}

#[tauri::command]
pub fn data_load(state: State<DeskState>) -> Result<AppData, String> {
    state.data_ref_clone().ok_or_else(|| "数据尚未加载".into())
}

#[tauri::command]
pub fn page_create(app: AppHandle, name: Option<String>) -> Result<AppData, String> {
    commit(&app, |data| {
        store::create_page(data, name.clone())?;
        Ok(())
    })
}

#[tauri::command]
pub fn page_rename(app: AppHandle, id: String, name: String) -> Result<AppData, String> {
    commit(&app, |data| store::rename_page(data, &id, &name))
}

#[tauri::command]
pub fn page_delete(app: AppHandle, id: String, strategy: String, target_page_id: Option<String>) -> Result<AppData, String> {
    commit(&app, |data| store::delete_page(data, &id, &strategy, target_page_id.as_deref()))
}

#[tauri::command]
pub fn page_reorder(app: AppHandle, ids: Vec<String>) -> Result<AppData, String> {
    commit(&app, |data| store::reorder_pages(data, &ids))
}

#[tauri::command]
pub fn category_create(app: AppHandle, page_id: String, name: Option<String>) -> Result<AppData, String> {
    commit(&app, |data| {
        store::create_category(data, &page_id, name.clone())?;
        Ok(())
    })
}

#[tauri::command]
pub fn category_ensure_default(app: AppHandle, page_id: String) -> Result<AppData, String> {
    commit(&app, |data| store::ensure_default_category(data, &page_id).map(|_| ()))
}

#[tauri::command]
pub fn category_rename(app: AppHandle, id: String, name: String) -> Result<AppData, String> {
    commit(&app, |data| store::rename_category(data, &id, &name))
}

#[tauri::command]
pub fn category_delete(
    app: AppHandle,
    id: String,
    strategy: String,
    target_category_id: Option<String>,
) -> Result<AppData, String> {
    commit(&app, |data| store::delete_category(data, &id, &strategy, target_category_id.as_deref()))
}

#[tauri::command]
pub fn category_place(app: AppHandle, id: String, x: f64, y: f64) -> Result<AppData, String> {
    commit(&app, |data| {
        for page in &mut data.pages {
            if let Some(cat) = page.categories.iter_mut().find(|c| c.id == id) {
                cat.pos_x = Some(x.max(0.0));
                cat.pos_y = Some(y.max(0.0));
                cat.updated_at = crate::util::now_iso();
                return Ok(());
            }
        }
        Err("找不到分类".into())
    })
}

#[tauri::command]
pub fn category_reorder(app: AppHandle, page_id: String, ids: Vec<String>) -> Result<AppData, String> {
    commit(&app, |data| store::reorder_categories(data, &page_id, &ids))
}

#[tauri::command]
pub fn category_set_collapsed(app: AppHandle, id: String, collapsed: bool) -> Result<AppData, String> {
    commit(&app, |data| store::set_collapsed(data, &id, collapsed))
}

#[tauri::command]
pub fn item_add_paths(
    app: AppHandle,
    paths: Vec<String>,
    category_id: String,
    force: Option<bool>,
    grid_col: Option<u32>,
    grid_row: Option<u32>,
    grid_wrap: Option<u32>,
) -> Result<AddPayload, String> {
    let force = force.unwrap_or(false);
    let mut added = Vec::new();
    let mut failed = Vec::new();
    let mut ids = Vec::new();
    let mut place_col = grid_col;
    let mut place_row = grid_row;
    let wrap = grid_wrap.unwrap_or_else(|| grid_col.map(|c| (c + 1).max(6)).unwrap_or(6)).max(1);
    let data = commit(&app, |data| {
        for path in &paths {
            match shell::classify_path(Path::new(path)) {
                Ok(item) => match store::push_item(data, &category_id, item.clone(), force) {
                    Ok(()) => {
                        ids.push(item.id.clone());
                        if let (Some(col), Some(row)) = (place_col, place_row) {
                            let _ = assign_grid(data, &category_id, &item.id, col, row);
                            let next_col = col + 1;
                            if next_col >= wrap {
                                place_col = Some(0);
                                place_row = Some(row + 1);
                            } else {
                                place_col = Some(next_col);
                            }
                        }
                        if let Some(stored) = store::find_item(data, &item.id).cloned() {
                            added.push(stored);
                        } else {
                            added.push(item);
                        }
                    }
                    Err(reason) => failed.push(FailRow { path: path.clone(), reason }),
                },
                Err(reason) => failed.push(FailRow { path: path.clone(), reason }),
            }
        }
        Ok(())
    })?;
    queue_icons(&app, ids);
    Ok(AddPayload { added, failed, data })
}

#[tauri::command]
pub fn item_add_url(app: AppHandle, url: String, name: Option<String>, category_id: String) -> Result<AddPayload, String> {
    let url = normalize_url(&url)?;
    let name = match name {
        Some(name) if !name.trim().is_empty() => validate_name(&name)?,
        _ => host_label(&url),
    };
    let mut item = store::new_item("url", &name);
    item.url = Some(url.clone());
    let id = item.id.clone();
    let mut failed = Vec::new();
    let stored = item.clone();
    let data = commit(&app, |data| {
        if let Err(reason) = store::push_item(data, &category_id, item.clone(), false) {
            failed.push(FailRow { path: url.clone(), reason });
        }
        Ok(())
    })?;
    if failed.is_empty() {
        queue_favicon(app.clone(), id, url.clone());
    }
    let added = if failed.is_empty() { vec![stored] } else { Vec::new() };
    Ok(AddPayload { added, failed, data })
}

#[tauri::command]
pub fn item_add_apps(
    app: AppHandle,
    apps: Vec<AppEntry>,
    category_id: String,
    grid_col: Option<u32>,
    grid_row: Option<u32>,
    grid_wrap: Option<u32>,
) -> Result<AddPayload, String> {
    let mut added = Vec::new();
    let mut failed = Vec::new();
    let mut ids = Vec::new();
    let mut place_col = grid_col;
    let mut place_row = grid_row;
    let wrap = grid_wrap.unwrap_or_else(|| grid_col.map(|c| (c + 1).max(6)).unwrap_or(6)).max(1);
    let icon_paths = app.state::<DeskState>().paths.clone();
    let data = commit(&app, |data| {
        for app_entry in &apps {
            let mut item = store::new_item(&app_entry.kind, &app_entry.name);
            item.source_path = app_entry.source_path.clone();
            item.target = app_entry.target.clone();
            item.args = app_entry.args.clone();
            item.working_dir = app_entry.working_dir.clone();
            item.aumid = app_entry.aumid.clone();
            if let Some(hint) = app_entry.icon_hint.as_deref() {
                let hint_path = Path::new(hint);
                if hint_path.is_file() && hint.to_ascii_lowercase().ends_with(".png") {
                    if let Ok(bytes) = std::fs::read(hint_path) {
                        if let Some(stored) = shell::store_drop_icon(&icon_paths, &bytes) {
                            item.custom_icon = Some(stored);
                        }
                    }
                    let _ = std::fs::remove_file(hint_path);
                } else {
                    item.icon_hint = Some(hint.to_string());
                }
            }
            match store::push_item(data, &category_id, item.clone(), false) {
                Ok(()) => {
                    ids.push(item.id.clone());
                    if let (Some(col), Some(row)) = (place_col, place_row) {
                        let _ = assign_grid(data, &category_id, &item.id, col, row);
                        let next_col = col + 1;
                        if next_col >= wrap {
                            place_col = Some(0);
                            place_row = Some(row + 1);
                        } else {
                            place_col = Some(next_col);
                        }
                    }
                    if let Some(stored) = store::find_item(data, &item.id).cloned() {
                        added.push(stored);
                    } else {
                        added.push(item);
                    }
                }
                Err(reason) => failed.push(FailRow {
                    path: app_entry.name.clone(),
                    reason,
                }),
            }
        }
        Ok(())
    })?;
    queue_icons(&app, ids);
    Ok(AddPayload { added, failed, data })
}

#[tauri::command]
pub fn item_add_system_action(app: AppHandle, action_ids: Vec<String>, category_id: String) -> Result<AddPayload, String> {
    let mut added = Vec::new();
    let mut failed = Vec::new();
    let data = commit(&app, |data| {
        for action_id in &action_ids {
            if !crate::model::action_ids().contains(&action_id.as_str()) {
                failed.push(FailRow { path: action_id.clone(), reason: "未知的系统操作".into() });
                continue;
            }
            let mut item = store::new_item("system_action", action_label(action_id));
            item.action_id = Some(action_id.clone());
            match store::push_item(data, &category_id, item.clone(), false) {
                Ok(()) => added.push(item),
                Err(reason) => failed.push(FailRow { path: action_id.clone(), reason }),
            }
        }
        Ok(())
    })?;
    Ok(AddPayload { added, failed, data })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFolderPayload {
    pub page_id: String,
    pub added: Vec<Item>,
    pub failed: Vec<FailRow>,
    pub data: AppData,
}

/// 新建顶栏面板（名=文件夹名），绑定路径并导入该层内容；之后每次打开会再同步。
#[tauri::command]
pub fn item_import_folder(app: AppHandle, path: String, force: Option<bool>) -> Result<ImportFolderPayload, String> {
    let force = force.unwrap_or(false);
    let folder = Path::new(&path);
    if !folder.is_dir() {
        return Err("请选择一个文件夹".into());
    }
    let page_name = folder
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "未命名面板".into());
    let child_paths = shell::list_top_level_entries(folder)?;

    let mut added = Vec::new();
    let mut failed = Vec::new();
    let mut ids = Vec::new();
    let mut page_id = String::new();
    let data = commit(&app, |data| {
        page_id = store::create_page(data, Some(page_name.clone()))?;
        if let Some(page) = data.pages.iter_mut().find(|p| p.id == page_id) {
            page.folder_sync_path = Some(path.clone());
            // 文件夹面板：自动排列从创建起就是勾选状态
            page.auto_arrange = true;
        }
        let category_id = store::ensure_default_category(data, &page_id)?;
        for child in &child_paths {
            let path_str = child.to_string_lossy().to_string();
            match shell::classify_path(child) {
                Ok(item) => match store::push_item(data, &category_id, item.clone(), force) {
                    Ok(()) => {
                        ids.push(item.id.clone());
                        added.push(item);
                    }
                    Err(reason) => failed.push(FailRow {
                        path: path_str,
                        reason,
                    }),
                },
                Err(reason) => failed.push(FailRow {
                    path: path_str,
                    reason,
                }),
            }
        }
        store::auto_arrange_page(data, &page_id, 8)?;
        Ok(())
    })?;
    queue_icons(&app, ids);
    Ok(ImportFolderPayload {
        page_id,
        added,
        failed,
        data,
    })
}

/// 打开绑定了文件夹的面板时调用：按磁盘顶层内容增删同步。
#[tauri::command]
pub fn page_sync_folder(app: AppHandle, page_id: String) -> Result<AppData, String> {
    let mut new_ids = Vec::new();
    let data = commit(&app, |data| {
        new_ids = store::sync_page_folder(data, &page_id)?;
        Ok(())
    })?;
    if !new_ids.is_empty() {
        queue_icons(&app, new_ids);
    }
    Ok(data)
}

#[tauri::command]
pub fn page_auto_arrange(app: AppHandle, page_id: String, cols: Option<u32>) -> Result<AppData, String> {
    commit(&app, |data| store::auto_arrange_page(data, &page_id, cols.unwrap_or(6)))
}

#[tauri::command]
pub fn page_set_auto_arrange(
    app: AppHandle,
    page_id: String,
    enabled: bool,
    cols: Option<u32>,
) -> Result<AppData, String> {
    commit(&app, |data| store::set_page_auto_arrange(data, &page_id, enabled, cols.unwrap_or(6)))
}

#[tauri::command]
pub fn item_add_folder_mirror(app: AppHandle, path: String, category_id: String) -> Result<AddPayload, String> {
    let folder = Path::new(&path);
    if !folder.is_dir() {
        return Err("请选择一个文件夹".into());
    }
    let name = folder.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "文件夹".into());
    let mut item = store::new_item("folder_mirror", &name);
    item.target = Some(path.clone());
    item.source_path = Some(path.clone());
    let id = item.id.clone();
    let stored = item.clone();
    let mut failed = Vec::new();
    let data = commit(&app, |data| {
        if let Err(reason) = store::push_item(data, &category_id, item.clone(), false) {
            failed.push(FailRow { path: path.clone(), reason });
        }
        Ok(())
    })?;
    if failed.is_empty() {
        queue_icons(&app, vec![id]);
        watch::sync(&app);
    }
    let added = if failed.is_empty() { vec![stored] } else { Vec::new() };
    Ok(AddPayload { added, failed, data })
}

/// 属性页预览：从 exe / dll / lnk 等抽第一个图标，返回可显示的 PNG 路径。
#[tauri::command]
pub fn icon_preview(state: State<DeskState>, path: String) -> Result<String, String> {
    shell::preview_icon(&state.paths, path.trim())
}

#[tauri::command]
pub fn item_update(
    app: AppHandle,
    id: String,
    name: Option<String>,
    hotkey: Option<String>,
    clear_hotkey: Option<bool>,
    run_as_admin: Option<bool>,
    target: Option<String>,
    source_path: Option<String>,
    args: Option<String>,
    working_dir: Option<String>,
    url: Option<String>,
    aumid: Option<String>,
    custom_icon: Option<String>,
    clear_custom_icon: Option<bool>,
) -> Result<AppData, String> {
    let normalized = if clear_hotkey.unwrap_or(false) {
        Some(None)
    } else if let Some(hotkey) = hotkey {
        Some(Some(canonical_hotkey(&hotkey)?))
    } else {
        None
    };
    if let Some(Some(key)) = &normalized {
        ensure_hotkey_free(&app, key, Some(&id))?;
        if let Err(err) = hotkeys::register_one(&app, key) {
            return Err(err);
        }
    }
    let url = match url {
        Some(raw) => Some(normalize_url(&raw)?),
        None => None,
    };
    // 手动指定的图标：转成 PNG 存进程序数据目录，之后不再依赖原文件
    let custom_icon = match custom_icon {
        Some(raw) if !raw.trim().is_empty() => {
            let state = app.state::<DeskState>();
            Some(shell::import_custom_icon(&state.paths, raw.trim())?)
        }
        other => other,
    };
    let refresh = target.is_some()
        || source_path.is_some()
        || url.is_some()
        || custom_icon.is_some()
        || clear_custom_icon.unwrap_or(false);
    let data = commit(&app, |data| {
        store::update_item(
            data,
            &id,
            ItemPatch {
                name,
                hotkey: normalized.clone(),
                run_as_admin,
                target,
                source_path,
                args,
                working_dir,
                url,
                aumid,
                custom_icon,
                clear_custom_icon: clear_custom_icon.unwrap_or(false),
                icon_key: None,
            },
        )
    })?;
    let _ = hotkeys::sync(&app);
    if refresh {
        let updated = data
            .pages
            .iter()
            .flat_map(|page| page.categories.iter())
            .flat_map(|cat| cat.items.iter())
            .find(|item| item.id == id);
        let refresh_favicon = updated.is_some_and(|item| {
            item.kind == "url" && item.custom_icon.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true)
        });
        if refresh_favicon {
            if let Some(favicon_url) = updated.and_then(|item| item.url.clone()) {
                queue_favicon(app.clone(), id.clone(), favicon_url);
            }
        } else {
            queue_icons(&app, vec![id]);
        }
    }
    Ok(data)
}

fn queue_favicon(app: AppHandle, id: String, url: String) {
    std::thread::spawn(move || {
        if let Some(bytes) = shell::favicon_png(&url) {
            let state = app.state::<DeskState>();
            if let Some(key) = shell::store_favicon(&state.paths, &bytes) {
                let hotkey = state.settings_or_default().invoke.toggle_panel_hotkey.clone();
                let _gate = state.gate.lock().unwrap();
                if let Some(data) = state.data.lock().unwrap().as_mut() {
                    if let Some(found) = store::find_item_mut(data, &id) {
                        if found.custom_icon.as_ref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
                            return;
                        }
                        found.icon_key = Some(key.clone());
                        let _ = store::save_data(&state.paths, data, &hotkey);
                    }
                }
                if let Some(path) = shell::icon_path(&state.paths, &key) {
                    let _ = app.emit("icon:ready", json!({ "itemId": id, "path": path }));
                }
            }
        }
    });
}

fn ensure_hotkey_free(app: &AppHandle, key: &str, except: Option<&str>) -> Result<(), String> {
    let state = app.state::<DeskState>();
    let settings = state.settings_or_default();
    let panel = canonical_hotkey(&settings.invoke.toggle_panel_hotkey).unwrap_or(settings.invoke.toggle_panel_hotkey);
    if except != Some("__toggle_panel__") && key == panel {
        return Err(format!("快捷键 {key} 已用于呼出面板"));
    }
    let search_raw = settings.search.hotkey.trim();
    if except != Some("__open_search__") && !search_raw.is_empty() {
        if canonical_hotkey(search_raw).ok().as_deref() == Some(key) {
            return Err(format!("快捷键 {key} 已用于呼出搜索"));
        }
    }
    if let Some(data) = state.data_ref_clone() {
        for page in data.pages {
            for cat in page.categories {
                for item in cat.items {
                    if except == Some(item.id.as_str()) {
                        continue;
                    }
                    if item.hotkey.as_deref().and_then(|h| canonical_hotkey(h).ok()).as_deref() == Some(key) {
                        return Err(format!("快捷键 {key} 已被「{}」使用", item.name));
                    }
                }
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub fn item_remove(app: AppHandle, ids: Vec<String>) -> Result<AppData, String> {
    let data = commit(&app, |data| store::remove_items(data, &ids))?;
    let _ = hotkeys::sync(&app);
    Ok(data)
}

fn assign_grid(data: &mut AppData, category_id: &str, item_id: &str, col: u32, row: u32) -> Result<(), String> {
    for page in &mut data.pages {
        if let Some(cat) = page.categories.iter_mut().find(|c| c.id == category_id) {
            materialize_grid(&mut cat.items);
            make_room(&mut cat.items, item_id, col, row);
            if let Some(item) = cat.items.iter_mut().find(|it| it.id == item_id) {
                item.grid_col = Some(col);
                item.grid_row = Some(row);
                item.updated_at = crate::util::now_iso();
                return Ok(());
            }
            return Err("找不到要落位的项目".into());
        }
    }
    Err("找不到目标分类".into())
}

fn materialize_grid(items: &mut [crate::model::Item]) {
    let cols: u32 = 6;
    let mut used = std::collections::HashSet::new();
    for it in items.iter() {
        if let (Some(c), Some(r)) = (it.grid_col, it.grid_row) {
            used.insert((c, r));
        }
    }
    let mut ac = 0u32;
    let mut ar = 0u32;
    for it in items.iter_mut() {
        if it.grid_col.is_some() && it.grid_row.is_some() {
            continue;
        }
        while used.contains(&(ac, ar)) {
            ac += 1;
            if ac >= cols {
                ac = 0;
                ar += 1;
            }
        }
        it.grid_col = Some(ac);
        it.grid_row = Some(ar);
        used.insert((ac, ar));
    }
}

/// 把目标格子 (col, row) 及右侧连续占用的图标依次向右顺延 1 格，腾出空间挤进去，绝不重叠
fn make_room(items: &mut [crate::model::Item], skip_id: &str, col: u32, row: u32) {
    let mut cur_col = col;
    let mut to_shift: Vec<usize> = Vec::new();
    while let Some(idx) = items
        .iter()
        .position(|it| it.id != skip_id && it.grid_col == Some(cur_col) && it.grid_row == Some(row))
    {
        to_shift.push(idx);
        cur_col += 1;
    }
    let now = crate::util::now_iso();
    for idx in to_shift.into_iter().rev() {
        if let Some(c) = items[idx].grid_col {
            items[idx].grid_col = Some(c + 1);
            items[idx].updated_at = now.clone();
        }
    }
}

#[tauri::command]
pub fn item_place(
    app: AppHandle,
    id: String,
    category_id: String,
    col: u32,
    row: u32,
    _from_col: Option<u32>,
    _from_row: Option<u32>,
    _swap_id: Option<String>,
) -> Result<AppData, String> {
    commit(&app, |data| {
        let mut found = None;
        for page in &mut data.pages {
            for cat in &mut page.categories {
                if let Some(pos) = cat.items.iter().position(|it| it.id == id) {
                    if cat.id == category_id {
                        materialize_grid(&mut cat.items);
                        make_room(&mut cat.items, &id, col, row);
                        let it = &mut cat.items[pos];
                        it.grid_col = Some(col);
                        it.grid_row = Some(row);
                        it.updated_at = crate::util::now_iso();
                        return Ok(());
                    }
                    found = Some(cat.items.remove(pos));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let mut item = found.ok_or_else(|| "找不到要移动的项目".to_string())?;
        item.grid_col = Some(col);
        item.grid_row = Some(row);
        item.updated_at = crate::util::now_iso();
        for page in &mut data.pages {
            if let Some(cat) = page.categories.iter_mut().find(|c| c.id == category_id) {
                materialize_grid(&mut cat.items);
                make_room(&mut cat.items, &item.id, col, row);
                cat.items.push(item);
                return Ok(());
            }
        }
        Err("找不到目标分类".into())
    })
}

#[tauri::command]
pub fn item_move(app: AppHandle, id: String, target_category_id: String, index: usize) -> Result<AppData, String> {
    commit(&app, |data| store::move_item(data, &id, &target_category_id, index))
}

#[tauri::command]
pub fn item_launch(app: AppHandle, id: String, confirmed: Option<bool>, as_admin: Option<bool>) -> Result<shell::LaunchResult, String> {
    crate::launch::launch_by_id(&app, &id, as_admin.unwrap_or(false), confirmed.unwrap_or(false))
}

#[tauri::command]
pub fn item_reveal(state: State<DeskState>, id: String) -> Result<(), String> {
    let data = state.data_ref_clone().ok_or("数据尚未加载")?;
    let item = store::find_item(&data, &id).cloned().ok_or("找不到项目")?;
    shell::reveal(&item)
}

#[tauri::command]
pub fn item_copy_path(state: State<DeskState>, id: String) -> Result<String, String> {
    let data = state.data_ref_clone().ok_or("数据尚未加载")?;
    let item = store::find_item(&data, &id).cloned().ok_or("找不到项目")?;
    let path = item
        .source_path
        .clone()
        .filter(|s| !s.is_empty())
        .or(item.target.clone())
        .or(item.url.clone())
        .ok_or("这个项目没有路径")?;
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("无法写入剪贴板：{e}"))?;
    clipboard.set_text(path.clone()).map_err(|e| format!("无法写入剪贴板：{e}"))?;
    Ok(path)
}

#[tauri::command]
pub fn item_paste(app: AppHandle, category_id: String) -> Result<AddPayload, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let text = clipboard.get_text().map_err(|_| "剪贴板里没有文本".to_string())?;
    let text = text.trim().to_string();
    if text.starts_with("http://") || text.starts_with("https://") {
        return item_add_url(app, text, None, category_id);
    }
    if Path::new(&text).exists() {
        return item_add_paths(app, vec![text], category_id, Some(false), None, None, None);
    }
    Err("剪贴板里不是文件路径或网址".into())
}

#[tauri::command]
pub fn folder_mirror_list(state: State<DeskState>, item_id: String, relative_path: Option<String>) -> Result<Vec<shell::DirRow>, String> {
    let data = state.data_ref_clone().ok_or("数据尚未加载")?;
    let item = store::find_item(&data, &item_id).ok_or("找不到实时文件夹")?;
    if item.kind != "folder_mirror" {
        return Err("这不是实时文件夹".into());
    }
    let root = item.target.clone().ok_or("没有映射路径")?;
    let show_hidden = state.settings_or_default().folder_mirror.show_hidden;
    shell::list_folder(Path::new(&root), relative_path.as_deref().unwrap_or(""), show_hidden)
}

#[tauri::command]
pub fn folder_mirror_open(state: State<DeskState>, item_id: String, relative_path: String) -> Result<(), String> {
    let data = state.data_ref_clone().ok_or("数据尚未加载")?;
    let item = store::find_item(&data, &item_id).ok_or("找不到实时文件夹")?;
    if item.kind != "folder_mirror" {
        return Err("这不是实时文件夹".into());
    }
    let root = item.target.clone().ok_or("没有映射路径")?;
    shell::open_inside(Path::new(&root), &relative_path)
}

#[tauri::command]
pub fn open_http(url: String, browser: Option<String>) -> Result<(), String> {
    let url = normalize_url(&url)?;
    let id = browser.as_deref().unwrap_or("system");
    crate::browsers::open_http(&url, id)
}

#[tauri::command]
pub fn browsers_list(state: State<DeskState>) -> Vec<crate::browsers::BrowserInfo> {
    crate::browsers::list(&state.paths)
}

#[tauri::command]
pub fn app_library_scan(state: State<DeskState>) -> Result<Vec<AppEntry>, String> {
    if let Some((at, list)) = state.app_cache.lock().unwrap().clone() {
        if at.elapsed() < std::time::Duration::from_secs(60) {
            return Ok(list);
        }
    }
    let list = shell::scan_apps()?;
    *state.app_cache.lock().unwrap() = Some((std::time::Instant::now(), list.clone()));
    Ok(list)
}

#[tauri::command]
pub fn icons_for_items(state: State<DeskState>) -> Vec<IconRef> {
    state.data_ref_clone().map(|d| icons_of(&state, &d)).unwrap_or_default()
}

#[tauri::command]
pub fn settings_get(state: State<DeskState>) -> SettingsFile {
    state.settings_or_default()
}

#[tauri::command]
pub fn settings_update(app: AppHandle, settings: SettingsFile) -> Result<SettingsFile, String> {
    let state = app.state::<DeskState>();
    if state.settings_locked.load(Ordering::SeqCst) {
        return Err("设置文件还没通过校验，暂时不能保存。".into());
    }
    let old = state.settings_or_default();
    let mut incoming = settings;
    let want_hide = incoming.desktop.hide_icons;
    incoming.desktop.hide_icons = old.desktop.hide_icons;
    if !matches!(
        incoming.invoke.middle_click.mode.as_str(),
        "off" | "panel" | "parentFolder"
    ) {
        incoming.invoke.middle_click.mode = "off".into();
    }
    incoming.invoke.middle_click.enabled = incoming.invoke.middle_click.mode != "off";
    if incoming.panel.mouse_position_mode == "cursor" {
        incoming.panel.mouse_position_mode = "center".into();
    }
    if incoming.panel.cursor_anchor == "topRight" {
        incoming.panel.cursor_anchor = "topRow".into();
    }
    if !matches!(
        incoming.panel.cursor_anchor.as_str(),
        "center" | "topRow" | "categoryBar"
    ) {
        incoming.panel.cursor_anchor = "center".into();
    }
    incoming.panel.position_mode = if incoming.panel.hotkey_position_mode == "cursor" {
        "cursor".into()
    } else if incoming.panel.mouse_position_mode == "remember"
        || incoming.panel.hotkey_position_mode == "remember"
    {
        "remember".into()
    } else {
        "center".into()
    };
    incoming.invoke.toggle_panel_hotkey = canonical_hotkey(&incoming.invoke.toggle_panel_hotkey)?;
    incoming.general.search_hotkey = canonical_hotkey(&incoming.general.search_hotkey)?;
    if incoming.search.browser.trim().is_empty() || !crate::browsers::is_known(incoming.search.browser.trim()) {
        incoming.search.browser = "system".into();
    }
    if let Some(data) = state.data_ref_clone() {
        store::validate_data(&data, &incoming.invoke.toggle_panel_hotkey)?;
    }
    store::validate_settings(&incoming)?;
    store::save_settings(&state.paths, &incoming)?;
    *state.settings.lock().unwrap() = Some(incoming.clone());
    // 设置里重新打开悬浮球时，清掉本次手动隐藏
    if incoming.invoke.floater.enabled && !old.invoke.floater.enabled {
        state
            .floater_session_hidden
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }
    if want_hide != old.desktop.hide_icons {
        match platform::set_desktop_hidden(&state.paths, want_hide) {
            Ok(message) => {
                if let Some(settings) = state.settings.lock().unwrap().as_mut() {
                    settings.desktop.hide_icons = want_hide;
                    let _ = store::save_settings(&state.paths, settings);
                }
                let _ = app.emit("desktop_icons:state", json!({ "hidden": want_hide, "message": message }));
            }
            Err(err) => {
                let _ = app.emit("toast", json!({ "message": err }));
            }
        }
    }
    apply_runtime(&app);
    let current = state.settings_or_default();
    let _ = app.emit("settings:changed", &current);
    let _ = app.emit("appearance:changed", &current);
    Ok(current)
}

#[tauri::command]
pub fn bg_image_set(app: AppHandle, path: Option<String>) -> Result<SettingsFile, String> {
    let state = app.state::<DeskState>();
    let mut settings = state.settings_or_default();
    let dir = state.paths.skin_dir("panel-bg");
    match path {
        Some(src) if !src.trim().is_empty() => {
            let src_path = Path::new(&src);
            let bytes = fs::read(src_path).map_err(|e| format!("无法读取图片：{e}"))?;
            if bytes.len() > 10 * 1024 * 1024 {
                return Err("背景图片不能超过 10 MB".into());
            }
            let ext = src_path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .filter(|s| matches!(s.as_str(), "png" | "jpg" | "jpeg" | "webp"))
                .unwrap_or_else(|| "png".into());
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            // 每次换图写唯一文件名，避免 WebView 仍缓存旧的 bg.jpg
            let dest = dir.join(format!("bg-{}.{ext}", crate::util::nid("")));
            fs::write(&dest, bytes).map_err(|e| e.to_string())?;
            clear_panel_bg_files(&dir, Some(&dest));
            settings.appearance.bg_image = Some(dest.to_string_lossy().to_string());
            settings.appearance.bg_mode = "image".into();
        }
        _ => {
            clear_panel_bg_files(&dir, None);
            settings.appearance.bg_image = None;
            settings.appearance.bg_mode = "solid".into();
        }
    }
    settings_update(app, settings)
}

fn clear_panel_bg_files(dir: &Path, keep: Option<&Path>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        if keep.is_some_and(|k| k == path.as_path()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with("bg") {
            let _ = fs::remove_file(path);
        }
    }
}

#[tauri::command]
pub fn skin_list(state: State<DeskState>) -> Vec<CustomSkin> {
    state.settings_or_default().custom_skins
}

#[tauri::command]
pub fn skin_import(app: AppHandle, path: String, apply_now: Option<bool>) -> Result<SettingsFile, String> {
    let imported = read_skin_package(Path::new(&path))?;
    let state = app.state::<DeskState>();
    let mut settings = state.settings_or_default();
    let id = crate::util::nid("s_");
    let now = crate::util::now_iso();
    if let Some(bytes) = imported.background {
        let dir = state.paths.skin_dir(&id);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let ext = if imported.background_ext == "jpg" { "jpg" } else { "png" };
        fs::write(dir.join(format!("bg.{ext}")), bytes).map_err(|e| e.to_string())?;
        settings.custom_skins.push(CustomSkin {
            id: id.clone(),
            name: imported.name,
            tokens: imported.tokens,
            background_file: Some(format!("bg.{ext}")),
            created_at: now.clone(),
            updated_at: now,
        });
    } else {
        settings.custom_skins.push(CustomSkin {
            id: id.clone(),
            name: imported.name,
            tokens: imported.tokens,
            background_file: None,
            created_at: now.clone(),
            updated_at: now,
        });
    }
    if apply_now.unwrap_or(true) {
        settings.appearance.skin_id = "custom".into();
        settings.appearance.custom_skin_id = Some(id);
    }
    settings_update(app, settings)
}

struct SkinPack {
    name: String,
    tokens: serde_json::Map<String, serde_json::Value>,
    background: Option<Vec<u8>>,
    background_ext: String,
}

fn read_skin_package(path: &Path) -> Result<SkinPack, String> {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "json" {
        let text = crate::util::read_text(path)?;
        let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let tokens = value.as_object().cloned().ok_or("皮肤文件必须是 JSON 对象")?;
        return Ok(SkinPack {
            name: "导入的皮肤".into(),
            tokens,
            background: None,
            background_ext: "png".into(),
        });
    }
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("无法读取皮肤包：{e}"))?;
    let mut manifest = String::new();
    archive.by_name("manifest.json").map_err(|_| "皮肤包缺少 manifest.json".to_string())?.read_to_string(&mut manifest).map_err(|e| e.to_string())?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest).map_err(|e| e.to_string())?;
    if manifest.get("app").and_then(|v| v.as_str()) != Some("desktidy") || manifest.get("kind").and_then(|v| v.as_str()) != Some("skin") {
        return Err("这不是 DeskTidy 皮肤包".into());
    }
    let name = manifest.get("name").and_then(|v| v.as_str()).unwrap_or("导入的皮肤").to_string();
    let mut tokens_text = String::new();
    archive.by_name("tokens.json").map_err(|_| "皮肤包缺少 tokens.json".to_string())?.read_to_string(&mut tokens_text).map_err(|e| e.to_string())?;
    let tokens_value: serde_json::Value = serde_json::from_str(&tokens_text).map_err(|e| e.to_string())?;
    let tokens = tokens_value.as_object().cloned().ok_or("tokens.json 必须是对象")?;
    let mut background = None;
    let mut background_ext = "png".to_string();
    for name in ["background.png", "background.jpg", "background.jpeg"] {
        if let Ok(mut entry) = archive.by_name(name) {
            let mut bytes = Vec::new();
            use std::io::Read;
            entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            if bytes.len() > 5 * 1024 * 1024 {
                return Err("背景图不能超过 5 MB".into());
            }
            background_ext = if name.ends_with("png") { "png" } else { "jpg" }.into();
            background = Some(bytes);
            break;
        }
    }
    Ok(SkinPack { name, tokens, background, background_ext })
}

#[tauri::command]
pub fn skin_export(dest: String, name: String, tokens: serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let name = validate_name(&name).unwrap_or_else(|_| "我的皮肤".into());
    let file = fs::File::create(&dest).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let manifest = json!({
        "app": "desktidy",
        "kind": "skin",
        "formatVersion": 1,
        "name": name
    });
    write_zip_file(&mut zip, "manifest.json", &serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?, opts)?;
    write_zip_file(&mut zip, "tokens.json", &serde_json::to_vec_pretty(&tokens).map_err(|e| e.to_string())?, opts)?;
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn write_zip_file(zip: &mut zip::ZipWriter<fs::File>, name: &str, bytes: &[u8], opts: zip::write::SimpleFileOptions) -> Result<(), String> {
    use std::io::Write;
    zip.start_file(name, opts).map_err(|e| e.to_string())?;
    zip.write_all(bytes).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn skin_delete(app: AppHandle, id: String) -> Result<SettingsFile, String> {
    let state = app.state::<DeskState>();
    let mut settings = state.settings_or_default();
    let dir = state.paths.skin_dir(&id);
    settings.custom_skins.retain(|s| s.id != id);
    if settings.appearance.custom_skin_id.as_deref() == Some(id.as_str()) || settings.appearance.skin_id == "custom" && settings.appearance.custom_skin_id.is_none() {
        settings.appearance.skin_id = "system-auto".into();
        settings.appearance.custom_skin_id = None;
        settings.appearance.theme = "system".into();
        settings.appearance.accent_color = "#4C8DFF".into();
        settings.appearance.material = "mica".into();
        settings.appearance.opacity = 0.92;
    }
    if settings.appearance.custom_skin_id.as_deref() == Some(id.as_str()) {
        settings.appearance.skin_id = "system-auto".into();
        settings.appearance.custom_skin_id = None;
    }
    let _ = fs::remove_dir_all(dir);
    settings_update(app, settings)
}

#[tauri::command]
pub fn panel_show(app: AppHandle) -> Result<(), String> {
    winctl::show_panel(&app, "command")
}

#[tauri::command]
pub fn panel_focus(app: AppHandle) {
    winctl::focus_panel(&app);
}

#[tauri::command]
pub fn panel_hide(app: AppHandle) {
    winctl::hide_panel(&app);
}

#[tauri::command]
pub fn panel_toggle(app: AppHandle, source: Option<String>) -> Result<(), String> {
    winctl::toggle_panel(&app, source.as_deref().unwrap_or("command"))
}

#[tauri::command]
pub fn hotkey_set(app: AppHandle, action: Option<String>, item_id: Option<String>, accelerator: Option<String>) -> Result<(), String> {
    if action.as_deref() == Some("toggle_panel") {
        let key = canonical_hotkey(&accelerator.unwrap_or_default())?;
        ensure_hotkey_free(&app, &key, Some("__toggle_panel__"))?;
        let mut settings = app.state::<DeskState>().settings_or_default();
        let previous = settings.invoke.toggle_panel_hotkey.clone();
        settings.invoke.toggle_panel_hotkey = key;
        if let Err(err) = settings_update(app, settings) {
            return Err(err);
        }
        let _ = previous;
        return Ok(());
    }
    if action.as_deref() == Some("open_search") {
        let raw = accelerator.unwrap_or_default();
        let key = if raw.trim().is_empty() {
            String::new()
        } else {
            let k = canonical_hotkey(&raw)?;
            ensure_hotkey_free(&app, &k, Some("__open_search__"))?;
            k
        };
        let mut settings = app.state::<DeskState>().settings_or_default();
        settings.search.hotkey = key;
        settings_update(app, settings)?;
        return Ok(());
    }
    let Some(item_id) = item_id else { return Err("缺少项目".into()) };
    let clear = accelerator.is_none();
    item_update(
        app,
        item_id,
        None,
        accelerator,
        Some(clear),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    )?;
    Ok(())
}

#[tauri::command]
pub fn autostart_set(app: AppHandle, enabled: bool) -> Result<(), String> {
    set_autostart(&app, enabled)
}

pub fn set_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    set_autostart_flag(app, enabled)?;
    let state = app.state::<DeskState>();
    if let Some(settings) = state.settings.lock().unwrap().as_mut() {
        settings.general.autostart = enabled;
        store::save_settings(&state.paths, settings)?;
    }
    crate::tray::refresh(app);
    let current = state.settings_or_default();
    let _ = app.emit("settings:changed", &current);
    Ok(())
}

fn set_autostart_flag(app: &AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    if enabled {
        app.autolaunch().enable().map_err(|e| format!("无法写入开机启动：{e}"))
    } else {
        app.autolaunch().disable().map_err(|e| format!("无法关闭开机启动：{e}"))
    }
}

#[tauri::command]
pub fn desktop_icons_set(app: AppHandle, hidden: bool) -> Result<String, String> {
    let state = app.state::<DeskState>();
    let message = platform::set_desktop_hidden(&state.paths, hidden)?;
    if let Some(settings) = state.settings.lock().unwrap().as_mut() {
        settings.desktop.hide_icons = hidden;
        let _ = store::save_settings(&state.paths, settings);
    }
    crate::tray::refresh(&app);
    let _ = app.emit("desktop_icons:state", json!({ "hidden": hidden, "message": message }));
    Ok(message)
}

#[tauri::command]
pub fn desktop_icons_restore(app: AppHandle) -> Result<String, String> {
    let state = app.state::<DeskState>();
    let hidden = platform::desktop_is_hidden().unwrap_or(false);
    let message = if hidden {
        platform::set_desktop_hidden(&state.paths, false)?
    } else {
        let _ = fs::remove_file(state.paths.desktop_lock());
        "当前已是显示状态".to_string()
    };
    if let Some(settings) = state.settings.lock().unwrap().as_mut() {
        settings.desktop.hide_icons = false;
        let _ = store::save_settings(&state.paths, settings);
    }
    crate::tray::refresh(&app);
    let _ = app.emit("desktop_icons:state", json!({ "hidden": false, "message": message }));
    Ok(message)
}

pub fn restore_icons_menu(app: &AppHandle) -> Result<String, String> {
    desktop_icons_restore(app.clone())
}

#[tauri::command]
pub fn data_export(app: AppHandle, path: String) -> Result<(), String> {
    let state = app.state::<DeskState>();
    let data = state.data_ref_clone().ok_or("数据尚未加载")?;
    let settings = state.settings_or_default();
    let window = state.window_or_default();
    store::export_zip(&state.paths, Path::new(&path), &data, &settings, &window)
}

#[tauri::command]
pub fn data_import(app: AppHandle, path: String, mode: String, use_imported_settings: Option<bool>) -> Result<store::ImportReport, String> {
    let bundle = store::read_import_zip(Path::new(&path))?;
    let state = app.state::<DeskState>();
    let data = state.data_ref_clone().ok_or("数据尚未加载")?;
    let settings = state.settings_or_default();
    let window = state.window_or_default();
    let (data, settings, window, report) = store::apply_import(
        &state.paths,
        &data,
        &settings,
        &window,
        bundle,
        &mode,
        use_imported_settings.unwrap_or(false),
    )?;
    *state.data.lock().unwrap() = Some(data);
    *state.settings.lock().unwrap() = Some(settings.clone());
    *state.window_file.lock().unwrap() = Some(window);
    state.data_locked.store(false, Ordering::SeqCst);
    state.settings_locked.store(false, Ordering::SeqCst);
    apply_runtime(&app);
    let _ = app.emit("data:changed", ());
    let _ = app.emit("appearance:changed", &settings);
    Ok(report)
}

#[tauri::command]
pub fn backup_list(state: State<DeskState>) -> Vec<String> {
    store::list_backups(&state.paths)
}

#[tauri::command]
pub fn backup_restore(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<DeskState>();
    let (data, settings, window) = store::restore_backup(&state.paths, &id)?;
    *state.data.lock().unwrap() = Some(data);
    *state.settings.lock().unwrap() = Some(settings);
    *state.window_file.lock().unwrap() = Some(window);
    apply_runtime(&app);
    let _ = app.emit("data:changed", ());
    Ok(())
}

/// 把文本框里的路径解析成“浏览”对话框应该打开的文件夹：
/// 本身是文件夹就用它，是文件（或已不存在的文件）就用它所在的文件夹；解析不出来返回 None。
fn browse_folder_of(raw: &str) -> Option<String> {
    let mut text = raw.trim();
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        text = text[1..text.len() - 1].trim();
    }
    if text.is_empty() {
        return None;
    }
    let path = Path::new(text);
    if path.is_dir() {
        return Some(text.to_string());
    }
    let parent = path.parent()?;
    if parent.as_os_str().is_empty() {
        return None;
    }
    if parent.is_dir() {
        Some(parent.to_string_lossy().to_string())
    } else {
        None
    }
}

/// 编辑属性里「浏览…」的初始目录。
/// 当前文本框有内容：打开该内容所在的文件夹。
/// 当前文本框为空：打开默认工作目录——先用「工作目录」，为空或不存在时用目标路径所在文件夹，
/// 再不行用来源路径（快捷方式文件）所在文件夹。都找不到时返回 None，由系统决定。
#[tauri::command]
pub fn browse_initial_dir(value: String, working_dir: String, target: String, source_path: String) -> Option<String> {
    if !value.trim().trim_matches('"').trim().is_empty() {
        if let Some(dir) = browse_folder_of(&value) {
            return Some(dir);
        }
    }
    browse_folder_of(&working_dir)
        .or_else(|| browse_folder_of(&target))
        .or_else(|| browse_folder_of(&source_path))
}

#[tauri::command]
pub fn open_data_dir(state: State<DeskState>) -> Result<(), String> {
    shell::open_folder(&state.paths.root)
}

#[tauri::command]
pub async fn open_settings(app: AppHandle, tab: Option<String>) -> Result<(), String> {
    winctl::open_settings(&app, tab.as_deref())
}

#[tauri::command]
pub fn app_quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn blur_set(state: State<DeskState>, suspended: bool) {
    state.blur_suspend.store(suspended, Ordering::SeqCst);
}

#[tauri::command]
pub fn geom_persist_set(state: State<DeskState>, suspended: bool) {
    state.geom_suspend.store(suspended, Ordering::SeqCst);
}

#[tauri::command]
pub fn panel_lock_set(app: AppHandle, locked: bool) {
    app.state::<DeskState>().panel_pinned.store(locked, Ordering::SeqCst);
    winctl::apply_panel_topmost(&app);
    let _ = app.emit("panel:lock", serde_json::json!({ "locked": locked }));
    if !locked {
        winctl::nudge_blur_hide(&app);
    }
}

#[tauri::command]
pub async fn floater_pounce(app: AppHandle, look: Option<serde_json::Value>) -> Result<(), String> {
    winctl::pounce_floater(&app, look.unwrap_or(serde_json::Value::Null))
}

/// 小猫过场页面（fx.html）汇报播放进度
#[tauri::command]
pub fn fx_report(run: u32, stage: String) {
    winctl::fx_report(run, &stage);
}

#[tauri::command]
pub fn floater_move(app: AppHandle, x: f64, y: f64) -> Result<(), String> {
    winctl::move_floater(&app, x, y)
}

#[tauri::command]
pub fn floater_reset(app: AppHandle) -> Result<(), String> {
    winctl::reset_floater(&app)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FloaterMenuState {
    pub floater_on: bool,
    pub panel_visible: bool,
    pub autostart: bool,
    pub restore_icons: bool,
}

#[tauri::command]
pub fn floater_menu_state(app: AppHandle) -> FloaterMenuState {
    let state = app.state::<DeskState>();
    let settings = state.settings_or_default();
    let session_hidden = state
        .floater_session_hidden
        .load(std::sync::atomic::Ordering::SeqCst);
    FloaterMenuState {
        floater_on: settings.invoke.floater.enabled && !session_hidden,
        panel_visible: winctl::panel_visible(&app),
        autostart: settings.general.autostart,
        restore_icons: settings.desktop.hide_icons || state.paths.desktop_lock().exists(),
    }
}

#[tauri::command]
pub fn floater_session_set(app: AppHandle, enabled: bool) -> Result<(), String> {
    crate::tray::set_floater_session(&app, enabled)
}

#[tauri::command]
pub fn floater_prepare_menu(app: AppHandle, width: f64, height: f64) -> Result<(f64, f64), String> {
    winctl::prepare_floater_menu(&app, width, height)
}

#[tauri::command]
pub fn floater_restore_ball(app: AppHandle, x: f64, y: f64) -> Result<(), String> {
    winctl::restore_floater_ball(&app, x, y)
}

#[tauri::command]
pub fn onboarding_done(app: AppHandle) -> Result<(), String> {
    let state = app.state::<DeskState>();
    if let Some(settings) = state.settings.lock().unwrap().as_mut() {
        settings.ui.onboarding_done = true;
        store::save_settings(&state.paths, settings)?;
    }
    Ok(())
}

#[tauri::command]
pub fn system_info() -> platform::SystemInfo {
    platform::system_info()
}

/// 采样面板周围桌面亮度，供液态玻璃切换字色（深底浅字 / 浅底深字）
#[tauri::command]
pub fn panel_backdrop_luma(app: AppHandle) -> Result<crate::backdrop::BackdropLuma, String> {
    crate::backdrop::sample_panel_backdrop(&app)
}

/// 滚轮轮询选中后：把系统光标移到屏幕物理像素坐标
#[tauri::command]
pub fn cursor_move_to(x: i32, y: i32) -> Result<(), String> {
    platform::cursor_move_to_screen(x, y)
}

fn normalize_url(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("请输入网址".into());
    }
    let url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    if url.contains([' ', '\n', '\r']) {
        return Err("网址不能包含空格".into());
    }
    Ok(url)
}

fn host_label(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("网址").to_string()
}
