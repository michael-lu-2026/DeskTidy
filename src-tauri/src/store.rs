use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::model::*;
use crate::paths::Paths;
use crate::util::{self, canonical_hotkey, normalize_optional_hotkey, validate_name};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub level: String,
    pub file: String,
    pub code: String,
    pub message: String,
    pub bak_available: bool,
}

#[derive(Debug)]
pub enum Loaded<T> {
    Ready(T),
    // 正式提示走 Boot.notices；这里的 notice 主要给测试检查错误内容用。
    #[cfg_attr(not(test), allow(dead_code))]
    Rejected { notice: Notice },
}

#[derive(Debug)]
pub struct Boot {
    pub data: Loaded<AppData>,
    pub settings: Loaded<SettingsFile>,
    pub window: Loaded<WindowFile>,
    pub notices: Vec<Notice>,
}

pub fn boot(paths: &Paths) -> Boot {
    let _ = paths.ensure();
    let mut notices = Vec::new();
    let data = load_one(
        &paths.data_file(),
        "data.json",
        "data",
        parse_data,
        |d| validate_data(d, &SettingsFile::default().invoke.toggle_panel_hotkey),
        AppData::fresh,
        &mut notices,
    );
    let settings = load_one(
        &paths.settings_file(),
        "settings.json",
        "settings",
        parse_settings,
        validate_settings,
        SettingsFile::default,
        &mut notices,
    );
    let panel_hotkey = match &settings {
        Loaded::Ready(s) => s.invoke.toggle_panel_hotkey.clone(),
        Loaded::Rejected { .. } => SettingsFile::default().invoke.toggle_panel_hotkey,
    };
    let data = match data {
        Loaded::Ready(d) => match validate_data(&d, &panel_hotkey) {
            Ok(()) => Loaded::Ready(d),
            Err(message) => {
                let bak = bak_path(&paths.data_file());
                let notice = Notice {
                    level: "error".into(),
                    file: "data".into(),
                    code: "rejected".into(),
                    message,
                    bak_available: bak.exists(),
                };
                notices.push(notice.clone());
                Loaded::Rejected { notice }
            }
        },
        other => other,
    };
    let window = load_one(
        &paths.window_file(),
        "window.json",
        "window",
        parse_window,
        validate_window,
        WindowFile::default,
        &mut notices,
    );
    if let (Loaded::Ready(d), Loaded::Ready(s), Loaded::Ready(w)) = (&data, &settings, &window) {
        if let Err(e) = maybe_daily_backup(paths, d, s, w) {
            log::warn!("自动备份失败：{e}");
        }
    }
    Boot {
        data,
        settings,
        window,
        notices,
    }
}

fn load_one<T, P, V, D>(
    path: &Path,
    label: &str,
    file_key: &str,
    parse: P,
    validate: V,
    default: D,
    notices: &mut Vec<Notice>,
) -> Loaded<T>
where
    T: Clone + serde::Serialize,
    P: Fn(&str) -> Result<T, ParseFail>,
    V: Fn(&T) -> Result<(), String>,
    D: Fn() -> T,
{
    if !path.exists() {
        let value = default();
        if let Err(e) = atomic_write_value(path, &value) {
            log::error!("创建 {label} 失败：{e}");
        }
        return Loaded::Ready(value);
    }
    match read_and_check(path, &parse, &validate) {
        Ok(value) => Loaded::Ready(value),
        Err(ParseFail::TooNew(message)) => {
            let notice = Notice {
                level: "error".into(),
                file: file_key.into(),
                code: "too_new".into(),
                message,
                bak_available: false,
            };
            notices.push(notice.clone());
            Loaded::Rejected { notice }
        }
        Err(ParseFail::Invalid(message)) => {
            let notice = Notice {
                level: "error".into(),
                file: file_key.into(),
                code: "rejected".into(),
                message,
                bak_available: bak_is_good(path, &parse, &validate),
            };
            notices.push(notice.clone());
            Loaded::Rejected { notice }
        }
        Err(ParseFail::Syntax(message)) => recover_syntax(path, label, file_key, message, parse, validate, default, notices),
    }
}

fn recover_syntax<T, P, V, D>(
    path: &Path,
    label: &str,
    file_key: &str,
    message: String,
    parse: P,
    validate: V,
    default: D,
    notices: &mut Vec<Notice>,
) -> Loaded<T>
where
    T: serde::Serialize,
    P: Fn(&str) -> Result<T, ParseFail>,
    V: Fn(&T) -> Result<(), String>,
    D: Fn() -> T,
{
    let bak = bak_path(path);
    if let Ok(text) = util::read_text(&bak) {
        if let Ok(value) = parse(&text) {
            if validate(&value).is_ok() {
                let _ = atomic_write_value(path, &value);
                let corrupt = quarantine(path);
                let notice = Notice {
                    level: "warning".into(),
                    file: file_key.into(),
                    code: "restored".into(),
                    message: format!(
                        "{label} 已损坏（{message}），已用同目录备份恢复。损坏文件保留为 {}",
                        corrupt
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| "（改名失败）".into())
                    ),
                    bak_available: true,
                };
                notices.push(notice);
                return Loaded::Ready(value);
            }
        }
    }
    let corrupt = quarantine(path);
    let value = default();
    let _ = atomic_write_value(path, &value);
    let notice = Notice {
        level: "error".into(),
        file: file_key.into(),
        code: "reset".into(),
        message: format!(
            "无法恢复 {label}（{message}）。已写入默认内容，损坏文件保留为 {}",
            corrupt
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "（改名失败）".into())
        ),
        bak_available: false,
    };
    notices.push(notice);
    Loaded::Ready(value)
}

fn bak_is_good<T, P, V>(path: &Path, parse: &P, validate: &V) -> bool
where
    P: Fn(&str) -> Result<T, ParseFail>,
    V: Fn(&T) -> Result<(), String>,
{
    let bak = bak_path(path);
    util::read_text(&bak)
        .ok()
        .and_then(|t| parse(&t).ok())
        .map(|v| validate(&v).is_ok())
        .unwrap_or(false)
}

fn read_and_check<T, P, V>(path: &Path, parse: &P, validate: &V) -> Result<T, ParseFail>
where
    P: Fn(&str) -> Result<T, ParseFail>,
    V: Fn(&T) -> Result<(), String>,
{
    let text = util::read_text(path).map_err(ParseFail::Syntax)?;
    let value = parse(&text)?;
    validate(&value).map_err(ParseFail::Invalid)?;
    Ok(value)
}

#[derive(Debug)]
enum ParseFail {
    Syntax(String),
    Invalid(String),
    TooNew(String),
}

fn parse_version(text: &str) -> Result<u32, ParseFail> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| ParseFail::Syntax(format!("不是合法 JSON：{e}")))?;
    let obj = value
        .as_object()
        .ok_or_else(|| ParseFail::Syntax("根节点必须是对象".into()))?;
    let ver = obj
        .get("schemaVersion")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| ParseFail::Invalid("缺少数字类型的 schemaVersion".into()))?;
    if ver > SCHEMA_VERSION as u64 {
        return Err(ParseFail::TooNew(format!(
            "文件 schemaVersion 为 {ver}，高于当前程序支持的 {SCHEMA_VERSION}。请升级 DeskTidy，程序不会改写这个文件。"
        )));
    }
    Ok(ver as u32)
}

fn parse_data(text: &str) -> Result<AppData, ParseFail> {
    let _ = parse_version(text)?;
    let mut data: AppData =
        serde_json::from_str(text).map_err(|e| ParseFail::Invalid(format!("data.json 字段无法读取：{e}")))?;
    // 旧版本每个页面都会自动生成一个可见的「未分类」，迁移为隐式无分类分组
    for page in &mut data.pages {
        if page.categories.len() == 1 && page.categories[0].name == "未分类" {
            page.categories[0].hidden = true;
        }
    }
    Ok(data)
}

fn parse_settings(text: &str) -> Result<SettingsFile, ParseFail> {
    let ver = parse_version(text)?;
    let mut settings: SettingsFile =
        serde_json::from_str(text).map_err(|e| ParseFail::Invalid(format!("settings.json 字段无法读取：{e}")))?;
    if ver < SCHEMA_VERSION {
        settings.schema_version = SCHEMA_VERSION;
    }
    let has_split = text.contains("mousePositionMode") || text.contains("hotkeyPositionMode");
    migrate_panel_position(&mut settings, !has_split);
    let legacy_middle = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.pointer("/invoke/middleClick").cloned())
        .map(|m| m.get("mode").is_none())
        .unwrap_or(false);
    migrate_middle_click(&mut settings, legacy_middle);
    let legacy_wheel = !text.contains("wheelMode");
    migrate_wheel_mode(&mut settings, legacy_wheel);
    Ok(settings)
}

fn migrate_middle_click(settings: &mut SettingsFile, from_legacy_toggle: bool) {
    let m = &mut settings.invoke.middle_click;
    if from_legacy_toggle || m.mode.is_empty() {
        m.mode = if m.enabled { "panel".into() } else { "off".into() };
    }
    if !matches!(m.mode.as_str(), "off" | "panel" | "parentFolder") {
        m.mode = if m.enabled { "panel".into() } else { "off".into() };
    }
    m.enabled = m.mode != "off";
}

fn migrate_wheel_mode(settings: &mut SettingsFile, from_legacy_toggle: bool) {
    let g = &mut settings.general;
    if from_legacy_toggle || !matches!(g.wheel_mode.as_str(), "off" | "panel" | "icon") {
        g.wheel_mode = if g.wheel_select { "icon".into() } else { "off".into() };
    }
    g.wheel_select = g.wheel_mode == "icon";
}

/// 旧版单一 positionMode → 鼠标/快捷键两套；鼠标侧不允许 cursor
fn migrate_panel_position(settings: &mut SettingsFile, from_legacy: bool) {
    if from_legacy {
        match settings.panel.position_mode.as_str() {
            "cursor" => {
                settings.panel.mouse_position_mode = "center".into();
                settings.panel.hotkey_position_mode = "cursor".into();
            }
            "remember" => {
                settings.panel.mouse_position_mode = "remember".into();
                settings.panel.hotkey_position_mode = "remember".into();
            }
            _ => {
                settings.panel.mouse_position_mode = "center".into();
                settings.panel.hotkey_position_mode = "center".into();
            }
        }
    }
    if settings.panel.mouse_position_mode == "cursor" {
        settings.panel.mouse_position_mode = "center".into();
    }
    if settings.panel.cursor_anchor == "topRight" {
        settings.panel.cursor_anchor = "topRow".into();
    }
    if !matches!(
        settings.panel.cursor_anchor.as_str(),
        "center" | "topRow" | "categoryBar"
    ) {
        settings.panel.cursor_anchor = "center".into();
    }
    // 同步兼容字段
    settings.panel.position_mode = if settings.panel.hotkey_position_mode == "cursor" {
        "cursor".into()
    } else if settings.panel.mouse_position_mode == "remember"
        || settings.panel.hotkey_position_mode == "remember"
    {
        "remember".into()
    } else {
        "center".into()
    };
}

fn parse_window(text: &str) -> Result<WindowFile, ParseFail> {
    let ver = parse_version(text)?;
    let mut window: WindowFile =
        serde_json::from_str(text).map_err(|e| ParseFail::Invalid(format!("window.json 字段无法读取：{e}")))?;
    if ver < SCHEMA_VERSION {
        window.schema_version = SCHEMA_VERSION;
    }
    Ok(window)
}

pub fn validate_data(data: &AppData, panel_hotkey: &str) -> Result<(), String> {
    if data.schema_version == 0 || data.schema_version > SCHEMA_VERSION {
        return Err(format!("不支持的 schemaVersion {}", data.schema_version));
    }
    if data.pages.is_empty() {
        return Err("至少需要保留一个页面".into());
    }
    let mut ids = HashSet::new();
    let mut hotkeys = HashSet::new();
    let panel = canonical_hotkey(panel_hotkey).unwrap_or_else(|_| panel_hotkey.to_string());
    for page in &data.pages {
        check_id(&mut ids, &page.id, "页面")?;
        validate_name(&page.name)?;
        for cat in &page.categories {
            check_id(&mut ids, &cat.id, "分类")?;
            validate_name(&cat.name)?;
            for item in &cat.items {
                check_id(&mut ids, &item.id, "项目")?;
                validate_name(&item.name)?;
                validate_item_fields(item)?;
                if let Some(hk) = item.hotkey.as_ref().filter(|s| !s.trim().is_empty()) {
                    let hk = canonical_hotkey(hk)?;
                    if hk.eq_ignore_ascii_case(&panel) || hk == panel {
                        return Err(format!("项目「{}」的快捷键 {hk} 与面板呼出键相同", item.name));
                    }
                    if !hotkeys.insert(hk.clone()) {
                        return Err(format!("快捷键 {hk} 被多个项目占用"));
                    }
                }
            }
        }
    }
    Ok(())
}

fn check_id(ids: &mut HashSet<String>, id: &str, kind: &str) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err(format!("{kind}缺少 id"));
    }
    if !ids.insert(id.to_string()) {
        return Err(format!("{kind} id 重复：{id}"));
    }
    Ok(())
}

fn validate_item_fields(item: &Item) -> Result<(), String> {
    let need = |ok: bool, what: &str| -> Result<(), String> {
        if ok {
            Ok(())
        } else {
            Err(format!("项目「{}」缺少{what}", item.name))
        }
    };
    match item.kind.as_str() {
        "app" => need(item.target.as_ref().is_some_and(|s| !s.is_empty()), "目标路径"),
        "shortcut" => need(
            item.source_path.as_ref().is_some_and(|s| !s.is_empty()),
            "快捷方式路径",
        ),
        "file" => need(
            item.target.as_ref().is_some_and(|s| !s.is_empty())
                || item.source_path.as_ref().is_some_and(|s| !s.is_empty()),
            "文件路径",
        ),
        "folder" | "folder_mirror" => need(item.target.as_ref().is_some_and(|s| !s.is_empty()), "文件夹路径"),
        "url" => need(item.url.as_ref().is_some_and(|s| !s.is_empty()), "网址"),
        "store_app" => need(item.aumid.as_ref().is_some_and(|s| !s.is_empty()), "应用标识"),
        "system_action" => {
            let id = item.action_id.as_deref().unwrap_or("");
            if !action_ids().contains(&id) {
                return Err(format!("项目「{}」的系统操作无效", item.name));
            }
            Ok(())
        }
        other => Err(format!("项目「{}」的类型无效：{other}", item.name)),
    }
}

pub fn validate_settings(s: &SettingsFile) -> Result<(), String> {
    if s.schema_version == 0 || s.schema_version > SCHEMA_VERSION {
        return Err("设置文件的 schemaVersion 不受支持".into());
    }
    if s.general.program_name.chars().count() > 32 {
        return Err("程序名称最多 32 个字符".into());
    }
    if !matches!(s.general.launch_on.as_str(), "singleClick" | "doubleClick") {
        return Err("打开方式无效".into());
    }
    if !matches!(s.invoke.edge_dock.edge.as_str(), "left" | "right" | "top") {
        return Err("吸附边缘无效".into());
    }
    if !matches!(s.invoke.edge_dock.monitor.as_str(), "primary" | "cursor") {
        return Err("吸附显示器无效".into());
    }
    if s.invoke.edge_dock.hover_delay_ms > 500 {
        return Err("边缘停留延迟需要在 0 到 500 毫秒之间".into());
    }
    canonical_hotkey(&s.invoke.toggle_panel_hotkey)?;
    canonical_hotkey(&s.general.search_hotkey)?;
    if !matches!(
        s.invoke.middle_click.mode.as_str(),
        "off" | "panel" | "parentFolder"
    ) {
        return Err("鼠标中键方式无效".into());
    }
    if !matches!(s.panel.mouse_position_mode.as_str(), "center" | "remember") {
        return Err("鼠标呼出位置无效".into());
    }
    if !matches!(
        s.panel.hotkey_position_mode.as_str(),
        "center" | "remember" | "cursor"
    ) {
        return Err("快捷键呼出位置无效".into());
    }
    if !matches!(
        s.panel.cursor_anchor.as_str(),
        "center" | "topRow" | "topRight" | "categoryBar"
    ) {
        return Err("光标锚点无效".into());
    }
    if !matches!(s.panel.position_mode.as_str(), "center" | "remember" | "cursor") {
        return Err("面板位置无效".into());
    }
    if !matches!(s.panel.page_nav.as_str(), "sidebar" | "top" | "right" | "bottom") {
        return Err("页面导航位置无效".into());
    }
    if !builtin_skin_ids().contains(&s.appearance.skin_id.as_str()) {
        return Err("皮肤 id 无效".into());
    }
    if !matches!(s.appearance.theme.as_str(), "system" | "light" | "dark") {
        return Err("颜色模式无效".into());
    }
    if !matches!(s.appearance.material.as_str(), "none" | "mica" | "acrylic") {
        return Err("窗口材质无效".into());
    }
    // 兼容旧值 video/lens；default=预设模式，其余=纯玻璃
    if !matches!(
        s.appearance.texture.as_str(),
        "default" | "liquid" | "clear" | "frosted" | "none" | "video" | "lens"
    ) {
        return Err("面板质感无效".into());
    }
    if !(0.20..=1.0).contains(&s.appearance.opacity) {
        return Err("透明度需要在 0.20 到 1.00 之间".into());
    }
    if !matches!(s.appearance.ui_style.as_str(), "rounded" | "tile" | "flat") {
        return Err("界面风格无效".into());
    }
    if !matches!(s.appearance.item_name_lines.as_str(), "single" | "multi") {
        return Err("图标名称行数无效".into());
    }
    if !(10..=20).contains(&s.appearance.font_size) {
        return Err("文字大小需要在 10 到 20 之间".into());
    }
    if !matches!(s.appearance.icon_size.as_str(), "small" | "medium" | "large" | "custom") {
        return Err("图标大小无效".into());
    }
    if !(24..=96).contains(&s.appearance.icon_px) {
        return Err("自定义图标像素需要在 24 到 96 之间".into());
    }
    if !matches!(s.appearance.icon_gap.as_str(), "compact" | "medium" | "relaxed" | "custom") {
        return Err("图标间距无效".into());
    }
    if !(2..=40).contains(&s.appearance.icon_gap_px) {
        return Err("自定义图标间距需要在 2 到 40 之间".into());
    }
    if s.appearance.skin_id == "custom" {
        let id = s.appearance.custom_skin_id.as_deref().unwrap_or("");
        if !s.custom_skins.iter().any(|c| c.id == id) {
            return Err("当前自定义皮肤不存在".into());
        }
    }
    let mut skin_ids = HashSet::new();
    for skin in &s.custom_skins {
        if skin.id.trim().is_empty() || !skin_ids.insert(skin.id.clone()) {
            return Err("自定义皮肤 id 无效或重复".into());
        }
        validate_name(&skin.name)?;
    }
    if !crate::browsers::is_known(s.search.browser.trim()) {
        return Err(format!("不支持的搜索浏览器：{}", s.search.browser));
    }
    let mut prefixes = HashSet::new();
    for engine in &s.search.engines {
        if engine.prefix.trim().is_empty() || !engine.url.contains("{q}") {
            return Err(format!("搜索引擎「{}」需要前缀，且 URL 必须包含 {{q}}", engine.name));
        }
        if !prefixes.insert(engine.prefix.clone()) {
            return Err(format!("搜索前缀重复：{}", engine.prefix));
        }
    }
    Ok(())
}

pub fn validate_window(w: &WindowFile) -> Result<(), String> {
    if w.schema_version == 0 || w.schema_version > SCHEMA_VERSION {
        return Err("窗口文件的 schemaVersion 不受支持".into());
    }
    if w.panel.width < 420.0 || w.panel.height < 320.0 || w.panel.width > 4000.0 || w.panel.height > 3000.0 {
        return Err("面板尺寸超出允许范围".into());
    }
    Ok(())
}

pub fn save_data(paths: &Paths, data: &AppData, panel_hotkey: &str) -> Result<(), String> {
    validate_data(data, panel_hotkey)?;
    atomic_write_value(&paths.data_file(), data)
}

pub fn save_settings(paths: &Paths, settings: &SettingsFile) -> Result<(), String> {
    validate_settings(settings)?;
    atomic_write_value(&paths.settings_file(), settings)
}

pub fn save_window(paths: &Paths, window: &WindowFile) -> Result<(), String> {
    validate_window(window)?;
    atomic_write_value(&paths.window_file(), window)
}

fn atomic_write_value(path: &Path, value: &impl Serialize) -> Result<(), String> {
    atomic_write(path, &util::to_pretty(value)?)
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = tmp_path(path);
    {
        let mut file = File::create(&tmp).map_err(|e| format!("无法写入临时文件：{e}"))?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let bak = bak_path(path);
        let _ = fs::copy(path, &bak);
    }
    replace_file(&tmp, path)?;
    if tmp.exists() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

fn replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
        let wide = |p: &Path| -> Vec<u16> {
            p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
        };
        let src = wide(tmp);
        let dst = wide(dest);
        unsafe {
            MoveFileExW(
                PCWSTR(src.as_ptr()),
                PCWSTR(dst.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
            .map_err(|e| format!("替换 {} 失败：{e}", dest.display()))?;
        }
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        let _ = (tmp, dest);
        Err("DeskTidy 只支持 Windows".into())
    }
}

fn bak_path(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file.json");
    path.with_file_name(format!("{name}.bak"))
}

fn tmp_path(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file.json");
    path.with_file_name(format!("{name}.tmp"))
}

fn quarantine(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let dest = path.with_file_name(format!("{name}.corrupt-{}.json", util::stamp()));
    fs::rename(path, &dest).ok()?;
    Some(dest)
}

fn maybe_daily_backup(paths: &Paths, data: &AppData, settings: &SettingsFile, window: &WindowFile) -> Result<(), String> {
    let marker = paths.backups().join("last-backup.txt");
    let today = util::day_key();
    if marker.exists() {
        if let Ok(prev) = fs::read_to_string(&marker) {
            if prev.trim() == today {
                return Ok(());
            }
        }
    }
    write_backup(paths, data, settings, window)?;
    let _ = fs::write(marker, today);
    Ok(())
}

pub fn write_backup(paths: &Paths, data: &AppData, settings: &SettingsFile, window: &WindowFile) -> Result<PathBuf, String> {
    let dir = paths.backups().join(util::stamp());
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("data.json"), util::to_pretty(data)?).map_err(|e| e.to_string())?;
    fs::write(dir.join("settings.json"), util::to_pretty(settings)?).map_err(|e| e.to_string())?;
    fs::write(dir.join("window.json"), util::to_pretty(window)?).map_err(|e| e.to_string())?;
    prune_backups(paths)?;
    Ok(dir)
}

fn prune_backups(paths: &Paths) -> Result<(), String> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(paths.backups())
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    while dirs.len() > 5 {
        if let Some(old) = dirs.first() {
            let _ = fs::remove_dir_all(old);
            dirs.remove(0);
        }
    }
    Ok(())
}

pub fn list_backups(paths: &Paths) -> Vec<String> {
    let mut dirs: Vec<String> = fs::read_dir(paths.backups())
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    dirs.sort();
    dirs.reverse();
    dirs
}

pub fn restore_backup(paths: &Paths, id: &str) -> Result<(AppData, SettingsFile, WindowFile), String> {
    if id.contains(['/', '\\', '.']) {
        return Err("备份名称无效".into());
    }
    let dir = paths.backups().join(id);
    let data_text = util::read_text(&dir.join("data.json"))?;
    let settings_text = util::read_text(&dir.join("settings.json"))?;
    let window_text = util::read_text(&dir.join("window.json"))?;
    let data = parse_data(&data_text).map_err(|e| parse_msg(e))?;
    let settings = parse_settings(&settings_text).map_err(|e| parse_msg(e))?;
    let window = parse_window(&window_text).map_err(|e| parse_msg(e))?;
    validate_settings(&settings)?;
    validate_window(&window)?;
    validate_data(&data, &settings.invoke.toggle_panel_hotkey)?;
    let current = load_current_for_backup(paths);
    if let (Some(d), Some(s), Some(w)) = current {
        let _ = write_backup(paths, &d, &s, &w);
    }
    atomic_write_value(&paths.data_file(), &data)?;
    atomic_write_value(&paths.settings_file(), &settings)?;
    atomic_write_value(&paths.window_file(), &window)?;
    Ok((data, settings, window))
}

fn load_current_for_backup(paths: &Paths) -> (Option<AppData>, Option<SettingsFile>, Option<WindowFile>) {
    let data = util::read_text(&paths.data_file())
        .ok()
        .and_then(|t| parse_data(&t).ok());
    let settings = util::read_text(&paths.settings_file())
        .ok()
        .and_then(|t| parse_settings(&t).ok());
    let window = util::read_text(&paths.window_file())
        .ok()
        .and_then(|t| parse_window(&t).ok());
    (data, settings, window)
}

fn parse_msg(err: ParseFail) -> String {
    match err {
        ParseFail::Syntax(m) | ParseFail::Invalid(m) | ParseFail::TooNew(m) => m,
    }
}

pub fn recover_from_bak(paths: &Paths, file: &str) -> Result<(), String> {
    let path = match file {
        "data" => paths.data_file(),
        "settings" => paths.settings_file(),
        "window" => paths.window_file(),
        _ => return Err("未知文件".into()),
    };
    let text = util::read_text(&bak_path(&path))?;
    match file {
        "data" => {
            let data = parse_data(&text).map_err(parse_msg)?;
            let hotkey = util::read_text(&paths.settings_file())
                .ok()
                .and_then(|t| parse_settings(&t).ok())
                .map(|s| s.invoke.toggle_panel_hotkey)
                .unwrap_or_else(|| "Alt+Space".into());
            validate_data(&data, &hotkey)?;
            atomic_write_value(&path, &data)
        }
        "settings" => {
            let settings = parse_settings(&text).map_err(parse_msg)?;
            validate_settings(&settings)?;
            atomic_write_value(&path, &settings)
        }
        "window" => {
            let window = parse_window(&text).map_err(parse_msg)?;
            validate_window(&window)?;
            atomic_write_value(&path, &window)
        }
        _ => unreachable!(),
    }
}

pub fn use_default_file(paths: &Paths, file: &str) -> Result<(), String> {
    match file {
        "data" => atomic_write_value(&paths.data_file(), &AppData::fresh()),
        "settings" => atomic_write_value(&paths.settings_file(), &SettingsFile::default()),
        "window" => atomic_write_value(&paths.window_file(), &WindowFile::default()),
        _ => Err("未知文件".into()),
    }
}

fn touch(updated: &mut String) {
    *updated = util::now_iso();
}

pub fn create_page(data: &mut AppData, name: Option<String>) -> Result<String, String> {
    let name = validate_name(&name.unwrap_or_else(|| "未命名页面".into()))?;
    let now = util::now_iso();
    let id = util::nid("p_");
    data.pages.push(Page {
        id: id.clone(),
        name,
        icon: None,
        folder_sync_path: None,
        auto_arrange: true,
        created_at: now.clone(),
        updated_at: now.clone(),
        categories: Vec::new(),
    });
    Ok(id)
}

pub fn set_page_auto_arrange(data: &mut AppData, page_id: &str, enabled: bool, cols: u32) -> Result<(), String> {
    {
        let page = data.pages.iter_mut().find(|p| p.id == page_id).ok_or("找不到页面")?;
        page.auto_arrange = enabled;
        touch(&mut page.updated_at);
    }
    if enabled {
        auto_arrange_page(data, page_id, cols)?;
    }
    Ok(())
}

/// 按页面绑定的文件夹路径同步顶层条目：增补新文件、去掉已删除的同步项，保留用户另加的项目与仍在场项的布局。
pub fn sync_page_folder(data: &mut AppData, page_id: &str) -> Result<Vec<String>, String> {
    // 绑定文件夹的面板始终保持自动排列勾选
    if let Some(page) = data.pages.iter_mut().find(|p| p.id == page_id) {
        if page.folder_sync_path.is_some() {
            page.auto_arrange = true;
        }
    }
    let root = data
        .pages
        .iter()
        .find(|p| p.id == page_id)
        .and_then(|p| p.folder_sync_path.clone())
        .ok_or_else(|| "这个面板没有绑定文件夹".to_string())?;
    let root_path = Path::new(&root);
    if !root_path.is_dir() {
        return Err(format!("绑定的文件夹不存在或无法访问：{root}"));
    }
    let root_norm = norm_path(Some(&root)).ok_or("无效的文件夹路径")?;
    let children = crate::shell::list_top_level_entries(root_path)?;
    let mut desired = Vec::new();
    for child in &children {
        match crate::shell::classify_path(child) {
            Ok(item) => desired.push(item),
            Err(_) => continue,
        }
    }
    let category_id = ensure_default_category(data, page_id)?;
    let cat = find_category_mut(data, &category_id).ok_or("找不到分类")?;
    let mut kept = Vec::new();
    let mut new_ids = Vec::new();
    let mut used_desired = std::collections::HashSet::new();
    for existing in cat.items.drain(..) {
        let synced = item_is_direct_child_of(&existing, &root_norm);
        if !synced {
            kept.push(existing);
            continue;
        }
        if let Some((idx, _)) = desired.iter().enumerate().find(|(i, d)| {
            !used_desired.contains(i) && same_identity(&existing, d)
        }) {
            used_desired.insert(idx);
            // 名称随磁盘更新，保留布局 / 热键 / 图标缓存键
            let mut next = existing;
            next.name = desired[idx].name.clone();
            next.kind = desired[idx].kind.clone();
            next.source_path = desired[idx].source_path.clone();
            next.target = desired[idx].target.clone();
            next.args = desired[idx].args.clone();
            next.working_dir = desired[idx].working_dir.clone();
            next.icon_hint = desired[idx].icon_hint.clone();
            next.url = desired[idx].url.clone();
            // 文件夹面板默认自动密铺，不保留旧格子坐标
            next.grid_col = None;
            next.grid_row = None;
            touch(&mut next.updated_at);
            kept.push(next);
        }
        // 磁盘已无此路径 → 丢弃
    }
    for (idx, item) in desired.into_iter().enumerate() {
        if used_desired.contains(&idx) {
            continue;
        }
        new_ids.push(item.id.clone());
        kept.push(item);
    }
    cat.items = kept;
    touch(&mut cat.updated_at);
    if let Some(page) = data.pages.iter_mut().find(|p| p.id == page_id) {
        touch(&mut page.updated_at);
    }
    Ok(new_ids)
}

/// 将页面内各分类的项目按列数重新密铺（从左到右、从上到下）。
pub fn auto_arrange_page(data: &mut AppData, page_id: &str, cols: u32) -> Result<(), String> {
    let cols = cols.max(1);
    let page = data.pages.iter_mut().find(|p| p.id == page_id).ok_or("找不到页面")?;
    for cat in &mut page.categories {
        let mut col = 0u32;
        let mut row = 0u32;
        for item in &mut cat.items {
            item.grid_col = Some(col);
            item.grid_row = Some(row);
            col += 1;
            if col >= cols {
                col = 0;
                row += 1;
            }
            touch(&mut item.updated_at);
        }
        touch(&mut cat.updated_at);
    }
    touch(&mut page.updated_at);
    Ok(())
}

fn item_is_direct_child_of(item: &Item, root_norm: &str) -> bool {
    let path = item
        .target
        .as_deref()
        .filter(|s| !s.is_empty())
        .or(item.source_path.as_deref());
    let Some(path) = path else {
        return false;
    };
    let Some(parent) = Path::new(path).parent() else {
        return false;
    };
    norm_path(parent.to_str()) == Some(root_norm.to_string())
}

pub fn rename_page(data: &mut AppData, id: &str, name: &str) -> Result<(), String> {
    let name = validate_name(name)?;
    let page = data.pages.iter_mut().find(|p| p.id == id).ok_or("找不到页面")?;
    page.name = name;
    touch(&mut page.updated_at);
    Ok(())
}

pub fn delete_page(data: &mut AppData, id: &str, strategy: &str, target_page_id: Option<&str>) -> Result<(), String> {
    if data.pages.len() <= 1 {
        return Err("至少要保留一个页面".into());
    }
    let idx = data.pages.iter().position(|p| p.id == id).ok_or("找不到页面")?;
    match strategy {
        "remove" => {
            data.pages.remove(idx);
        }
        "move" => {
            let target = target_page_id.ok_or("请选择要接收分类的页面")?;
            if target == id {
                return Err("不能移动到正在删除的页面".into());
            }
            let page = data.pages.remove(idx);
            let dest = data.pages.iter_mut().find(|p| p.id == target).ok_or("找不到目标页面")?;
            dest.categories.extend(page.categories);
            touch(&mut dest.updated_at);
        }
        other => return Err(format!("未知的删除方式：{other}")),
    }
    if data.pages.is_empty() {
        return Err("至少要保留一个页面".into());
    }
    Ok(())
}

pub fn reorder_pages(data: &mut AppData, ids: &[String]) -> Result<(), String> {
    if ids.len() != data.pages.len() {
        return Err("页面顺序不完整".into());
    }
    let mut next = Vec::with_capacity(ids.len());
    for id in ids {
        let page = data.pages.iter().find(|p| &p.id == id).ok_or("找不到页面")?.clone();
        next.push(page);
    }
    data.pages = next;
    Ok(())
}

pub fn create_category(data: &mut AppData, page_id: &str, name: Option<String>) -> Result<String, String> {
    let name = validate_name(&name.unwrap_or_else(|| "未命名分类".into()))?;
    let page = data.pages.iter_mut().find(|p| p.id == page_id).ok_or("找不到页面")?;
    let now = util::now_iso();
    let id = util::nid("c_");
    page.categories.push(Category {
        id: id.clone(),
        name,
        collapsed: false,
        hidden: false,
        created_at: now.clone(),
        updated_at: now,
        items: Vec::new(),
        pos_x: None,
        pos_y: None,
    });
    touch(&mut page.updated_at);
    Ok(id)
}

/// 确保页面有一个隐式「无分类」分组（hidden），用于承接未分类时直接拖入的项目。
pub fn ensure_default_category(data: &mut AppData, page_id: &str) -> Result<String, String> {
    let page = data.pages.iter_mut().find(|p| p.id == page_id).ok_or("找不到页面")?;
    if let Some(existing) = page.categories.iter().find(|c| c.hidden) {
        return Ok(existing.id.clone());
    }
    let now = util::now_iso();
    let id = util::nid("c_");
    page.categories.insert(
        0,
        Category {
            id: id.clone(),
            name: "未分类".into(),
            collapsed: false,
            hidden: true,
            created_at: now.clone(),
            updated_at: now,
            items: Vec::new(),
            pos_x: None,
            pos_y: None,
        },
    );
    touch(&mut page.updated_at);
    Ok(id)
}

pub fn rename_category(data: &mut AppData, id: &str, name: &str) -> Result<(), String> {
    let name = validate_name(name)?;
    let cat = find_category_mut(data, id).ok_or("找不到分类")?;
    cat.name = name;
    touch(&mut cat.updated_at);
    Ok(())
}

pub fn delete_category(data: &mut AppData, id: &str, strategy: &str, target_category_id: Option<&str>) -> Result<(), String> {
    let (page_index, cat_index) = locate_category(data, id).ok_or("找不到分类")?;
    let empty = data.pages[page_index].categories[cat_index].items.is_empty();
    if empty {
        data.pages[page_index].categories.remove(cat_index);
        touch(&mut data.pages[page_index].updated_at);
        return Ok(());
    }
    match strategy {
        "remove" => {
            data.pages[page_index].categories.remove(cat_index);
            touch(&mut data.pages[page_index].updated_at);
        }
        "move" => {
            let target = target_category_id.ok_or("请选择要接收项目的分类")?;
            if target == id {
                return Err("不能移动到正在删除的分类".into());
            }
            let (target_page, _) = locate_category(data, target).ok_or("找不到目标分类")?;
            if target_page != page_index {
                return Err("只能移动到同一页面的其他分类".into());
            }
            let items = std::mem::take(&mut data.pages[page_index].categories[cat_index].items);
            data.pages[page_index].categories.remove(cat_index);
            let dest = data.pages[page_index]
                .categories
                .iter_mut()
                .find(|c| c.id == target)
                .ok_or("找不到目标分类")?;
            dest.items.extend(items);
            touch(&mut dest.updated_at);
            touch(&mut data.pages[page_index].updated_at);
        }
        other => return Err(format!("未知的删除方式：{other}")),
    }
    Ok(())
}

pub fn reorder_categories(data: &mut AppData, page_id: &str, ids: &[String]) -> Result<(), String> {
    let page = data.pages.iter_mut().find(|p| p.id == page_id).ok_or("找不到页面")?;
    if ids.len() != page.categories.len() {
        return Err("分类顺序不完整".into());
    }
    let mut next = Vec::with_capacity(ids.len());
    for id in ids {
        let cat = page.categories.iter().find(|c| &c.id == id).ok_or("找不到分类")?.clone();
        next.push(cat);
    }
    page.categories = next;
    touch(&mut page.updated_at);
    Ok(())
}

pub fn set_collapsed(data: &mut AppData, id: &str, collapsed: bool) -> Result<(), String> {
    let cat = find_category_mut(data, id).ok_or("找不到分类")?;
    cat.collapsed = collapsed;
    touch(&mut cat.updated_at);
    Ok(())
}

pub fn push_item(data: &mut AppData, category_id: &str, mut item: Item, force: bool) -> Result<(), String> {
    item.hotkey = normalize_optional_hotkey(&item.hotkey)?;
    validate_item_fields(&item)?;
    validate_name(&item.name)?;
    let cat = find_category_mut(data, category_id).ok_or("找不到分类")?;
    if !force && cat.items.iter().any(|e| same_identity(e, &item)) {
        return Err(format!("「{}」已经在这个分类里", item.name));
    }
    touch(&mut cat.updated_at);
    cat.items.push(item);
    Ok(())
}

pub fn same_identity(a: &Item, b: &Item) -> bool {
    if a.kind != b.kind {
        return false;
    }
    match a.kind.as_str() {
        "url" => a.url.is_some() && a.url == b.url,
        "store_app" => a.aumid.is_some() && a.aumid == b.aumid,
        "system_action" => a.action_id.is_some() && a.action_id == b.action_id,
        "folder_mirror" => a.target.is_some() && norm_path(a.target.as_deref()) == norm_path(b.target.as_deref()),
        _ => {
            let left = norm_path(a.target.as_deref().filter(|s| !s.is_empty()).or(a.source_path.as_deref()));
            let right = norm_path(b.target.as_deref().filter(|s| !s.is_empty()).or(b.source_path.as_deref()));
            left.is_some() && left == right
        }
    }
}

fn norm_path(p: Option<&str>) -> Option<String> {
    p.map(|s| s.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase())
}

pub fn update_item(data: &mut AppData, id: &str, patch: ItemPatch) -> Result<(), String> {
    let item = find_item_mut(data, id).ok_or("找不到项目")?;
    if let Some(name) = patch.name {
        item.name = validate_name(&name)?;
    }
    if let Some(hotkey) = patch.hotkey {
        item.hotkey = hotkey;
    }
    if let Some(admin) = patch.run_as_admin {
        item.run_as_admin = admin;
    }
    if let Some(target) = patch.target {
        let trimmed = target.trim().to_string();
        let next = if trimmed.is_empty() { None } else { Some(trimmed) };
        if next != item.target {
            // 目标换了，原快捷方式记下的图标位置就不再适用
            item.icon_hint = None;
        }
        item.target = next;
    }
    if let Some(source) = patch.source_path {
        let trimmed = source.trim().to_string();
        let next = if trimmed.is_empty() { None } else { Some(trimmed) };
        if next != item.source_path {
            item.icon_hint = None;
        }
        item.source_path = next;
    }
    if let Some(args) = patch.args {
        item.args = args.trim().to_string();
    }
    if let Some(dir) = patch.working_dir {
        item.working_dir = dir.trim().to_string();
    }
    if let Some(url) = patch.url {
        let trimmed = url.trim().to_string();
        item.url = if trimmed.is_empty() { None } else { Some(trimmed) };
        if item.custom_icon.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) {
            item.icon_key = None;
        }
    }
    if let Some(aumid) = patch.aumid {
        let trimmed = aumid.trim().to_string();
        item.aumid = if trimmed.is_empty() { None } else { Some(trimmed) };
    }
    if patch.clear_custom_icon {
        item.custom_icon = None;
        item.icon_key = None;
    } else if let Some(icon) = patch.custom_icon {
        let trimmed = icon.trim().to_string();
        if trimmed.is_empty() {
            item.custom_icon = None;
            item.icon_key = None;
        } else if !Path::new(&trimmed).is_file() {
            return Err(format!("找不到图标文件：{trimmed}"));
        } else {
            item.custom_icon = Some(trimmed);
        }
    }
    if let Some(icon) = patch.icon_key {
        item.icon_key = Some(icon);
    }
    touch(&mut item.updated_at);
    Ok(())
}

#[derive(Default)]
pub struct ItemPatch {
    pub name: Option<String>,
    pub hotkey: Option<Option<String>>,
    pub run_as_admin: Option<bool>,
    pub target: Option<String>,
    pub source_path: Option<String>,
    pub args: Option<String>,
    pub working_dir: Option<String>,
    pub url: Option<String>,
    pub aumid: Option<String>,
    pub custom_icon: Option<String>,
    pub clear_custom_icon: bool,
    pub icon_key: Option<String>,
}

pub fn remove_items(data: &mut AppData, ids: &[String]) -> Result<(), String> {
    for page in &mut data.pages {
        for cat in &mut page.categories {
            let before = cat.items.len();
            cat.items.retain(|i| !ids.iter().any(|id| id == &i.id));
            if cat.items.len() != before {
                touch(&mut cat.updated_at);
            }
        }
    }
    Ok(())
}

pub fn move_item(data: &mut AppData, id: &str, target_category: &str, index: usize) -> Result<(), String> {
    let item = take_item(data, id).ok_or("找不到项目")?;
    let cat = find_category_mut(data, target_category).ok_or("找不到分类")?;
    let index = index.min(cat.items.len());
    cat.items.insert(index, item);
    touch(&mut cat.updated_at);
    Ok(())
}

pub fn mark_launched(data: &mut AppData, id: &str) {
    if let Some(item) = find_item_mut(data, id) {
        item.launch_count = item.launch_count.saturating_add(1);
        item.last_launched_at = Some(util::now_iso());
        touch(&mut item.updated_at);
    }
}

pub fn new_item(kind: &str, name: &str) -> Item {
    let now = util::now_iso();
    Item {
        id: util::nid("i_"),
        kind: kind.into(),
        name: name.into(),
        source_path: None,
        target: None,
        args: String::new(),
        working_dir: String::new(),
        url: None,
        aumid: None,
        action_id: None,
        icon_key: None,
        custom_icon: None,
        icon_hint: None,
        hotkey: None,
        run_as_admin: false,
        launch_count: 0,
        last_launched_at: None,
        created_at: now.clone(),
        updated_at: now,
        grid_col: None,
        grid_row: None,
    }
}

fn locate_category(data: &AppData, id: &str) -> Option<(usize, usize)> {
    for (pi, page) in data.pages.iter().enumerate() {
        if let Some(ci) = page.categories.iter().position(|c| c.id == id) {
            return Some((pi, ci));
        }
    }
    None
}

fn find_category_mut<'a>(data: &'a mut AppData, id: &str) -> Option<&'a mut Category> {
    for page in &mut data.pages {
        if let Some(cat) = page.categories.iter_mut().find(|c| c.id == id) {
            return Some(cat);
        }
    }
    None
}

pub fn find_item_mut<'a>(data: &'a mut AppData, id: &str) -> Option<&'a mut Item> {
    for page in &mut data.pages {
        for cat in &mut page.categories {
            if let Some(item) = cat.items.iter_mut().find(|i| i.id == id) {
                return Some(item);
            }
        }
    }
    None
}

pub fn find_item<'a>(data: &'a AppData, id: &str) -> Option<&'a Item> {
    data.pages.iter().flat_map(|p| p.categories.iter()).flat_map(|c| c.items.iter()).find(|i| i.id == id)
}

fn take_item(data: &mut AppData, id: &str) -> Option<Item> {
    for page in &mut data.pages {
        for cat in &mut page.categories {
            if let Some(idx) = cat.items.iter().position(|i| i.id == id) {
                return Some(cat.items.remove(idx));
            }
        }
    }
    None
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub mode: String,
    pub pages_added: usize,
    pub categories_added: usize,
    pub items_added: usize,
    pub hotkeys_cleared: Vec<String>,
}

pub fn export_zip(paths: &Paths, dest: &Path, data: &AppData, settings: &SettingsFile, window: &WindowFile) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = File::create(dest).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let manifest = ExportManifest {
        app: "desktidy".into(),
        format_version: FORMAT_VERSION,
        exported_at: util::now_iso(),
        data_schema_version: data.schema_version,
        settings_schema_version: settings.schema_version,
        window_schema_version: window.schema_version,
    };
    write_zip(&mut zip, "manifest.json", &util::to_pretty(&manifest)?, opts)?;
    write_zip(&mut zip, "data.json", &util::to_pretty(data)?, opts)?;
    write_zip(&mut zip, "settings.json", &util::to_pretty(settings)?, opts)?;
    write_zip(&mut zip, "window.json", &util::to_pretty(window)?, opts)?;
    if paths.skins().exists() {
        for skin in &settings.custom_skins {
            let dir = paths.skin_dir(&skin.id);
            if !dir.exists() {
                continue;
            }
            for entry in walk_files(&dir) {
                let rel = entry.strip_prefix(&dir).unwrap_or(&entry);
                let name = format!("skins/{}/{}", skin.id, rel.to_string_lossy().replace('\\', "/"));
                let bytes = fs::read(&entry).map_err(|e| e.to_string())?;
                write_zip(&mut zip, &name, &bytes, opts)?;
            }
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn write_zip(zip: &mut zip::ZipWriter<File>, name: &str, bytes: &[u8], opts: zip::write::SimpleFileOptions) -> Result<(), String> {
    use std::io::Write;
    zip.start_file(name, opts).map_err(|e| e.to_string())?;
    zip.write_all(bytes).map_err(|e| e.to_string())?;
    Ok(())
}

fn walk_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(rd) = fs::read_dir(&current) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out
}

pub struct ImportedBundle {
    pub data: AppData,
    pub settings: SettingsFile,
    pub window: WindowFile,
    pub files: Vec<(String, Vec<u8>)>,
}

pub fn read_import_zip(path: &Path) -> Result<ImportedBundle, String> {
    let file = File::open(path).map_err(|e| format!("无法打开导入文件：{e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("不是有效的 zip：{e}"))?;
    let mut manifest = String::new();
    archive
        .by_name("manifest.json")
        .map_err(|_| "压缩包缺少 manifest.json".to_string())?
        .read_to_string(&mut manifest)
        .map_err(|e| e.to_string())?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest).map_err(|_| "manifest.json 无法解析".to_string())?;
    if manifest.get("app").and_then(|v| v.as_str()) != Some("desktidy") {
        return Err("这不是 DeskTidy 的数据包".into());
    }
    if manifest.get("formatVersion").and_then(|v| v.as_u64()) != Some(FORMAT_VERSION as u64) {
        return Err("数据包版本不受支持".into());
    }
    let mut data_text = String::new();
    let mut settings_text = String::new();
    let mut window_text = String::new();
    archive.by_name("data.json").map_err(|_| "缺少 data.json".to_string())?.read_to_string(&mut data_text).map_err(|e| e.to_string())?;
    archive.by_name("settings.json").map_err(|_| "缺少 settings.json".to_string())?.read_to_string(&mut settings_text).map_err(|e| e.to_string())?;
    archive.by_name("window.json").map_err(|_| "缺少 window.json".to_string())?.read_to_string(&mut window_text).map_err(|e| e.to_string())?;
    let data = parse_data(&data_text).map_err(parse_msg)?;
    let settings = parse_settings(&settings_text).map_err(parse_msg)?;
    let window = parse_window(&window_text).map_err(parse_msg)?;
    validate_settings(&settings)?;
    validate_window(&window)?;
    validate_data(&data, &settings.invoke.toggle_panel_hotkey)?;
    let mut files = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
            return Err("压缩包包含不安全的路径".into());
        }
        if name.starts_with("skins/") && !name.ends_with('/') {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            if buf.len() > 5 * 1024 * 1024 {
                return Err("皮肤资源超过 5 MB".into());
            }
            files.push((name, buf));
        }
    }
    Ok(ImportedBundle { data, settings, window, files })
}

pub fn apply_import(
    paths: &Paths,
    current_data: &AppData,
    current_settings: &SettingsFile,
    current_window: &WindowFile,
    bundle: ImportedBundle,
    mode: &str,
    use_imported_settings: bool,
) -> Result<(AppData, SettingsFile, WindowFile, ImportReport), String> {
    let _ = write_backup(paths, current_data, current_settings, current_window)?;
    match mode {
        "replace" => {
            install_skins(paths, &bundle.files, true)?;
            atomic_write_value(&paths.data_file(), &bundle.data)?;
            atomic_write_value(&paths.settings_file(), &bundle.settings)?;
            atomic_write_value(&paths.window_file(), &bundle.window)?;
            Ok((
                bundle.data,
                bundle.settings,
                bundle.window,
                ImportReport {
                    mode: "replace".into(),
                    pages_added: 0,
                    categories_added: 0,
                    items_added: 0,
                    hotkeys_cleared: Vec::new(),
                },
            ))
        }
        "merge" => {
            let (data, cleared, pages_added, categories_added, items_added) =
                merge_data(current_data, bundle.data, &current_settings.invoke.toggle_panel_hotkey)?;
            let settings = if use_imported_settings { bundle.settings } else { current_settings.clone() };
            validate_data(&data, &settings.invoke.toggle_panel_hotkey)?;
            validate_settings(&settings)?;
            install_skins(paths, &bundle.files, false)?;
            atomic_write_value(&paths.data_file(), &data)?;
            if use_imported_settings {
                atomic_write_value(&paths.settings_file(), &settings)?;
            }
            Ok((
                data,
                settings,
                current_window.clone(),
                ImportReport {
                    mode: "merge".into(),
                    pages_added,
                    categories_added,
                    items_added,
                    hotkeys_cleared: cleared,
                },
            ))
        }
        _ => Err("导入方式无效".into()),
    }
}

fn merge_data(current: &AppData, incoming: AppData, panel_hotkey: &str) -> Result<(AppData, Vec<String>, usize, usize, usize), String> {
    let mut data = current.clone();
    let mut known: HashSet<String> = HashSet::new();
    let mut hotkeys: HashSet<String> = HashSet::new();
    let panel = canonical_hotkey(panel_hotkey).unwrap_or_else(|_| panel_hotkey.to_string());
    for page in &data.pages {
        known.insert(page.id.clone());
        for cat in &page.categories {
            known.insert(cat.id.clone());
            for item in &cat.items {
                known.insert(item.id.clone());
                if let Some(hk) = &item.hotkey {
                    if let Ok(c) = canonical_hotkey(hk) {
                        hotkeys.insert(c);
                    }
                }
            }
        }
    }
    let mut cleared = Vec::new();
    let mut pages_added = 0;
    let mut categories_added = 0;
    let mut items_added = 0;
    for mut page in incoming.pages {
        if known.contains(&page.id) {
            if let Some(dest) = data.pages.iter_mut().find(|p| p.id == page.id) {
                for mut cat in page.categories.drain(..) {
                    if known.contains(&cat.id) {
                        if let Some(dest_cat) = dest.categories.iter_mut().find(|c| c.id == cat.id) {
                            for mut item in cat.items.drain(..) {
                                if known.contains(&item.id) {
                                    continue;
                                }
                                clear_conflict(&mut item, &mut hotkeys, &panel, &mut cleared);
                                known.insert(item.id.clone());
                                dest_cat.items.push(item);
                                items_added += 1;
                            }
                        }
                    } else {
                        let mut kept = Vec::new();
                        for mut item in cat.items.drain(..) {
                            if known.contains(&item.id) {
                                continue;
                            }
                            clear_conflict(&mut item, &mut hotkeys, &panel, &mut cleared);
                            known.insert(item.id.clone());
                            kept.push(item);
                            items_added += 1;
                        }
                        cat.items = kept;
                        known.insert(cat.id.clone());
                        dest.categories.push(cat);
                        categories_added += 1;
                    }
                }
            }
        } else {
            let mut cats = Vec::new();
            for mut cat in page.categories.drain(..) {
                if known.contains(&cat.id) {
                    continue;
                }
                let mut kept = Vec::new();
                for mut item in cat.items.drain(..) {
                    if known.contains(&item.id) {
                        continue;
                    }
                    clear_conflict(&mut item, &mut hotkeys, &panel, &mut cleared);
                    known.insert(item.id.clone());
                    kept.push(item);
                    items_added += 1;
                }
                cat.items = kept;
                known.insert(cat.id.clone());
                cats.push(cat);
                categories_added += 1;
            }
            page.categories = cats;
            known.insert(page.id.clone());
            data.pages.push(page);
            pages_added += 1;
        }
    }
    Ok((data, cleared, pages_added, categories_added, items_added))
}

fn clear_conflict(item: &mut Item, hotkeys: &mut HashSet<String>, panel: &str, cleared: &mut Vec<String>) {
    if let Some(hk) = item.hotkey.clone() {
        match canonical_hotkey(&hk) {
            Ok(c) if c != panel && hotkeys.insert(c.clone()) => item.hotkey = Some(c),
            _ => {
                cleared.push(format!("{} ({hk})", item.name));
                item.hotkey = None;
            }
        }
    }
}

fn install_skins(paths: &Paths, files: &[(String, Vec<u8>)], replace: bool) -> Result<(), String> {
    if replace {
        if paths.skins().exists() {
            fs::remove_dir_all(paths.skins()).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(paths.skins()).map_err(|e| e.to_string())?;
    }
    for (name, bytes) in files {
        let rel = name.trim_start_matches("skins/");
        let dest = paths.skins().join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(dest, bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> (PathBuf, Paths) {
        let root = std::env::temp_dir().join(format!("desktidy-test-{}", ulid::Ulid::new()));
        let _ = fs::create_dir_all(&root);
        (root.clone(), Paths::for_root(root))
    }

    fn item(kind: &str, name: &str) -> Item {
        let mut item = new_item(kind, name);
        match kind {
            "app" => item.target = Some("C:\\Apps\\Demo.exe".into()),
            "shortcut" => {
                item.source_path = Some("C:\\Users\\me\\Desktop\\Demo.lnk".into());
                item.target = Some("C:\\Apps\\Demo.exe".into());
            }
            "file" => item.target = Some("C:\\Docs\\a.txt".into()),
            "folder" | "folder_mirror" => item.target = Some("C:\\Docs".into()),
            "url" => item.url = Some("https://example.com".into()),
            "store_app" => item.aumid = Some("Store.App".into()),
            "system_action" => item.action_id = Some("lock".into()),
            _ => {}
        }
        item
    }

    /// 测试用：新页面默认没有分类，这里补一个可见分类便于往里面放项目。
    fn fixture() -> AppData {
        let mut data = AppData::fresh();
        let pid = data.pages[0].id.clone();
        super::create_category(&mut data, &pid, Some("测试分类".into())).unwrap();
        data
    }

    #[test]
    fn fresh_boot_writes_nested_default() {
        let (root, paths) = temp();
        let boot = super::boot(&paths);
        match boot.data {
            Loaded::Ready(data) => {
                assert_eq!(data.pages[0].name, "常用");
                assert!(data.pages[0].categories.is_empty());
                let text = fs::read_to_string(paths.data_file()).unwrap();
                assert!(text.contains("\"pages\""));
                assert!(text.contains("\"categories\""));
                assert!(!text.starts_with('\u{feff}'));
            }
            Loaded::Rejected { notice } => panic!("{}", notice.message),
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn category_delete_strategies_keep_disk_concept() {
        let mut data = fixture();
        let page = data.pages[0].id.clone();
        let a = create_category(&mut data, &page, Some("数据库".into())).unwrap();
        let b = create_category(&mut data, &page, Some("IDE".into())).unwrap();
        push_item(&mut data, &a, item("file", "笔记"), false).unwrap();
        delete_category(&mut data, &a, "move", Some(&b)).unwrap();
        let dest = data.pages[0].categories.iter().find(|c| c.id == b).unwrap();
        assert_eq!(dest.items.len(), 1);
        assert!(data.pages[0].categories.iter().all(|c| c.id != a));
        let mut file = item("file", "另一个");
        file.target = Some("C:\\Docs\\b.txt".into());
        let target = file.target.clone();
        push_item(&mut data, &b, file, false).unwrap();
        delete_category(&mut data, &b, "remove", None).unwrap();
        assert!(data.pages.iter().flat_map(|p| p.categories.iter()).all(|c| c.id != b));
        assert_eq!(target.unwrap(), "C:\\Docs\\b.txt");
    }

    #[test]
    fn refuses_duplicate_hotkey_and_last_page() {
        let mut data = fixture();
        let cat = data.pages[0].categories[0].id.clone();
        let mut a = item("app", "甲");
        a.hotkey = Some("Ctrl+Alt+A".into());
        let mut b = item("app", "乙");
        b.target = Some("C:\\Apps\\Other.exe".into());
        b.hotkey = Some("ctrl+alt+a".into());
        push_item(&mut data, &cat, a, false).unwrap();
        push_item(&mut data, &cat, b, false).unwrap();
        let err = validate_data(&data, "Alt+Space").unwrap_err();
        assert!(err.contains("快捷键"));
        let only = data.pages[0].id.clone();
        let err = delete_page(&mut data, &only, "remove", None).unwrap_err();
        assert!(err.contains("至少"));
    }

    #[test]
    fn truncated_file_restores_bak_or_resets() {
        let (root, paths) = temp();
        let boot = super::boot(&paths);
        let Loaded::Ready(data) = boot.data else { panic!("boot"); };
        let Loaded::Ready(settings) = boot.settings else { panic!("settings"); };
        let mut data = data;
        let pid = data.pages[0].id.clone();
        super::create_category(&mut data, &pid, Some("测试分类".into())).unwrap();
        let cat = data.pages[0].categories[0].id.clone();
        push_item(&mut data, &cat, item("url", "例子"), false).unwrap();
        save_data(&paths, &data, &settings.invoke.toggle_panel_hotkey).unwrap();
        save_data(&paths, &data, &settings.invoke.toggle_panel_hotkey).unwrap();
        assert!(paths.data_file().with_file_name("data.json.bak").exists());
        fs::write(paths.data_file(), b"{ \"schemaVersion\": ").unwrap();
        let again = super::boot(&paths);
        match again.data {
            Loaded::Ready(restored) => {
                assert_eq!(restored.pages[0].categories[0].items[0].name, "例子");
                assert!(again.notices.iter().any(|n| n.code == "restored"));
            }
            Loaded::Rejected { notice } => panic!("{}", notice.message),
        }
        fs::write(paths.data_file(), b"[").unwrap();
        let _ = fs::remove_file(paths.data_file().with_file_name("data.json.bak"));
        let reset = super::boot(&paths);
        match reset.data {
            Loaded::Ready(value) => assert!(value.pages[0].categories.is_empty()),
            Loaded::Rejected { notice } => panic!("{}", notice.message),
        }
        assert!(reset.notices.iter().any(|n| n.code == "reset"));
        let corrupt = fs::read_dir(&root).unwrap().flatten().any(|e| {
            e.file_name().to_string_lossy().contains(".corrupt-")
        });
        assert!(corrupt);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn schema_too_new_is_not_rewritten() {
        let (root, paths) = temp();
        let _ = super::boot(&paths);
        let original = fs::read_to_string(paths.settings_file()).unwrap();
        fs::write(paths.settings_file(), "{\n  \"schemaVersion\": 99\n}\n").unwrap();
        let again = super::boot(&paths);
        assert!(matches!(again.settings, Loaded::Rejected { .. }));
        let after = fs::read_to_string(paths.settings_file()).unwrap();
        assert_eq!(after, "{\n  \"schemaVersion\": 99\n}\n");
        assert_ne!(after, original);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_field_gets_default_and_manual_category_loads() {
        let (root, paths) = temp();
        let boot = super::boot(&paths);
        let Loaded::Ready(mut data) = boot.data else { panic!("boot"); };
        let pid = data.pages[0].id.clone();
        super::create_category(&mut data, &pid, Some("测试分类".into())).unwrap();
        let mut value = serde_json::to_value(&data).unwrap();
        value["pages"][0]["categories"][0]["items"] = serde_json::json!([{
            "id": "i_manualemoji",
            "type": "url",
            "name": "引号\"与😀",
            "url": "https://example.com"
        }]);
        fs::write(paths.data_file(), serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        let again = super::boot(&paths);
        let Loaded::Ready(data) = again.data else { panic!("reload"); };
        let item = &data.pages[0].categories[0].items[0];
        assert_eq!(item.name, "引号\"与😀");
        assert_eq!(item.args, "");
        assert!(!item.run_as_admin);
        let page_id = data.pages[0].id.clone();
        let mut value = serde_json::to_value(&data).unwrap();
        value["pages"][0]["categories"].as_array_mut().unwrap().push(serde_json::json!({
            "id": "c_manualextra000000000001",
            "name": "手工分类",
            "collapsed": false,
            "createdAt": "2026-12-04T16:00:00+08:00",
            "updatedAt": "2026-12-04T16:00:00+08:00",
            "items": []
        }));
        fs::write(paths.data_file(), serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        let manual = super::boot(&paths);
        let Loaded::Ready(data) = manual.data else { panic!("manual"); };
        assert!(data.pages.iter().any(|p| p.id == page_id && p.categories.iter().any(|c| c.name == "手工分类")));
        value["pages"][0]["categories"][1].as_object_mut().unwrap().remove("id");
        let written = serde_json::to_vec_pretty(&value).unwrap();
        fs::write(paths.data_file(), &written).unwrap();
        let bad = super::boot(&paths);
        assert!(matches!(bad.data, Loaded::Rejected { .. }));
        assert_eq!(fs::read(paths.data_file()).unwrap(), written);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn import_failure_keeps_current_and_success_replaces() {
        let (root, paths) = temp();
        let boot = super::boot(&paths);
        let Loaded::Ready(mut data) = boot.data else { panic!("data"); };
        let Loaded::Ready(settings) = boot.settings else { panic!("settings"); };
        let Loaded::Ready(window) = boot.window else { panic!("window"); };
        let pid = data.pages[0].id.clone();
        super::create_category(&mut data, &pid, Some("测试分类".into())).unwrap();
        let mut exported = data.clone();
        let cat = exported.pages[0].categories[0].id.clone();
        push_item(&mut exported, &cat, item("url", "导入项"), false).unwrap();
        let zip_path = root.join("ok.zip");
        export_zip(&paths, &zip_path, &exported, &settings, &window).unwrap();
        let bad = root.join("bad.zip");
        export_zip(&paths, &bad, &exported, &settings, &window).unwrap();
        {
            let file = File::open(&bad).unwrap();
            let mut archive = zip::ZipArchive::new(file).unwrap();
            let mut out = zip::ZipWriter::new(File::create(root.join("bad2.zip")).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).unwrap();
                let name = entry.name().to_string();
                let mut buf = String::new();
                if name == "data.json" {
                    use std::io::Write;
                    out.start_file(name, opts).unwrap();
                    out.write_all(b"{").unwrap();
                } else {
                    use std::io::Read;
                    entry.read_to_string(&mut buf).ok();
                    use std::io::Write;
                    out.start_file(name, opts).unwrap();
                    out.write_all(buf.as_bytes()).unwrap();
                }
            }
            out.finish().unwrap();
        }
        let before = fs::read_to_string(paths.data_file()).unwrap();
        let err = read_import_zip(&root.join("bad2.zip"));
        assert!(err.is_err());
        assert_eq!(fs::read_to_string(paths.data_file()).unwrap(), before);
        let bundle = read_import_zip(&zip_path).unwrap();
        let (data, _, _, report) = apply_import(&paths, &data, &settings, &window, bundle, "replace", true).unwrap();
        assert_eq!(report.mode, "replace");
        assert_eq!(data.pages[0].categories[0].items[0].name, "导入项");
        assert!(list_backups(&paths).len() >= 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn merge_clears_conflicting_hotkey() {
        let mut current = fixture();
        let cat = current.pages[0].categories[0].id.clone();
        let mut existing = item("app", "已有");
        existing.hotkey = Some("Ctrl+Alt+K".into());
        push_item(&mut current, &cat, existing, false).unwrap();
        let mut incoming = fixture();
        incoming.pages[0].id = util::nid("p_");
        incoming.pages[0].name = "外来".into();
        incoming.pages[0].categories[0].id = util::nid("c_");
        let mut extra = item("url", "外来项");
        extra.hotkey = Some("Ctrl+Alt+K".into());
        let cid = incoming.pages[0].categories[0].id.clone();
        push_item(&mut incoming, &cid, extra, false).unwrap();
        let (merged, cleared, pages, _, items) = merge_data(&current, incoming, "Alt+Space").unwrap();
        assert_eq!(pages, 1);
        assert_eq!(items, 1);
        assert_eq!(cleared.len(), 1);
        let imported = merged.pages.iter().find(|p| p.name == "外来").unwrap();
        assert!(imported.categories[0].items[0].hotkey.is_none());
    }

    #[test]
    fn duplicate_target_is_rejected_unless_forced() {
        let mut data = fixture();
        let cat = data.pages[0].categories[0].id.clone();
        push_item(&mut data, &cat, item("file", "笔记"), false).unwrap();
        let err = push_item(&mut data, &cat, item("file", "笔记"), false).unwrap_err();
        assert!(err.contains("已经"));
        push_item(&mut data, &cat, item("file", "笔记"), true).unwrap();
        assert_eq!(data.pages[0].categories[0].items.len(), 2);
    }

    #[test]
    fn page_move_keeps_categories() {
        let mut data = fixture();
        let first = data.pages[0].id.clone();
        let second = create_page(&mut data, Some("开发工具".into())).unwrap();
        let cat = create_category(&mut data, &second, Some("数据库".into())).unwrap();
        push_item(&mut data, &cat, item("folder", "数据目录"), false).unwrap();
        delete_page(&mut data, &second, "move", Some(&first)).unwrap();
        assert!(data.pages.iter().any(|p| p.id == first && p.categories.iter().any(|c| c.name == "数据库" && c.items.len() == 1)));
        assert!(data.pages.iter().all(|p| p.id != second));
    }
}
