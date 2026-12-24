//! 自动更新：查询 GitHub 最新正式发布，并在用户同意后下载、启动对应的安装包。

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::state::DeskState;

const REPO: &str = "michael-lu-2026/DeskTidy";
const USER_AGENT: &str = concat!("DeskTidy/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    /// nsis / msi / portable
    pub install_kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    /// started：安装程序已启动，调用方随后退出；opened：已打开发布页面
    pub action: String,
    pub path: Option<String>,
}

/// 解析 v1.2.3 / 1.2.3 这类版本号；带 - 预发布后缀的不参与比较。
fn parse_version(text: &str) -> Option<Vec<u64>> {
    let text = text.trim();
    let text = text.strip_prefix('v').or_else(|| text.strip_prefix('V')).unwrap_or(text);
    if text.is_empty() || text.contains('-') {
        return None;
    }
    let mut parts = Vec::new();
    for part in text.split('.') {
        parts.push(part.parse::<u64>().ok()?);
    }
    Some(parts)
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(a), Some(b)) => {
            let len = a.len().max(b.len());
            for i in 0..len {
                let x = a.get(i).copied().unwrap_or(0);
                let y = b.get(i).copied().unwrap_or(0);
                if x != y {
                    return x > y;
                }
            }
            false
        }
        _ => false,
    }
}

fn install_kind() -> &'static str {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    if dir.join("portable.flag").exists() {
        "portable"
    } else if dir.join("uninstall.exe").is_file() {
        // NSIS 安装会在程序目录放 uninstall.exe
        "nsis"
    } else {
        "msi"
    }
}

fn pick_asset(assets: &[(String, String)], kind: &str, language: &str) -> Option<(String, String)> {
    let find = |pred: &dyn Fn(&str) -> bool| assets.iter().find(|(name, _)| pred(&name.to_ascii_lowercase())).cloned();
    match kind {
        "nsis" => find(&|n| n.ends_with("-setup.exe")),
        "msi" => {
            let lang = if language.to_ascii_lowercase().starts_with("zh") { "_zh-cn.msi" } else { "_en-us.msi" };
            find(&|n| n.ends_with(lang)).or_else(|| find(&|n| n.ends_with(".msi")))
        }
        _ => None,
    }
}

fn fetch_latest(kind: &str, language: &str) -> Result<UpdateInfo, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = ureq::get(&url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(10))
        .call()
        .map_err(|e| format!("检查更新失败：{e}"))?
        .into_string()
        .map_err(|e| format!("检查更新失败：{e}"))?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| format!("检查更新失败：{e}"))?;
    let tag = json.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://github.com/{REPO}/releases/latest"));
    let assets: Vec<(String, String)> = json
        .get("assets")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    let name = a.get("name")?.as_str()?.to_string();
                    let url = a.get("browser_download_url")?.as_str()?.to_string();
                    Some((name, url))
                })
                .collect()
        })
        .unwrap_or_default();
    let current = env!("CARGO_PKG_VERSION").to_string();
    let latest = tag.trim_start_matches(['v', 'V']).to_string();
    let draft = json.get("draft").and_then(|v| v.as_bool()).unwrap_or(false);
    let pre = json.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false);
    let newer = !draft && !pre && is_newer(&tag, &current);
    let asset = if newer { pick_asset(&assets, kind, language) } else { None };
    Ok(UpdateInfo {
        current,
        latest,
        newer,
        release_url,
        asset_name: asset.as_ref().map(|a| a.0.clone()),
        asset_url: asset.map(|a| a.1),
        install_kind: kind.to_string(),
    })
}

/// 检查 GitHub 最新发布。开关关闭时不联网，直接返回没有新版本。
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<UpdateInfo, String> {
    let state = app.state::<DeskState>();
    let settings = state.settings_or_default();
    let enabled = settings.general.auto_update;
    let language = settings.general.language.clone();
    let kind = install_kind();
    if !enabled {
        return Ok(UpdateInfo {
            current: env!("CARGO_PKG_VERSION").to_string(),
            latest: String::new(),
            newer: false,
            release_url: format!("https://github.com/{REPO}/releases/latest"),
            asset_name: None,
            asset_url: None,
            install_kind: kind.to_string(),
        });
    }
    tauri::async_runtime::spawn_blocking(move || fetch_latest(kind, &language))
        .await
        .map_err(|e| e.to_string())?
}

fn safe_name(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) || name.contains("..") {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".exe") || lower.ends_with(".msi") {
        Some(name.to_string())
    } else {
        None
    }
}

fn download(url: &str, dest: &Path) -> Result<(), String> {
    if !url.starts_with(&format!("https://github.com/{REPO}/releases/download/")) {
        return Err("下载地址无效".into());
    }
    let response = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .timeout(Duration::from_secs(600))
        .call()
        .map_err(|e| format!("下载失败：{e}"))?;
    let part = dest.with_extension("part");
    let mut reader = response.into_reader();
    let mut file = std::fs::File::create(&part).map_err(|e| format!("无法写入 {}：{e}", part.display()))?;
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("下载中断：{e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("写入失败：{e}"))?;
        total += n as u64;
    }
    file.flush().map_err(|e| format!("写入失败：{e}"))?;
    drop(file);
    if total < 1024 {
        let _ = std::fs::remove_file(&part);
        return Err("下载的安装包不完整".into());
    }
    std::fs::rename(&part, dest).map_err(|e| format!("保存失败：{e}"))?;
    Ok(())
}

/// 软件的 18 种界面语言代码。安装程序认识 /DT_LANG=<代码>，据此选择界面语言并跳过语言选择框。
const APP_LANGUAGES: [&str; 18] = [
    "zh-CN", "zh-TW", "en", "fr", "de", "es", "pt", "it", "nl", "pl", "ru", "tr", "ja", "ko", "vi", "th", "id", "hi",
];

/// 把软件当前语言规范成安装程序认识的代码；无法对应时返回 None。
fn installer_language_code(language: &str) -> Option<&'static str> {
    let lang = language.trim();
    if let Some(code) = APP_LANGUAGES.iter().find(|c| c.eq_ignore_ascii_case(lang)) {
        return Some(code);
    }
    // 兼容 zh / zh-Hans、zh-Hant、en-US 这类写法
    let lower = lang.to_ascii_lowercase();
    if lower == "zh" || lower.starts_with("zh-hans") || lower.starts_with("zh-cn") {
        return Some("zh-CN");
    }
    if lower.starts_with("zh-hant") || lower.starts_with("zh-tw") || lower.starts_with("zh-hk") {
        return Some("zh-TW");
    }
    let primary = lower.split(['-', '_']).next().unwrap_or("");
    APP_LANGUAGES.iter().find(|c| **c == primary).copied()
}

fn launch_installer(path: &Path, language: &str) -> Result<(), String> {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    let result = if lower.ends_with(".msi") {
        std::process::Command::new("msiexec").arg("/i").arg(path).spawn()
    } else {
        let mut cmd = std::process::Command::new(path);
        match installer_language_code(language) {
            // 让安装程序直接使用软件当前语言，不再弹出语言选择框
            Some(code) => {
                cmd.arg(format!("/DT_LANG={code}"));
            }
            // 对应不上时不传参数，安装程序照常先显示语言选择框（默认 English）
            None => log::warn!("无法把软件语言 {language} 对应到安装程序语言，更新时将显示语言选择框"),
        }
        cmd.spawn()
    };
    result.map(|_| ()).map_err(|e| format!("无法启动安装程序：{e}"))
}

/// 用户同意更新后：便携版或找不到安装包时打开发布页面；否则下载安装包并启动。
/// 返回 started 时前端应退出程序，让安装程序替换文件。
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<InstallOutcome, String> {
    let state = app.state::<DeskState>();
    let settings = state.settings_or_default();
    if !settings.general.auto_update {
        return Err("自动更新已关闭".into());
    }
    let language = settings.general.language.clone();
    let kind = install_kind();
    tauri::async_runtime::spawn_blocking(move || {
        let info = fetch_latest(kind, &language)?;
        if !info.newer {
            return Err("当前已是最新版本".into());
        }
        let opened = || -> Result<InstallOutcome, String> {
            crate::shell::open_http_default(&info.release_url)?;
            Ok(InstallOutcome { action: "opened".into(), path: None })
        };
        let (Some(name), Some(url)) = (info.asset_name.clone(), info.asset_url.clone()) else {
            return opened();
        };
        let Some(name) = safe_name(&name) else {
            return opened();
        };
        let dir: PathBuf = std::env::temp_dir().join("DeskTidy-update");
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建临时目录：{e}"))?;
        let dest = dir.join(&name);
        download(&url, &dest)?;
        launch_installer(&dest, &language)?;
        log::info!("已启动更新安装程序 {}", dest.display());
        Ok(InstallOutcome { action: "started".into(), path: Some(dest.to_string_lossy().to_string()) })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("v1.0.8", "1.0.7"));
        assert!(is_newer("v1.0.10", "1.0.9"));
        assert!(is_newer("v1.1", "1.0.9"));
        assert!(!is_newer("v1.0.7", "1.0.7"));
        assert!(!is_newer("v1.0.7", "1.0.8"));
        assert!(!is_newer("v1.0.8-beta", "1.0.7"));
        assert!(!is_newer("latest", "1.0.7"));
    }

    #[test]
    fn maps_app_language_for_installer() {
        for code in APP_LANGUAGES {
            assert_eq!(installer_language_code(code), Some(code));
        }
        assert_eq!(installer_language_code("zh"), Some("zh-CN"));
        assert_eq!(installer_language_code("zh-Hant"), Some("zh-TW"));
        assert_eq!(installer_language_code("en-US"), Some("en"));
        assert_eq!(installer_language_code("pt_BR"), Some("pt"));
        assert_eq!(installer_language_code(""), None);
        assert_eq!(installer_language_code("xx"), None);
    }
}
