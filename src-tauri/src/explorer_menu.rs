//! 资源管理器右键菜单「添加到 Tidy」。
//!
//! 开启后在 HKCU\Software\Classes\*\shell 下登记一个菜单项，命令为 `DeskTidy.exe --add "%1"`。
//! 点击后由（已运行的）实例收到路径，呼出面板并弹出「选择分类」对话框。
//! 只写当前用户的注册表，不需要管理员权限；关闭开关时删除该菜单项。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::shell::AppEntry;
use crate::winctl;

/// 普通文件（exe、文档等）
const VERB_KEY: &str = r"Software\Classes\*\shell\DeskTidy";
/// 快捷方式（.lnk）单独登记：只有这里能拿到快捷方式本身的路径，
/// 否则 Explorer 会把它解析成目标 exe，名字就变成 exe 的名字。
const LNK_VERB_KEY: &str = r"Software\Classes\lnkfile\shell\DeskTidy";

#[derive(Default)]
struct PendingAdd {
    paths: Vec<String>,
    apps: Vec<AppEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorerAddPayload {
    pub paths: Vec<String>,
    pub apps: Vec<AppEntry>,
}

static PENDING: Mutex<PendingAdd> = Mutex::new(PendingAdd {
    paths: Vec::new(),
    apps: Vec::new(),
});
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// 右键菜单上显示的文字，跟随界面语言和程序名称
fn label(lang: &str, name: &str) -> String {
    let pattern = match lang {
        "zh-TW" => "加入到 {n}",
        "en" => "Add to {n}",
        "ja" => "{n} に追加",
        "ko" => "{n}에 추가",
        "de" => "Zu {n} hinzufügen",
        "fr" => "Ajouter à {n}",
        "es" => "Añadir a {n}",
        "pt" => "Adicionar ao {n}",
        "it" => "Aggiungi a {n}",
        "nl" => "Toevoegen aan {n}",
        "pl" => "Dodaj do {n}",
        "ru" => "Добавить в {n}",
        "tr" => "{n} içine ekle",
        "vi" => "Thêm vào {n}",
        "th" => "เพิ่มไปยัง {n}",
        "id" => "Tambahkan ke {n}",
        "hi" => "{n} में जोड़ें",
        _ => "添加到 {n}",
    };
    pattern.replace("{n}", name)
}

#[cfg(windows)]
mod reg {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn set_str(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        let sub = wide(subkey);
        let name_w = name.map(wide);
        let name_ptr = name_w.as_ref().map(|n| PCWSTR(n.as_ptr())).unwrap_or(PCWSTR::null());
        let data = wide(value);
        let err = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(sub.as_ptr()),
                name_ptr,
                REG_SZ.0,
                Some(data.as_ptr() as *const _),
                (data.len() * 2) as u32,
            )
        };
        if err.0 == 0 {
            Ok(())
        } else {
            Err(format!("写入注册表失败（{}）", err.0))
        }
    }

    pub fn delete_tree(subkey: &str) {
        let sub = wide(subkey);
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()));
        }
    }
}

#[cfg(not(windows))]
mod reg {
    pub fn set_str(_subkey: &str, _name: Option<&str>, _value: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn delete_tree(_subkey: &str) {}
}

/// 按设置登记 / 移除右键菜单（可重复调用，幂等）。
pub fn sync(app: &AppHandle) {
    let settings = app.state::<crate::state::DeskState>().settings_or_default();
    if !settings.general.explorer_menu {
        reg::delete_tree(VERB_KEY);
        reg::delete_tree(LNK_VERB_KEY);
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.to_string_lossy().to_string();
    let name = {
        let trimmed = settings.general.program_name.trim();
        if trimmed.is_empty() { "Tidy" } else { trimmed }
    };
    let text = label(&settings.general.language, name);
    for key in [VERB_KEY, LNK_VERB_KEY] {
        let result = reg::set_str(key, None, &text)
            .and_then(|_| reg::set_str(key, Some("Icon"), &format!("\"{exe}\",0")))
            .and_then(|_| reg::set_str(&format!(r"{key}\command"), None, &format!("\"{exe}\" --add \"%1\"")));
        if let Err(err) = result {
            log::error!("登记资源管理器右键菜单失败：{err}");
        }
    }
}

/// 从命令行参数里取出 `--add <路径>`
pub fn paths_from_args(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--add" {
            if let Some(path) = iter.next() {
                if !path.trim().is_empty() {
                    out.push(path.clone());
                }
            }
        }
    }
    out
}

/// 收到右键菜单传来的路径。多选时 Explorer 会为每个文件各启动一次，
/// 这里短暂合并后再一次性交给面板。
pub fn enqueue(app: &AppHandle, paths: Vec<String>) {
    enqueue_drop(app, paths, Vec::new());
}

/// 悬浮球 / 右键菜单：合并路径与 AppsFolder 应用后呼出面板。
pub fn enqueue_drop(app: &AppHandle, paths: Vec<String>, apps: Vec<AppEntry>) {
    if paths.is_empty() && apps.is_empty() {
        return;
    }
    {
        let mut pending = PENDING.lock().unwrap();
        for path in paths {
            if !pending.paths.iter().any(|existing| existing.eq_ignore_ascii_case(&path)) {
                pending.paths.push(path);
            }
        }
        for app_entry in apps {
            let duplicate = pending.apps.iter().any(|existing| match (&existing.aumid, &app_entry.aumid) {
                (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                _ => existing.name == app_entry.name,
            });
            if !duplicate {
                pending.apps.push(app_entry);
            }
        }
    }
    let mine = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(450));
        if GENERATION.load(Ordering::SeqCst) != mine {
            return;
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = winctl::show_panel(&handle, "instance");
            let _ = handle.emit("explorer:add", ());
        });
    });
}

/// 面板取走待添加的路径与应用（取走即清空）
#[tauri::command]
pub fn explorer_add_take() -> ExplorerAddPayload {
    let pending = std::mem::take(&mut *PENDING.lock().unwrap());
    ExplorerAddPayload {
        paths: pending.paths,
        apps: pending.apps,
    }
}
