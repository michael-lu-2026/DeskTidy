use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{implement, Interface, GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, POINTL, PROPERTYKEY};
use windows::Win32::System::Com::{
    CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop, CF_HDROP, DROPEFFECT,
    DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    DragFinish, DragQueryFileW, HDROP, IShellItem, IShellItem2, IShellItemArray,
    SHCreateShellItemArrayFromDataObject, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_FILESYSPATH,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, FindWindowExW, MSGFLT_ALLOW, WM_COPYDATA, WM_DROPFILES,
};

use crate::shell::AppEntry;

const WM_COPYGLOBALDATA: u32 = 0x0049;

/// System.AppUserModel.ID
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
    pid: 5,
};
/// System.Link.TargetParsingPath
const PKEY_LINK_TARGET_PARSING_PATH: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_BE37_1E090D7727FC),
    pid: 2,
};
/// System.Link.Arguments
const PKEY_LINK_ARGUMENTS: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_BE37_1E090D7727FC),
    pid: 3,
};

#[derive(Default)]
struct DropContent {
    paths: Vec<String>,
    apps: Vec<AppEntry>,
}

impl DropContent {
    fn is_empty(&self) -> bool {
        self.paths.is_empty() && self.apps.is_empty()
    }
}

pub fn attach(app: &AppHandle) {
    // WebView2 子窗口会晚于面板创建出现；多试几次，避免 wry 自带的“仅文件”拖放目标抢回去。
    for delay in [0u64, 300, 1200, 3000] {
        let app = app.clone();
        std::thread::spawn(move || {
            if delay > 0 {
                std::thread::sleep(Duration::from_millis(delay));
            }
            let target = app.clone();
            let _ = app.run_on_main_thread(move || install(&target));
        });
    }
}

/// 小黑猫悬浮球也接收拖放：把 exe / 文档 / 快捷方式拖到猫身上，
/// 等同于资源管理器右键「添加到 Tidy」（呼出面板并选择分类）。
pub fn attach_floater(app: &AppHandle) {
    for delay in [0u64, 300, 1200] {
        let app = app.clone();
        std::thread::spawn(move || {
            if delay > 0 {
                std::thread::sleep(Duration::from_millis(delay));
            }
            let target = app.clone();
            let _ = app.run_on_main_thread(move || install_for(&target, "floater", true));
        });
    }
}

fn install(app: &AppHandle) {
    install_for(app, "panel", false);
}

fn install_for(app: &AppHandle, label: &str, floater: bool) {
    let Some(window) = app.get_webview_window(label) else { return };
    let Ok(foreign) = window.hwnd() else { return };
    let root = HWND(foreign.0);
    for_each_window(root, &mut |hwnd| {
        allow_lower_privilege_drop(hwnd);
        let _ = register(app.clone(), hwnd, floater);
    });
}

fn allow_lower_privilege_drop(hwnd: HWND) {
    for message in [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA] {
        let _ = unsafe { ChangeWindowMessageFilterEx(hwnd, message, MSGFLT_ALLOW, None) };
    }
}

fn register(app: AppHandle, hwnd: HWND, floater: bool) -> bool {
    unsafe {
        let _ = RevokeDragDrop(hwnd);
        let target: IDropTarget = PanelDrop { app, floater }.into();
        RegisterDragDrop(hwnd, &target).is_ok()
    }
}

fn for_each_window(root: HWND, visit: &mut dyn FnMut(HWND)) {
    visit(root);
    let mut previous: Option<HWND> = None;
    loop {
        let Ok(child) = (unsafe { FindWindowExW(Some(root), previous, PCWSTR::null(), PCWSTR::null()) }) else {
            break;
        };
        for_each_window(child, visit);
        previous = Some(child);
    }
}

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn read_drop(data: &IDataObject) -> DropContent {
    let from_shell = content_from_shell_items(data);
    if !from_shell.is_empty() {
        return from_shell;
    }
    content_from_hdrop(data)
}

fn content_from_hdrop(data: &IDataObject) -> DropContent {
    let format = hdrop_format();
    let Ok(medium) = (unsafe { data.GetData(&format) }) else {
        return DropContent::default();
    };
    let hdrop = HDROP(unsafe { medium.u.hGlobal }.0);
    let paths = paths_from_hdrop(hdrop);
    unsafe { DragFinish(hdrop) };
    DropContent {
        paths: paths
            .into_iter()
            .map(|path| path.to_string_lossy().to_string())
            .filter(|path| !path.is_empty())
            .collect(),
        apps: Vec::new(),
    }
}

fn paths_from_hdrop(hdrop: HDROP) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let count = unsafe { DragQueryFileW(hdrop, 0xFFFFFFFF, None) };
    for index in 0..count {
        let characters = unsafe { DragQueryFileW(hdrop, index, None) } as usize;
        if characters == 0 {
            continue;
        }
        let mut buffer = vec![0u16; characters + 1];
        unsafe { DragQueryFileW(hdrop, index, Some(&mut buffer)) };
        paths.push(PathBuf::from(OsString::from_wide(&buffer[..characters])));
    }
    paths
}

fn content_from_shell_items(data: &IDataObject) -> DropContent {
    let Ok(items) = (unsafe { SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) }) else {
        return DropContent::default();
    };
    let count = unsafe { items.GetCount() }.unwrap_or(0);
    let mut content = DropContent::default();
    for index in 0..count {
        let Ok(item) = (unsafe { items.GetItemAt(index) }) else { continue };
        push_shell_item(&mut content, &item);
    }
    content
}

fn push_shell_item(content: &mut DropContent, item: &IShellItem) {
    // 普通文件 / 开始菜单 .lnk：能拿到磁盘路径就走原有 classify_path
    if let Some(path) = shell_name(item, SIGDN_FILESYSPATH) {
        if Path::new(&path).exists() {
            push_path(content, path);
            return;
        }
    }

    let display = shell_name(item, SIGDN_NORMALDISPLAY).unwrap_or_default();

    // 开始菜单里解析不到 .lnk 文件时，仍可能拿到目标 exe
    if let Some(target) = property_string(item, &PKEY_LINK_TARGET_PARSING_PATH).filter(|path| Path::new(path).exists()) {
        let name = if display.is_empty() {
            Path::new(&target)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| target.clone())
        } else {
            display.clone()
        };
        let args = property_string(item, &PKEY_LINK_ARGUMENTS).unwrap_or_default();
        let ext = Path::new(&target)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let kind = if matches!(ext.as_str(), "exe" | "bat" | "cmd" | "com" | "msc") {
            "app"
        } else {
            "shortcut"
        };
        let icon_hint = capture_item_icon_hint(item);
        push_app(
            content,
            AppEntry {
                name,
                kind: kind.into(),
                source_path: None,
                target: Some(target),
                args,
                working_dir: String::new(),
                aumid: None,
                icon_hint,
            },
        );
        return;
    }

    // AppsFolder / UWP：优先读 AppUserModelID，再退回解析名
    let aumid = property_string(item, &PKEY_APP_USER_MODEL_ID)
        .or_else(|| shell_name(item, SIGDN_PARENTRELATIVEPARSING).and_then(|s| aumid_from_parsing(&s)))
        .or_else(|| shell_name(item, SIGDN_DESKTOPABSOLUTEPARSING).and_then(|s| aumid_from_parsing(&s)));
    let Some(aumid) = aumid else { return };

    if Path::new(&aumid).exists() {
        push_path(content, aumid);
        return;
    }

    let name = if display.is_empty() { aumid.clone() } else { display };
    let icon_hint = capture_item_icon_hint(item);
    push_app(
        content,
        AppEntry {
            name,
            kind: "store_app".into(),
            source_path: None,
            target: None,
            args: String::new(),
            working_dir: String::new(),
            aumid: Some(aumid),
            icon_hint,
        },
    );
}

fn capture_item_icon_hint(item: &IShellItem) -> Option<String> {
    let png = crate::shell::extract_shell_item_image(item, 128)?;
    let path = std::env::temp_dir().join(format!("desktidy-drop-{}.png", ulid::Ulid::new()));
    std::fs::write(&path, png).ok()?;
    Some(path.to_string_lossy().to_string())
}

fn push_path(content: &mut DropContent, path: String) {
    if content.paths.iter().any(|existing| existing.eq_ignore_ascii_case(&path)) {
        return;
    }
    content.paths.push(path);
}

fn push_app(content: &mut DropContent, app: AppEntry) {
    if let Some(aumid) = app.aumid.as_deref() {
        if content.apps.iter().any(|row| row.aumid.as_deref() == Some(aumid)) {
            return;
        }
    } else if let Some(target) = app.target.as_deref() {
        if content.apps.iter().any(|row| row.target.as_deref() == Some(target)) {
            return;
        }
    }
    content.apps.push(app);
}

fn shell_name(item: &IShellItem, form: windows::Win32::UI::Shell::SIGDN) -> Option<String> {
    let Ok(name) = (unsafe { item.GetDisplayName(form) }) else {
        return None;
    };
    let value = OsString::from_wide(unsafe { name.as_wide() })
        .to_string_lossy()
        .trim()
        .to_string();
    unsafe { CoTaskMemFree(Some(name.0 as _)) };
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn property_string(item: &IShellItem, key: &PROPERTYKEY) -> Option<String> {
    let item2: IShellItem2 = item.cast().ok()?;
    let Ok(value) = (unsafe { item2.GetString(key) }) else {
        return None;
    };
    let text = OsString::from_wide(unsafe { value.as_wide() })
        .to_string_lossy()
        .trim()
        .to_string();
    unsafe { CoTaskMemFree(Some(value.0 as _)) };
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// 从 AppsFolder 等虚拟项的解析名里取出 AUMID。
fn aumid_from_parsing(parsing: &str) -> Option<String> {
    let trimmed = parsing.trim();
    if trimmed.is_empty() {
        return None;
    }
    if Path::new(trimmed).exists() {
        return Some(trimmed.to_string());
    }

    let lowered = trimmed.to_ascii_lowercase();
    let rest = if let Some(rest) = lowered
        .strip_prefix("shell:appsfolder\\")
        .or_else(|| lowered.strip_prefix("shell:appsfolder/"))
    {
        &trimmed[trimmed.len() - rest.len()..]
    } else if let Some(rest) = lowered
        .strip_prefix("applications\\")
        .or_else(|| lowered.strip_prefix("applications/"))
    {
        &trimmed[trimmed.len() - rest.len()..]
    } else if let Some(idx) = trimmed.rfind(['\\', '/']) {
        &trimmed[idx + 1..]
    } else {
        trimmed
    };

    let aumid = rest.trim().trim_matches('"');
    if aumid.is_empty() || aumid.starts_with("::") {
        return None;
    }
    // 像 C:\... 这种路径：存在才当文件，否则不是合法 AUMID
    if aumid.len() >= 3 && aumid.as_bytes()[1] == b':' {
        return Path::new(aumid).exists().then(|| aumid.to_string());
    }
    Some(aumid.to_string())
}

/// OLE 要求返回值必须是源允许效果的子集。AppsFolder 常只给 LINK，硬写 COPY 会变成禁止光标。
fn accept_drop_effect(allowed: DROPEFFECT) -> DROPEFFECT {
    let bits = allowed.0;
    if bits & DROPEFFECT_COPY.0 != 0 {
        DROPEFFECT_COPY
    } else if bits & DROPEFFECT_LINK.0 != 0 {
        DROPEFFECT_LINK
    } else if bits & DROPEFFECT_MOVE.0 != 0 {
        DROPEFFECT_MOVE
    } else if bits == 0 || bits == !0 {
        // 少数源把 allowed 写成 0 / 全位；按复制处理，仍比禁止符好排查
        DROPEFFECT_COPY
    } else {
        DROPEFFECT_NONE
    }
}

fn set_drop_effect(pdweffect: *mut DROPEFFECT) {
    if pdweffect.is_null() {
        return;
    }
    unsafe {
        let allowed = *pdweffect;
        *pdweffect = accept_drop_effect(allowed);
    }
}

fn emit_at(app: &AppHandle, event: &str, screen: &POINTL, content: Option<&DropContent>) {
    let Some(window) = app.get_webview_window("panel") else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    let origin = window.inner_position().map(|point| (point.x, point.y)).unwrap_or((0, 0));
    let x = (screen.x - origin.0) as f64 / scale;
    let y = (screen.y - origin.1) as f64 / scale;
    let _ = match content {
        Some(content) => app.emit(
            event,
            json!({
                "paths": content.paths,
                "apps": content.apps,
                "x": x,
                "y": y,
            }),
        ),
        None => app.emit(event, json!({ "x": x, "y": y })),
    };
}

#[implement(IDropTarget)]
struct PanelDrop {
    app: AppHandle,
    /// true：挂在悬浮球上，拖入的文件走「添加到」流程；false：挂在主面板上
    floater: bool,
}

impl IDropTarget_Impl for PanelDrop_Impl {
    fn DragEnter(
        &self,
        _pdataobj: windows::core::Ref<'_, IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        set_drop_effect(pdweffect);
        if self.floater {
            let _ = self.app.emit("floater:drag", json!({ "over": true }));
        } else {
            emit_at(&self.app, "drop:hover", pt, None);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        set_drop_effect(pdweffect);
        if !self.floater {
            emit_at(&self.app, "drop:hover", pt, None);
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if self.floater {
            let _ = self.app.emit("floater:drag", json!({ "over": false }));
        } else {
            let _ = self.app.emit("drop:leave", json!({}));
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: windows::core::Ref<'_, IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        set_drop_effect(pdweffect);
        let content = pdataobj.as_ref().map(read_drop).unwrap_or_default();
        if self.floater {
            let _ = self.app.emit("floater:drag", json!({ "over": false }));
            if content.is_empty() {
                log::warn!("拖到悬浮球的内容无法识别");
                return Ok(());
            }
            crate::explorer_menu::enqueue_drop(&self.app, content.paths, content.apps);
            return Ok(());
        }
        if content.is_empty() {
            log::warn!("拖放没有拿到可添加的应用或文件");
            let _ = self.app.emit("drop:leave", json!({}));
            let _ = self.app.emit("toast", json!({ "message": "没有拿到这个应用的信息" }));
            return Ok(());
        }
        emit_at(&self.app, "drop:files", pt, Some(&content));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::aumid_from_parsing;

    #[test]
    fn parses_appsfolder_aumid() {
        assert_eq!(
            aumid_from_parsing(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App").as_deref(),
            Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
        );
        assert_eq!(
            aumid_from_parsing(r"Applications\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App").as_deref(),
            Some("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App")
        );
        assert_eq!(
            aumid_from_parsing(r"::{4234d49b-0245-4df3-b780-389341092e23}\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify").as_deref(),
            Some("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify")
        );
    }
}
