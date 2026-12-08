//! 常用浏览器探测与按指定浏览器打开 URL（搜索用）。

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::paths::Paths;
use crate::shell;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserInfo {
    pub id: String,
    pub name: String,
    pub installed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_path: Option<String>,
}

struct BrowserSpec {
    id: &'static str,
    name: &'static str,
    /// App Paths 注册表里的 exe 名（如 chrome.exe）
    app_path: Option<&'static str>,
    /// 相对常见安装根的候选路径（会拼 Program Files / LocalAppData 等）
    candidates: &'static [&'static str],
}

const SPECS: &[BrowserSpec] = &[
    BrowserSpec {
        id: "chrome",
        name: "Chrome",
        app_path: Some("chrome.exe"),
        candidates: &[
            r"Google\Chrome\Application\chrome.exe",
            r"Google\Chrome Beta\Application\chrome.exe",
        ],
    },
    BrowserSpec {
        id: "edge",
        name: "Edge",
        app_path: Some("msedge.exe"),
        candidates: &[r"Microsoft\Edge\Application\msedge.exe"],
    },
    BrowserSpec {
        id: "firefox",
        name: "Firefox",
        app_path: Some("firefox.exe"),
        candidates: &[r"Mozilla Firefox\firefox.exe"],
    },
    BrowserSpec {
        id: "brave",
        name: "Brave",
        app_path: Some("brave.exe"),
        candidates: &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
    },
    BrowserSpec {
        id: "opera",
        name: "Opera",
        app_path: Some("opera.exe"),
        candidates: &[
            r"Opera\opera.exe",
            r"Programs\Opera\opera.exe",
            r"Programs\Opera\opera.exe",
        ],
    },
    BrowserSpec {
        id: "qq",
        name: "QQ浏览器",
        app_path: Some("QQBrowser.exe"),
        candidates: &[
            r"Tencent\QQBrowser\QQBrowser.exe",
            r"Tencent\QQBrowser\Application\QQBrowser.exe",
        ],
    },
    BrowserSpec {
        id: "360se",
        name: "360安全浏览器",
        app_path: Some("360se.exe"),
        candidates: &[
            r"360\360se6\Application\360se.exe",
            r"360se6\Application\360se.exe",
        ],
    },
    BrowserSpec {
        id: "360chrome",
        name: "360极速浏览器",
        app_path: Some("360chrome.exe"),
        candidates: &[
            r"360Chrome\Chrome\Application\360chrome.exe",
            r"360\360Chrome\Chrome\Application\360chrome.exe",
        ],
    },
];

pub fn is_known(id: &str) -> bool {
    id == "system" || SPECS.iter().any(|s| s.id == id)
}

pub fn list(paths: &Paths) -> Vec<BrowserInfo> {
    let mut out = vec![BrowserInfo {
        id: "system".into(),
        name: "系统默认".into(),
        installed: true,
        path: None,
        icon_path: None,
    }];
    for spec in SPECS {
        let exe = resolve_exe(spec);
        let installed = exe.as_ref().map(|p| p.is_file()).unwrap_or(false);
        let path = exe.as_ref().map(|p| p.to_string_lossy().to_string());
        let icon_path = if installed {
            exe.as_ref().and_then(|p| cache_browser_icon(paths, spec.id, p))
        } else {
            None
        };
        out.push(BrowserInfo {
            id: spec.id.into(),
            name: spec.name.into(),
            installed,
            path,
            icon_path,
        });
    }
    out
}

/// 用指定浏览器打开 http(s) URL；`system` 走系统关联。
pub fn open_http(url: &str, browser_id: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err("只打开 http 或 https 地址".into());
    }
    if url.contains(['\n', '\r', '\0']) {
        return Err("网址无效".into());
    }
    let id = if browser_id.trim().is_empty() {
        "system"
    } else {
        browser_id.trim()
    };
    if id == "system" {
        return shell::open_http_default(url);
    }
    let spec = SPECS
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("未知浏览器：{id}"))?;
    let exe = resolve_exe(spec).filter(|p| p.is_file()).ok_or_else(|| {
        format!("未安装「{}」，请改选其他浏览器或系统默认", spec.name)
    })?;
    shell::open_with_exe(&exe.to_string_lossy(), url)
}

fn resolve_exe(spec: &BrowserSpec) -> Option<PathBuf> {
    if let Some(name) = spec.app_path {
        if let Some(p) = app_paths_exe(name) {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    for root in install_roots() {
        for rel in spec.candidates {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn install_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA", "ProgramW6432"] {
        if let Ok(v) = std::env::var(key) {
            let p = PathBuf::from(v);
            if p.is_dir() && !roots.iter().any(|r| r == &p) {
                roots.push(p);
            }
        }
    }
    // Opera 有时在 LocalAppData\Programs
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let programs = PathBuf::from(local).join("Programs");
        if programs.is_dir() && !roots.iter().any(|r| r == &programs) {
            roots.push(programs);
        }
    }
    roots
}

#[cfg(windows)]
fn app_paths_exe(exe_name: &str) -> Option<PathBuf> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };

    let sub = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
    let sub_w: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();

    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buf = vec![0u16; 512];
        let mut size = (buf.len() * 2) as u32;
        let ok = unsafe {
            RegGetValueW(
                hive,
                PCWSTR(sub_w.as_ptr()),
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut size),
            )
            .is_ok()
        };
        if !ok {
            continue;
        }
        let n = (size as usize / 2).saturating_sub(1).min(buf.len());
        let path = String::from_utf16_lossy(&buf[..n]);
        let trimmed = path.trim().trim_matches('"');
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    None
}

#[cfg(not(windows))]
fn app_paths_exe(_exe_name: &str) -> Option<PathBuf> {
    None
}

fn cache_browser_icon(paths: &Paths, id: &str, exe: &Path) -> Option<String> {
    let mtime = fs::metadata(exe)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = shell::browser_icon_cache_key(&[
        &exe.to_string_lossy(),
        &mtime.to_string(),
        "48",
        "browser-icon-v1",
        id,
    ]);
    let dir = paths.icons().join("browsers");
    let dest = dir.join(format!("{key}.png"));
    if dest.exists() {
        return Some(dest.to_string_lossy().to_string());
    }
    let png = shell::extract_browser_icon(&exe.to_string_lossy(), 48)?;
    fs::create_dir_all(&dir).ok()?;
    fs::write(&dest, png).ok()?;
    Some(dest.to_string_lossy().to_string())
}
