use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{implement, PCWSTR};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{
    CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop, CF_HDROP, DROPEFFECT,
    DROPEFFECT_COPY,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    DragFinish, DragQueryFileW, HDROP, IShellItemArray, SHCreateShellItemArrayFromDataObject,
    SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, FindWindowExW, MSGFLT_ALLOW, WM_COPYDATA, WM_DROPFILES,
};

const WM_COPYGLOBALDATA: u32 = 0x0049;
static RETRY_QUEUED: AtomicBool = AtomicBool::new(false);

pub fn attach(app: &AppHandle) {
    let now = app.clone();
    let _ = app.run_on_main_thread(move || install(&now));
    if RETRY_QUEUED.swap(true, Ordering::SeqCst) {
        return;
    }
    let later = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        let app = later.clone();
        let _ = later.run_on_main_thread(move || {
            RETRY_QUEUED.store(false, Ordering::SeqCst);
            install(&app);
        });
    });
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

fn read_paths(data: &IDataObject) -> Vec<PathBuf> {
    let format = hdrop_format();
    if let Ok(medium) = unsafe { data.GetData(&format) } {
        let hdrop = HDROP(unsafe { medium.u.hGlobal }.0);
        let paths = paths_from_hdrop(hdrop);
        unsafe { DragFinish(hdrop) };
        if !paths.is_empty() {
            return paths;
        }
    }
    paths_from_shell_items(data)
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

fn paths_from_shell_items(data: &IDataObject) -> Vec<PathBuf> {
    let Ok(items) = (unsafe { SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) }) else {
        return Vec::new();
    };
    let count = unsafe { items.GetCount() }.unwrap_or(0);
    let mut paths = Vec::new();
    for index in 0..count {
        let Ok(item) = (unsafe { items.GetItemAt(index) }) else { continue };
        let Ok(name) = (unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }) else { continue };
        let path = PathBuf::from(OsString::from_wide(unsafe { name.as_wide() }));
        unsafe { CoTaskMemFree(Some(name.0 as _)) };
        if !path.as_os_str().is_empty() {
            paths.push(path);
        }
    }
    paths
}

fn emit_at(app: &AppHandle, event: &str, screen: &POINTL, paths: Option<Vec<String>>) {
    let Some(window) = app.get_webview_window("panel") else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    let origin = window.inner_position().map(|point| (point.x, point.y)).unwrap_or((0, 0));
    let x = (screen.x - origin.0) as f64 / scale;
    let y = (screen.y - origin.1) as f64 / scale;
    let _ = match paths {
        Some(paths) => app.emit(event, json!({ "paths": paths, "x": x, "y": y })),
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
        if !pdweffect.is_null() {
            unsafe { *pdweffect = DROPEFFECT_COPY };
        }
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
        if !pdweffect.is_null() {
            unsafe { *pdweffect = DROPEFFECT_COPY };
        }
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
        if !pdweffect.is_null() {
            unsafe { *pdweffect = DROPEFFECT_COPY };
        }
        let paths = pdataobj.as_ref().map(read_paths).unwrap_or_default();
        if self.floater {
            let _ = self.app.emit("floater:drag", json!({ "over": false }));
            if paths.is_empty() {
                log::warn!("拖到悬浮球的内容没有文件路径");
                return Ok(());
            }
            let paths = paths.into_iter().map(|path| path.to_string_lossy().to_string()).collect();
            crate::explorer_menu::enqueue(&self.app, paths);
            return Ok(());
        }
        if paths.is_empty() {
            log::warn!("拖放没有拿到文件路径");
            let _ = self.app.emit("drop:leave", json!({}));
            let _ = self.app.emit("toast", json!({ "message": "没有拿到这个快捷方式的路径" }));
            return Ok(());
        }
        let paths = paths.into_iter().map(|path| path.to_string_lossy().to_string()).collect();
        emit_at(&self.app, "drop:files", pt, Some(paths));
        Ok(())
    }
}
