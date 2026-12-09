use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::model::{action_label, Item};
use crate::paths::Paths;
use crate::store;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub name: String,
    pub kind: String,
    pub source_path: Option<String>,
    pub target: Option<String>,
    pub args: String,
    pub working_dir: String,
    pub aumid: Option<String>,
    /// 快捷方式自带的图标位置（“路径,序号”）。
    #[serde(default)]
    pub icon_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirRow {
    pub name: String,
    pub relative_path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub status: String,
    pub message: String,
}

struct LnkInfo {
    target: Option<String>,
    args: String,
    working_dir: String,
    /// .lnk 里记录的图标位置，格式“路径,序号”（已展开 %SystemRoot% 之类的环境变量）。
    icon: Option<String>,
}

pub fn classify_path(path: &Path) -> Result<Item, String> {
    if !path.exists() {
        return Err("找不到这个路径".into());
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "未命名".into());
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let full = path.to_string_lossy().to_string();
    if ext == "lnk" {
        let info = parse_lnk(path).unwrap_or(LnkInfo {
            target: None,
            args: String::new(),
            working_dir: String::new(),
            icon: None,
        });
        let mut item = store::new_item("shortcut", &stem);
        item.source_path = Some(full);
        item.target = info.target.filter(|s| !s.is_empty());
        item.args = info.args;
        item.working_dir = info.working_dir;
        item.icon_hint = info.icon;
        return Ok(item);
    }
    if ext == "url" {
        let url = parse_url_file(path).ok_or("这个网址快捷方式里没有 URL")?;
        let mut item = store::new_item("url", &stem);
        item.source_path = Some(full);
        item.url = Some(url);
        return Ok(item);
    }
    if path.is_dir() {
        let mut item = store::new_item("folder", &display_name(path, &stem));
        item.target = Some(full.clone());
        item.source_path = Some(full);
        return Ok(item);
    }
    let kind = if matches!(ext.as_str(), "exe" | "bat" | "cmd" | "com" | "msc") {
        "app"
    } else {
        "file"
    };
    let mut item = store::new_item(kind, &stem);
    item.target = Some(full.clone());
    item.source_path = Some(full);
    Ok(item)
}

fn display_name(path: &Path, fallback: &str) -> String {
    path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| fallback.into())
}

pub fn item_missing(item: &Item) -> bool {
    match item.kind.as_str() {
        "url" | "store_app" | "system_action" => false,
        // 快捷方式：能找到它指向的程序就行。原来的 .lnk（比如桌面上的）被删掉不影响启动，
        // 只有没有记录目标时才退回去看 .lnk 本身。
        "shortcut" => match item.target.as_deref().filter(|s| !s.is_empty()) {
            Some(target) => path_missing(target),
            None => item.source_path.as_deref().map(path_missing).unwrap_or(true),
        },
        _ => item
            .target
            .as_deref()
            .or(item.source_path.as_deref())
            .map(path_missing)
            .unwrap_or(true),
    }
}

fn path_missing(path: &str) -> bool {
    if path.is_empty() || path.starts_with("::") || path.starts_with("shell:") {
        return false;
    }
    !Path::new(path).exists()
}

pub fn launch(item: &Item, as_admin: bool, confirmed: bool) -> LaunchResult {
    if item.kind == "system_action" {
        let id = item.action_id.as_deref().unwrap_or("");
        if crate::model::action_needs_confirm(id) && !confirmed {
            return LaunchResult {
                status: "need_confirm".into(),
                message: format!("确定要{}吗？", action_label(id)),
            };
        }
        return match crate::platform::run_action(id) {
            Ok(()) => LaunchResult {
                status: "ok".into(),
                message: String::new(),
            },
            Err(message) => LaunchResult {
                status: "failed".into(),
                message,
            },
        };
    }
    if item.kind == "url" {
        let url = item.url.clone().unwrap_or_default();
        return shell_open("open", &url, "", "", false);
    }
    if item.kind == "store_app" {
        let aumid = item.aumid.clone().unwrap_or_default();
        let target = format!("shell:AppsFolder\\{aumid}");
        return shell_open("open", &target, "", "", false);
    }
    if item_missing(item) {
        return LaunchResult {
            status: "not_found".into(),
            message: "文件找不到。".into(),
        };
    }
    let file = if as_admin {
        item.target.clone().filter(|s| !s.is_empty()).or(item.source_path.clone()).unwrap_or_default()
    } else if item.kind == "shortcut" {
        item.target.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| item.source_path.clone().unwrap_or_default())
    } else {
        item.target.clone().or(item.source_path.clone()).unwrap_or_default()
    };
    let verb = if as_admin { "runas" } else { "open" };
    shell_open(verb, &file, &item.args, &item.working_dir, as_admin)
}

fn shell_open(verb: &str, file: &str, args: &str, dir: &str, admin: bool) -> LaunchResult {
    if file.is_empty() {
        return LaunchResult {
            status: "failed".into(),
            message: "没有可打开的目标".into(),
        };
    }
    match shell_execute(verb, file, args, dir) {
        Ok(()) => LaunchResult {
            status: "ok".into(),
            message: String::new(),
        },
        Err(message) => LaunchResult {
            status: "failed".into(),
            message: if admin {
                format!("没有启动。如果取消了系统权限确认，可以忽略。{message}")
            } else {
                message
            },
        },
    }
}

pub fn reveal(item: &Item) -> Result<(), String> {
    // 优先定位文件本体（快捷方式指向的 exe / 文档）；目标不存在时才退回到快捷方式文件本身
    let target = item.target.clone().filter(|s| !s.is_empty() && !path_missing(s));
    let path = target
        .or(item.source_path.clone().filter(|s| !s.is_empty()))
        .ok_or("这个项目没有可定位的路径")?;
    if path.contains(['\n', '\r']) {
        return Err("路径无效".into());
    }
    // 路径不存在时 explorer 会回退打开“文档”，这里直接报错
    if path_missing(&path) {
        return Err("找不到这个路径".into());
    }
    spawn_explorer_select(&path)
}

/// 用 raw_arg 原样传给 explorer：普通 arg() 会把引号转义成 \"，explorer 就无法识别 /select。
#[cfg(windows)]
fn spawn_explorer_select(path: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let raw = format!("/select,\"{}\"", path.replace('"', ""));
    Command::new("explorer.exe")
        .raw_arg(raw)
        .spawn()
        .map_err(|e| format!("无法打开资源管理器：{e}"))?;
    Ok(())
}

#[cfg(not(windows))]
fn spawn_explorer_select(_path: &str) -> Result<(), String> {
    Err("仅支持 Windows".into())
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    shell_execute("open", &path.to_string_lossy(), "", "").map_err(|e| e)
}

/// 用系统默认关联打开 http(s)。
pub fn open_http_default(url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err("只打开 http 或 https 地址".into());
    }
    if url.contains(['\n', '\r', '\0']) {
        return Err("网址无效".into());
    }
    shell_execute("open", url, "", "")
}

/// 用指定 exe 打开 URL（浏览器路径 + 网址参数）。
pub fn open_with_exe(exe: &str, url: &str) -> Result<(), String> {
    if exe.contains(['\n', '\r', '\0']) || url.contains(['\n', '\r', '\0']) {
        return Err("路径或网址无效".into());
    }
    if !Path::new(exe).is_file() {
        return Err("找不到浏览器程序".into());
    }
    Command::new(exe)
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法启动浏览器：{e}"))
}

/// 提取浏览器 exe 图标 PNG（供设置页图标行使用）。
pub(crate) fn extract_browser_icon(exe: &str, size: u32) -> Option<Vec<u8>> {
    extract_icon_strict(exe, 0, size)
}

pub(crate) fn browser_icon_cache_key(parts: &[&str]) -> String {
    hash_key(parts)
}

pub fn open_inside(root: &Path, relative: &str) -> Result<(), String> {
    let root = root.canonicalize().map_err(|_| "实时文件夹不存在或无法访问".to_string())?;
    let rel = relative.trim_matches(['\\', '/']);
    let target = if rel.is_empty() { root.clone() } else { root.join(rel) };
    let target = target.canonicalize().map_err(|_| "这个位置不存在".to_string())?;
    if !target.starts_with(&root) {
        return Err("不能打开映射文件夹以外的位置".into());
    }
    shell_execute("open", &target.to_string_lossy(), "", "")
}

/// 列出文件夹顶层条目（跳过隐藏/系统项），目录在前、名称排序。
pub fn list_top_level_entries(folder: &Path) -> Result<Vec<PathBuf>, String> {
    if !folder.is_dir() {
        return Err("请选择一个文件夹".into());
    }
    let mut child_paths = Vec::new();
    for entry in fs::read_dir(folder).map_err(|e| format!("无法读取文件夹：{e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "." || name == ".." {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if is_hidden(&meta) {
            continue;
        }
        child_paths.push(entry.path());
    }
    child_paths.sort_by(|a, b| {
        b.is_dir().cmp(&a.is_dir()).then_with(|| {
            a.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                .cmp(&b.file_name().unwrap_or_default().to_string_lossy().to_lowercase())
        })
    });
    Ok(child_paths)
}

pub fn list_folder(root: &Path, relative: &str, show_hidden: bool) -> Result<Vec<DirRow>, String> {
    let root = root.canonicalize().map_err(|_| "实时文件夹不存在或无法访问".to_string())?;
    let rel = relative.trim_matches(['\\', '/']);
    let dir = if rel.is_empty() { root.clone() } else { root.join(rel) };
    let dir = dir.canonicalize().map_err(|_| "这个子文件夹不存在".to_string())?;
    if !dir.starts_with(&root) {
        return Err("不能浏览映射文件夹以外的位置".into());
    }
    let mut rows = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| format!("无法读取文件夹：{e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "." || name == ".." {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !show_hidden && is_hidden(&meta) {
            continue;
        }
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}\\{name}")
        };
        rows.push(DirRow {
            name,
            relative_path: child_rel,
            is_dir: path.is_dir(),
            size: if path.is_file() { meta.len() } else { 0 },
        });
    }
    rows.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(rows)
}

fn is_hidden(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 2;
        const SYSTEM: u32 = 4;
        return meta.file_attributes() & (HIDDEN | SYSTEM) != 0;
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

pub fn scan_apps() -> Result<Vec<AppEntry>, String> {
    let mut apps = Vec::new();
    for dir in start_menu_dirs() {
        if dir.exists() {
            collect_lnks(&dir, &mut apps);
        }
    }
    match packaged_apps() {
        Ok(mut extra) => apps.append(&mut extra),
        Err(err) => log::warn!("商店应用扫描失败：{err}"),
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    let mut seen = std::collections::HashSet::new();
    apps.retain(|app| {
        let key = if let Some(aumid) = &app.aumid {
            format!("a:{aumid}")
        } else {
            format!(
                "p:{}",
                app.target.clone().unwrap_or_else(|| app.source_path.clone().unwrap_or_default()).to_lowercase()
            )
        };
        seen.insert(key)
    });
    if apps.is_empty() {
        return Err("无法读取开始菜单或商店应用列表".into());
    }
    Ok(apps)
}

fn start_menu_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        dirs.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(programdata) = std::env::var("PROGRAMDATA") {
        dirs.push(PathBuf::from(programdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    dirs
}

fn collect_lnks(dir: &Path, out: &mut Vec<AppEntry>) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(rd) = fs::read_dir(&current) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()).unwrap_or("").eq_ignore_ascii_case("lnk") {
                if let Ok(info) = parse_lnk(&path) {
                    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    if name.is_empty() {
                        continue;
                    }
                    out.push(AppEntry {
                        name,
                        kind: "shortcut".into(),
                        source_path: Some(path.to_string_lossy().to_string()),
                        target: info.target,
                        args: info.args,
                        working_dir: info.working_dir,
                        aumid: None,
                        icon_hint: info.icon,
                    });
                }
            }
        }
    }
}

fn packaged_apps() -> Result<Vec<AppEntry>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Get-StartApps | Select-Object Name,AppID | ConvertTo-Json -Compress";
        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err("Get-StartApps 执行失败".into());
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let value: serde_json::Value = serde_json::from_str(text.trim()).map_err(|e| e.to_string())?;
        let rows = if let Some(arr) = value.as_array() {
            arr.clone()
        } else {
            vec![value]
        };
        let mut apps = Vec::new();
        for row in rows {
            let name = row.get("Name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let app_id = row.get("AppID").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if name.is_empty() || !app_id.contains('!') {
                continue;
            }
            apps.push(AppEntry {
                name,
                kind: "store_app".into(),
                source_path: None,
                target: None,
                args: String::new(),
                working_dir: String::new(),
                aumid: Some(app_id),
                icon_hint: None,
            });
        }
        Ok(apps)
    }
    #[cfg(not(windows))]
    {
        Err("仅支持 Windows".into())
    }
}

pub fn ensure_item_icon(paths: &Paths, item: &Item, size: u32) -> Option<String> {
    let source = icon_source(item)?;
    let mtime = source
        .path
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 版本号：提取方式改过后让旧的（偏小、发糊的）缓存失效。
    let key = hash_key(&[source.key.as_str(), &mtime.to_string(), &size.to_string(), "render-v4"]);
    let dest = paths.icons().join(format!("{key}.png"));
    if !dest.exists() {
        // 依次尝试：快捷方式指定的图标 → 目标程序 / 快捷方式本身的第一个图标 → 系统按文件类型给的图标 → 通用占位图。
        let bytes = render_strict(&source, size)
            .or_else(|| icon_fallbacks(item).iter().find_map(|s| render_strict(s, size)))
            .or_else(|| render_icon(&source, size))
            .or_else(|| fallback_png_for(&source, size))?;
        let _ = fs::create_dir_all(paths.icons());
        if fs::write(&dest, bytes).is_err() {
            return None;
        }
    }
    let _ = filetime_touch(&dest);
    Some(key)
}

struct IconSource {
    key: String,
    path: Option<String>,
    aumid: Option<String>,
    index: i32,
}

fn icon_source(item: &Item) -> Option<IconSource> {
    if let Some(custom) = item.custom_icon.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if Path::new(custom).is_file() {
            return Some(IconSource {
                key: format!("custom:{custom}"),
                path: Some(custom.to_string()),
                aumid: None,
                index: 0,
            });
        }
    }
    match item.kind.as_str() {
        "store_app" => Some(IconSource {
            key: format!("store:{}", item.aumid.clone().unwrap_or_default()),
            path: None,
            aumid: item.aumid.clone(),
            index: 0,
        }),
        "url" => None,
        "system_action" => None,
        _ => {
            // 快捷方式自己指定了图标（常见于 exe / dll 里有很多图标的情况）：按它指定的位置取。
            let hinted = item
                .icon_hint
                .as_deref()
                .map(split_icon_hint)
                .filter(|(path, _)| !path.is_empty() && Path::new(path).is_file());
            if let Some((path, index)) = hinted {
                return Some(IconSource {
                    key: format!("{path},{index}"),
                    path: Some(path),
                    aumid: None,
                    index,
                });
            }
            let path = item
                .target
                .clone()
                .filter(|s| !s.is_empty() && Path::new(s).exists())
                .or(item.source_path.clone());
            path.map(|path| IconSource {
                key: path.clone(),
                path: Some(path),
                aumid: None,
                index: 0,
            })
        }
    }
}

/// 主图标取不到时的备选：目标程序、快捷方式文件本身，都只取第一个图标。
fn icon_fallbacks(item: &Item) -> Vec<IconSource> {
    let mut list = Vec::new();
    if matches!(item.kind.as_str(), "store_app" | "url" | "system_action") {
        return list;
    }
    for path in [item.target.as_deref(), item.source_path.as_deref()].into_iter().flatten() {
        if path.is_empty() || !Path::new(path).exists() {
            continue;
        }
        list.push(IconSource {
            key: path.to_string(),
            path: Some(path.to_string()),
            aumid: None,
            index: 0,
        });
    }
    list
}

/// 只认真正从文件里取到的图标（位图 / exe / dll 里的图标资源）。指定序号取不到时退回第一个图标。
fn render_strict(source: &IconSource, size: u32) -> Option<Vec<u8>> {
    if source.aumid.is_some() {
        return render_icon(source, size);
    }
    let path = source.path.as_deref()?;
    if is_raster_icon(path) {
        if let Some(bytes) = raster_to_png(path, size) {
            return Some(bytes);
        }
    }
    extract_icon_strict(path, source.index, size)
}

fn render_icon(source: &IconSource, size: u32) -> Option<Vec<u8>> {
    if source.aumid.is_none() {
        if let Some(path) = source.path.as_deref() {
            if is_raster_icon(path) {
                if let Some(bytes) = raster_to_png(path, size) {
                    return Some(bytes);
                }
            }
        }
    }
    if let Some(aumid) = &source.aumid {
        if let Some(bytes) = extract_aumid_icon(aumid, size) {
            return Some(bytes);
        }
    }
    let path = source.path.as_deref()?;
    extract_path_icon(path, source.index, size)
}

/// AppsFolder / AUMID：用 IShellItemImageFactory 取真实图标（SHGetFileInfo 对虚拟项经常只给白文件图标）
#[cfg(windows)]
fn extract_aumid_icon(aumid: &str, size: u32) -> Option<Vec<u8>> {
    let parsing = format!("shell:AppsFolder\\{aumid}");
    extract_shell_parsing_icon(&parsing, size)
        .or_else(|| extract_shell_parsing_icon(aumid, size))
        .or_else(|| extract_path_icon(&parsing, 0, size))
}

#[cfg(not(windows))]
fn extract_aumid_icon(_aumid: &str, _size: u32) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn extract_shell_parsing_icon(parsing: &str, size: u32) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName};
    ensure_com();
    let path_w = wide(parsing);
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(path_w.as_ptr()), None) }.ok()?;
    extract_shell_item_image(&item, size)
}

/// 从已有 IShellItem 取图标（拖放 AppsFolder 项时最准）
#[cfg(windows)]
pub fn extract_shell_item_image(item: &windows::Win32::UI::Shell::IShellItem, size: u32) -> Option<Vec<u8>> {
    use windows::core::Interface;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT,
    };
    ensure_com();
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let side = size.max(16) as i32;
    let hbmp = unsafe {
        factory.GetImage(
            SIZE { cx: side, cy: side },
            SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK | SIIGBF_ICONONLY,
        )
    }
    .ok()?;
    let png = unsafe { hbitmap_to_png(hbmp, size) };
    unsafe {
        let _ = DeleteObject(hbmp.into());
    }
    png
}

/// 把拖放时截到的图标 PNG 落到 icons 目录，返回可供 custom_icon 使用的绝对路径
pub fn store_drop_icon(paths: &Paths, bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let key = hash_key(&["drop-icon", &hex_prefix(bytes)]);
    let dest = paths.icons().join(format!("{key}.png"));
    fs::create_dir_all(paths.icons()).ok()?;
    fs::write(&dest, bytes).ok()?;
    Some(dest.to_string_lossy().to_string())
}

pub fn favicon_png(url: &str) -> Option<Vec<u8>> {
    let host = host_of(url)?;
    let page = ureq::get(url).timeout(std::time::Duration::from_secs(4)).call().ok()?;
    let body = page.into_string().unwrap_or_default();
    if let Some(href) = find_icon_href(&body) {
        let abs = resolve_url(url, &href);
        if host_of(&abs).as_deref() == Some(host.as_str()) {
            if let Some(bytes) = download_as_png(&abs) {
                return Some(bytes);
            }
        }
    }
    let origin = format!("https://{host}/favicon.ico");
    download_as_png(&origin)
}

pub fn store_favicon(paths: &Paths, bytes: &[u8]) -> Option<String> {
    let prefix = hex_prefix(bytes);
    let key = hash_key(&[&prefix]);
    let dest = paths.icons().join(format!("{key}.png"));
    fs::create_dir_all(paths.icons()).ok()?;
    fs::write(&dest, bytes).ok()?;
    Some(key)
}

pub fn icon_path(paths: &Paths, key: &str) -> Option<String> {
    let path = paths.icons().join(format!("{key}.png"));
    path.exists().then(|| path.to_string_lossy().to_string())
}

pub fn purge_unused_icons(paths: &Paths, data: &crate::model::AppData) {
    let mut used = std::collections::HashSet::new();
    for page in &data.pages {
        for cat in &page.categories {
            for item in &cat.items {
                if let Some(key) = &item.icon_key {
                    used.insert(key.clone());
                }
            }
        }
    }
    let Ok(rd) = fs::read_dir(paths.icons()) else { return };
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(30 * 24 * 3600);
    for entry in rd.flatten() {
        let path = entry.path();
        let key = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        if used.contains(&key) {
            continue;
        }
        let old = entry.metadata().and_then(|m| m.modified()).map(|t| t < cutoff).unwrap_or(false);
        if old {
            let _ = fs::remove_file(path);
        }
    }
}

fn filetime_touch(path: &Path) -> Option<()> {
    let file = fs::OpenOptions::new().write(true).open(path).ok()?;
    file.set_modified(std::time::SystemTime::now()).ok()
}

fn hash_key(parts: &[&str]) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

fn hex_prefix(bytes: &[u8]) -> String {
    bytes.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn parse_url_file(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(url) = line.strip_prefix("URL=") {
            let url = url.trim();
            if !url.is_empty() {
                return Some(url.to_string());
            }
        }
    }
    None
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let hostport = rest.split(['/', '?', '#']).next()?;
    let host = hostport.split('@').last()?.split(':').next()?.trim().to_ascii_lowercase();
    if host.is_empty() { None } else { Some(host) }
}

fn origin_of(url: &str) -> String {
    let scheme = if url.starts_with("http://") { "http" } else { "https" };
    match host_of(url) {
        Some(host) => format!("{scheme}://{host}"),
        None => String::new(),
    }
}

fn resolve_url(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.starts_with("https://") || href.starts_with("http://") {
        return href.to_string();
    }
    if href.starts_with("//") {
        return format!("https:{href}");
    }
    let origin = origin_of(base);
    if href.starts_with('/') {
        format!("{origin}{href}")
    } else {
        format!("{origin}/{href}")
    }
}

fn find_icon_href(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut search = 0;
    while let Some(rel_at) = lower[search..].find("rel=") {
        let abs = search + rel_at;
        let window_start = abs.saturating_sub(120);
        let window_end = (abs + 240).min(lower.len());
        let window = &lower[window_start..window_end];
        if window.contains("icon") {
            let raw = &html[window_start..window_end];
            if let Some(href) = attr_value(raw, "href") {
                return Some(href);
            }
        }
        search = abs + 4;
        if search >= lower.len() {
            break;
        }
    }
    None
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let idx = lower.find(&format!("{name}="))?;
    let rest = &tag[idx + name.len() + 1..];
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let end = rest[1..].find(quote)?;
        Some(rest[1..1 + end].to_string())
    } else {
        None
    }
}

fn download_as_png(url: &str) -> Option<Vec<u8>> {
    let response = ureq::get(url).timeout(std::time::Duration::from_secs(4)).call().ok()?;
    let mut reader = response.into_reader();
    let mut bytes = Vec::new();
    std::io::Read::take(&mut reader, 1_500_000).read_to_end(&mut bytes).ok()?;
    let image = image::load_from_memory(&bytes).ok()?;
    let image = image.resize(64, 64, image::imageops::FilterType::Lanczos3);
    let mut png = Vec::new();
    image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

fn is_raster_icon(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "ico" | "bmp" | "gif" | "webp" | "tif" | "tiff")
}

fn raster_to_png(path: &str, size: u32) -> Option<Vec<u8>> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() > 12_000_000 {
        return None;
    }
    let image = image::load_from_memory(&bytes).ok()?;
    let side = size.max(16);
    let image = image.resize(side, side, image::imageops::FilterType::Lanczos3);
    let mut png = Vec::new();
    image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

/// 给属性页预览用：从 exe / dll / lnk 等取第一个图标，写成临时 PNG 后返回路径。
/// 位图则原样返回（前端可直接显示）。
pub fn preview_icon(paths: &Paths, src: &str) -> Result<String, String> {
    const SIDE: u32 = 96;
    let src_path = Path::new(src);
    if !src_path.is_file() {
        return Err(format!("找不到图标文件：{src}"));
    }
    if is_raster_icon(src) {
        return Ok(src.to_string());
    }
    let ext = src_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "exe" | "dll" | "lnk" | "icl" | "cpl" | "scr") {
        return Err("不支持的图标格式".into());
    }
    // 多图标资源里取不到指定序号时，extract_icon_strict 会退回第一个。
    let png = extract_icon_strict(src, 0, SIDE)
        .or_else(|| extract_path_icon(src, 0, SIDE))
        .ok_or_else(|| "无法从该文件中提取图标".to_string())?;
    let mtime = fs::metadata(src_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = hash_key(&[src, &mtime.to_string(), &SIDE.to_string(), "preview-v1"]);
    let dir = paths.icons().join("preview");
    let dest = dir.join(format!("{key}.png"));
    if !dest.exists() {
        fs::create_dir_all(&dir).map_err(|e| format!("无法创建目录：{e}"))?;
        fs::write(&dest, &png).map_err(|e| format!("无法保存预览：{e}"))?;
    }
    Ok(dest.to_string_lossy().to_string())
}

/// 把用户手动指定的图标统一转成 PNG，保存到程序数据目录（custom-icons）。
/// 原文件之后被移动或删除也不影响显示。支持常见位图（png/jpg/ico/bmp/gif/webp/tiff）
/// 以及从 exe/dll/lnk 等文件中提取图标；返回副本的绝对路径。
pub fn import_custom_icon(paths: &Paths, src: &str) -> Result<String, String> {
    const MAX_SIDE: u32 = 256;
    let src_path = Path::new(src);
    if !src_path.is_file() {
        return Err(format!("找不到图标文件：{src}"));
    }
    let dir = paths.custom_icons();
    if src_path.starts_with(&dir) {
        return Ok(src.to_string());
    }
    let ext = src_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let png = if is_raster_icon(src) {
        let bytes = fs::read(src).map_err(|e| format!("无法读取图标文件：{e}"))?;
        if bytes.len() > 20_000_000 {
            return Err("图标文件过大（超过 20 MB）".into());
        }
        let mut image = image::load_from_memory(&bytes)
            .map_err(|_| "无法识别该图片格式，或文件已损坏".to_string())?;
        if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
            image = image.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Lanczos3);
        }
        let mut out = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|e| format!("无法转换图标：{e}"))?;
        out
    } else if matches!(ext.as_str(), "exe" | "dll" | "lnk" | "icl" | "cpl" | "scr") {
        extract_path_icon(src, 0, MAX_SIDE).ok_or_else(|| "无法从该文件中提取图标".to_string())?
    } else {
        return Err("不支持的图标格式，请选择 png / jpg / ico / bmp / gif / webp / tiff，或 exe / dll / lnk".into());
    };
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hasher.write(&png);
    let dest = dir.join(format!("{:016x}.png", hasher.finish()));
    if !dest.exists() {
        fs::create_dir_all(&dir).map_err(|e| format!("无法创建目录：{e}"))?;
        fs::write(&dest, &png).map_err(|e| format!("无法保存图标：{e}"))?;
    }
    Ok(dest.to_string_lossy().to_string())
}

/// 删除不再被任何项目引用的图标副本
pub fn purge_custom_icons(paths: &Paths, data: &crate::model::AppData) {
    let mut used = std::collections::HashSet::new();
    for page in &data.pages {
        for cat in &page.categories {
            for item in &cat.items {
                if let Some(icon) = item.custom_icon.as_deref() {
                    used.insert(PathBuf::from(icon));
                }
            }
        }
    }
    let Ok(rd) = fs::read_dir(paths.custom_icons()) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        if !used.contains(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

fn fallback_png_for(source: &IconSource, size: u32) -> Option<Vec<u8>> {
    let is_dir = source
        .path
        .as_deref()
        .map(|p| Path::new(p).is_dir())
        .unwrap_or(false);
    if is_dir {
        fallback_folder_png(size)
    } else {
        fallback_file_png(size, source.path.as_deref())
    }
}

fn fallback_folder_png(size: u32) -> Option<Vec<u8>> {
    let mut img = image::RgbaImage::new(size, size);
    let s = size as i32;
    let tab_h = (s / 5).max(3);
    let body_top = tab_h + 1;
    let left = (s / 8).max(2);
    let right = s - left;
    let tab_w = (s * 2 / 5).max(left + 4);
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        let xi = x as i32;
        let yi = y as i32;
        let in_tab = yi >= 2 && yi < body_top && xi >= left && xi < tab_w;
        let in_body = yi >= body_top && yi < s - 2 && xi >= left && xi < right;
        *pixel = if in_tab {
            image::Rgba([245, 198, 90, 255])
        } else if in_body {
            image::Rgba([255, 213, 102, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        };
    }
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

fn fallback_file_png(size: u32, path: Option<&str>) -> Option<Vec<u8>> {
    let ext = path
        .and_then(|p| Path::new(p).extension())
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let color = match ext.as_str() {
        "doc" | "docx" | "rtf" | "odt" => [42, 86, 153],
        "xls" | "xlsx" | "csv" | "ods" => [33, 115, 70],
        "ppt" | "pptx" | "odp" => [183, 71, 42],
        "pdf" => [180, 40, 40],
        "txt" | "md" | "log" => [96, 110, 130],
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => [56, 142, 142],
        "mp4" | "mkv" | "avi" | "mov" | "wmv" => [106, 62, 160],
        "mp3" | "wav" | "flac" | "aac" | "m4a" => [46, 125, 150],
        "zip" | "rar" | "7z" | "tar" | "gz" => [160, 120, 40],
        "exe" | "msi" | "bat" | "cmd" | "ps1" => [70, 100, 180],
        "html" | "htm" | "url" => [200, 100, 40],
        _ => [110, 120, 140],
    };
    let mut img = image::RgbaImage::new(size, size);
    let s = size as i32;
    let left = (s / 5).max(2);
    let right = s - left;
    let top = (s / 8).max(2);
    let bottom = s - top;
    let fold = (s / 4).max(4);
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        let xi = x as i32;
        let yi = y as i32;
        let in_fold_cut = xi > right - fold && yi < top + fold;
        let in_page = xi >= left && xi < right && yi >= top && yi < bottom && !in_fold_cut;
        let in_fold = xi >= right - fold && xi < right && yi >= top && yi < top + fold && (xi + yi >= right + top - 1);
        *pixel = if in_page {
            image::Rgba([color[0], color[1], color[2], 255])
        } else if in_fold {
            image::Rgba([
                color[0].saturating_add(30),
                color[1].saturating_add(30),
                color[2].saturating_add(30),
                255,
            ])
        } else {
            image::Rgba([0, 0, 0, 0])
        };
    }
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

/// 展开 %SystemRoot% 这类环境变量（快捷方式里的图标路径经常这么写）。
#[cfg(windows)]
fn expand_env(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(value) if !name.is_empty() => out.push_str(&value),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 把“路径,序号”拆开；末尾不是数字时整段当路径，序号取 0（第一个图标）。
fn split_icon_hint(hint: &str) -> (String, i32) {
    let hint = hint.trim();
    if let Some((path, index)) = hint.rsplit_once(',') {
        if let Ok(index) = index.trim().parse::<i32>() {
            return (path.trim().trim_matches('"').to_string(), index);
        }
    }
    (hint.trim_matches('"').to_string(), 0)
}

#[cfg(windows)]
fn ensure_com() {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

#[cfg(windows)]
fn parse_lnk(path: &Path) -> Result<LnkInfo, String> {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    ensure_com();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let persist: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        let path_w = wide(&path.to_string_lossy());
        persist.Load(PCWSTR(path_w.as_ptr()), STGM_READ).map_err(|e| e.to_string())?;
        let mut target = [0u16; 1024];
        let _ = link.GetPath(&mut target, std::ptr::null_mut(), 0);
        let mut args = [0u16; 1024];
        let _ = link.GetArguments(&mut args);
        let mut dir = [0u16; 1024];
        let _ = link.GetWorkingDirectory(&mut dir);
        let mut icon_path = [0u16; 1024];
        let mut icon_index = 0i32;
        let _ = link.GetIconLocation(&mut icon_path, &mut icon_index);
        let icon_path = expand_env(&from_wide(&icon_path));
        let target = from_wide(&target);
        Ok(LnkInfo {
            target: if target.is_empty() { None } else { Some(target) },
            args: from_wide(&args),
            working_dir: from_wide(&dir),
            icon: if icon_path.is_empty() { None } else { Some(format!("{icon_path},{icon_index}")) },
        })
    }
}

#[cfg(not(windows))]
fn parse_lnk(_path: &Path) -> Result<LnkInfo, String> {
    Err("仅支持 Windows".into())
}

#[cfg(windows)]
fn shell_execute(verb: &str, file: &str, args: &str, dir: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    ensure_com();
    unsafe {
        let verb_w = wide(verb);
        let file_w = wide(file);
        let args_w = wide(args);
        let dir_w = wide(dir);
        let result = ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(file_w.as_ptr()),
            if args.is_empty() { PCWSTR::null() } else { PCWSTR(args_w.as_ptr()) },
            if dir.is_empty() { PCWSTR::null() } else { PCWSTR(dir_w.as_ptr()) },
            SW_SHOWNORMAL,
        );
        let code = result.0 as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(format!("系统无法打开（代码 {code}）"))
        }
    }
}

#[cfg(not(windows))]
fn shell_execute(_verb: &str, _file: &str, _args: &str, _dir: &str) -> Result<(), String> {
    Err("仅支持 Windows".into())
}

/// 从 exe / dll / ico 等文件的图标资源里取图标。指定序号取不到（序号越界、资源 ID 不对等）时，
/// 退回取第一个图标，避免文件里图标一多就整个显示为空白。
#[cfg(windows)]
fn extract_icon_strict(path: &str, index: i32, size: u32) -> Option<Vec<u8>> {
    extract_icon_at(path, index, size).or_else(|| if index != 0 { extract_icon_at(path, 0, size) } else { None })
}

#[cfg(windows)]
fn extract_icon_at(path: &str, index: i32, size: u32) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::SHDefExtractIconW;
    use windows::Win32::UI::WindowsAndMessaging::HICON;
    ensure_com();
    unsafe {
        let mut icon = HICON::default();
        let path_w = wide(path);
        // nIconSize：低 16 位是大图标尺寸，高 16 位是小图标尺寸。两个都给目标尺寸，系统才会取对应分辨率的图标。
        if SHDefExtractIconW(PCWSTR(path_w.as_ptr()), index, 0, Some(&mut icon), None, size | (size << 16)).is_ok()
            && !icon.is_invalid()
        {
            return hicon_to_png(icon, size);
        }
    }
    None
}

#[cfg(windows)]
fn extract_path_icon(path: &str, index: i32, size: u32) -> Option<Vec<u8>> {
    if let Some(bytes) = extract_icon_strict(path, index, size) {
        return Some(bytes);
    }
    // 关联类型 / 文件夹：走系统文件图标（Word、PDF、目录等）
    extract_shell_file_icon(path, size)
}

#[cfg(not(windows))]
fn extract_icon_strict(_path: &str, _index: i32, _size: u32) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn extract_shell_file_icon(path: &str, size: u32) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES};
    ensure_com();
    let path_w = wide(path);
    let exists = Path::new(path).exists();
    let is_dir = Path::new(path).is_dir();
    let size_flag = if size >= 48 { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    // 真实路径优先（拿到关联程序真正的图标）；失败再按扩展名/目录属性取
    let attempts: [(u32, u32); 2] = if exists {
        [
            (0, (SHGFI_ICON | size_flag | SHGFI_SYSICONINDEX).0),
            (
                if is_dir {
                    FILE_ATTRIBUTE_DIRECTORY.0
                } else {
                    FILE_ATTRIBUTE_NORMAL.0
                },
                (SHGFI_ICON | size_flag | SHGFI_USEFILEATTRIBUTES).0,
            ),
        ]
    } else {
        [
            (
                if is_dir {
                    FILE_ATTRIBUTE_DIRECTORY.0
                } else {
                    FILE_ATTRIBUTE_NORMAL.0
                },
                (SHGFI_ICON | size_flag | SHGFI_USEFILEATTRIBUTES).0,
            ),
            (0, (SHGFI_ICON | size_flag).0),
        ]
    };
    unsafe {
        for (attrs, flags) in attempts {
            let mut info = SHFILEINFOW::default();
            let ok = SHGetFileInfoW(
                PCWSTR(path_w.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(attrs),
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                windows::Win32::UI::Shell::SHGFI_FLAGS(flags),
            );
            if ok != 0 && !info.hIcon.is_invalid() {
                return hicon_to_png(info.hIcon, size);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn extract_path_icon(_path: &str, _index: i32, _size: u32) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
unsafe fn hicon_to_png(icon: windows::Win32::UI::WindowsAndMessaging::HICON, size: u32) -> Option<Vec<u8>> {
    use std::mem::size_of;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL};
    let hdc = GetDC(None);
    let mem = CreateCompatibleDC(Some(hdc));
    if mem.is_invalid() {
        ReleaseDC(None, hdc);
        let _ = DestroyIcon(icon);
        return None;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = size as i32;
    info.bmiHeader.biHeight = -(size as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB.0;
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let hbmp = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    let old = SelectObject(mem, hbmp.into());
    let _ = DrawIconEx(mem, 0, 0, icon, size as i32, size as i32, 0, None, DI_NORMAL);
    let len = (size * size * 4) as usize;
    let on_black = std::slice::from_raw_parts(bits as *const u8, len).to_vec();
    // 老式图标没有 alpha 通道，画出来 alpha 全是 0，直接存会得到一张全透明的“空白图标”。
    // 这种情况在白底上再画一次，用黑白两次的差值还原出透明部分。
    let on_white = if on_black.chunks_exact(4).any(|p| p[3] != 0) {
        None
    } else {
        std::ptr::write_bytes(bits as *mut u8, 0xFF, len);
        let _ = DrawIconEx(mem, 0, 0, icon, size as i32, size as i32, 0, None, DI_NORMAL);
        Some(std::slice::from_raw_parts(bits as *const u8, len).to_vec())
    };
    let mut rgba = vec![0u8; len];
    let mut i = 0;
    while i + 3 < len {
        rgba[i] = on_black[i + 2];
        rgba[i + 1] = on_black[i + 1];
        rgba[i + 2] = on_black[i];
        rgba[i + 3] = match &on_white {
            None => on_black[i + 3],
            Some(white) => {
                let diff = (white[i] as i32 - on_black[i] as i32).abs()
                    + (white[i + 1] as i32 - on_black[i + 1] as i32).abs()
                    + (white[i + 2] as i32 - on_black[i + 2] as i32).abs();
                (255 - diff / 3).clamp(0, 255) as u8
            }
        };
        i += 4;
    }
    SelectObject(mem, old);
    let _ = DeleteObject(hbmp.into());
    let _ = DeleteDC(mem);
    ReleaseDC(None, hdc);
    let _ = DestroyIcon(icon);
    let image = image::RgbaImage::from_raw(size, size, rgba)?;
    let mut png = Vec::new();
    image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

#[cfg(windows)]
unsafe fn hbitmap_to_png(hbmp: windows::Win32::Graphics::Gdi::HBITMAP, size: u32) -> Option<Vec<u8>> {
    use std::mem::{size_of, zeroed};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    let mut bmp: BITMAP = zeroed();
    if GetObjectW(HGDIOBJ(hbmp.0), size_of::<BITMAP>() as i32, Some(&mut bmp as *mut _ as *mut _)) == 0 {
        return None;
    }
    let src_w = bmp.bmWidth.max(1);
    let src_h = bmp.bmHeight.abs().max(1);
    let hdc = GetDC(None);
    let mem = CreateCompatibleDC(Some(hdc));
    if mem.is_invalid() {
        ReleaseDC(None, hdc);
        return None;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = src_w;
    info.bmiHeader.biHeight = -src_h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB.0;
    let mut pixels = vec![0u8; (src_w * src_h * 4) as usize];
    let rows = GetDIBits(
        mem,
        hbmp,
        0,
        src_h as u32,
        Some(pixels.as_mut_ptr() as *mut _),
        &mut info,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(mem);
    ReleaseDC(None, hdc);
    if rows == 0 {
        return None;
    }
    let mut rgba = vec![0u8; pixels.len()];
    let mut i = 0;
    while i + 3 < pixels.len() {
        rgba[i] = pixels[i + 2];
        rgba[i + 1] = pixels[i + 1];
        rgba[i + 2] = pixels[i];
        rgba[i + 3] = if pixels[i + 3] == 0 { 255 } else { pixels[i + 3] };
        i += 4;
    }
    let src = image::RgbaImage::from_raw(src_w as u32, src_h as u32, rgba)?;
    let resized = image::imageops::resize(&src, size, size, image::imageops::FilterType::Lanczos3);
    let mut png = Vec::new();
    resized
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(source: Option<&str>, target: Option<&str>) -> Item {
        let mut item = store::new_item("shortcut", "demo");
        item.source_path = source.map(|s| s.to_string());
        item.target = target.map(|s| s.to_string());
        item
    }

    #[test]
    fn shortcut_with_deleted_lnk_is_not_missing_when_target_exists() {
        let exe = std::env::current_exe().unwrap().to_string_lossy().to_string();
        let item = shortcut(Some(r"Z:\no-such-dir\gone.lnk"), Some(&exe));
        assert!(!item_missing(&item));
    }

    #[test]
    fn shortcut_is_missing_when_target_is_gone() {
        let exe = std::env::current_exe().unwrap().to_string_lossy().to_string();
        let item = shortcut(Some(&exe), Some(r"Z:\no-such-dir\gone.exe"));
        assert!(item_missing(&item));
    }

    #[test]
    fn shortcut_without_target_falls_back_to_lnk() {
        let exe = std::env::current_exe().unwrap().to_string_lossy().to_string();
        assert!(!item_missing(&shortcut(Some(&exe), None)));
        assert!(item_missing(&shortcut(Some(r"Z:\no-such-dir\gone.lnk"), None)));
    }

    #[test]
    fn icon_hint_splits_path_and_index() {
        assert_eq!(split_icon_hint(r"C:\Windows\system32\Mycomput.dll,2"), (r"C:\Windows\system32\Mycomput.dll".to_string(), 2));
        assert_eq!(split_icon_hint(r"C:\Windows\system32\wdc.dll,-108"), (r"C:\Windows\system32\wdc.dll".to_string(), -108));
        assert_eq!(split_icon_hint(r"C:\a,b\app.exe"), (r"C:\a,b\app.exe".to_string(), 0));
        assert_eq!(split_icon_hint(r#""C:\app.ico""#), (r"C:\app.ico".to_string(), 0));
    }

    #[cfg(windows)]
    #[test]
    fn env_vars_are_expanded() {
        std::env::set_var("DESKTIDY_TEST_ROOT", r"C:\Root");
        assert_eq!(expand_env(r"%DESKTIDY_TEST_ROOT%\system32\x.dll"), r"C:\Root\system32\x.dll");
        assert_eq!(expand_env(r"%NO_SUCH_VAR_XYZ%\x"), r"%NO_SUCH_VAR_XYZ%\x");
        assert_eq!(expand_env("100%"), "100%");
    }


    #[test]
    fn icon_hint_is_used_as_primary_icon_source() {
        let dll = std::env::current_exe().unwrap().to_string_lossy().to_string();
        let mut item = shortcut(Some(r"Z:\gone.lnk"), Some(r"Z:\gone.exe"));
        item.icon_hint = Some(format!("{dll},3"));
        let source = icon_source(&item).unwrap();
        assert_eq!(source.path.as_deref(), Some(dll.as_str()));
        assert_eq!(source.index, 3);
        // 备选里不会混进不存在的路径
        assert!(icon_fallbacks(&item).is_empty());
    }
}
