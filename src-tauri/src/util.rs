use std::path::Path;

pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

pub fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

pub fn day_key() -> String {
    chrono::Local::now().format("%Y%m%d").to_string()
}

pub fn nid(prefix: &str) -> String {
    format!("{prefix}{}", ulid::Ulid::new())
}

pub fn to_pretty(value: &impl serde::Serialize) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| format!("无法序列化 JSON：{e}"))?;
    if !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    Ok(bytes)
}

pub fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("无法读取 {}：{e}", path.display()))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err("JSON 不应包含 BOM".into());
    }
    String::from_utf8(bytes).map_err(|_| "文件不是 UTF-8 文本".into())
}

/// Canonical form: Ctrl+Alt+Shift+Win+Key. Empty input becomes an error.
pub fn canonical_hotkey(input: &str) -> Result<String, String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err("请按下快捷键".into());
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut key: Option<String> = None;
    for part in raw.split('+') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" | "opt" => alt = true,
            "shift" => shift = true,
            "super" | "meta" | "win" | "cmd" | "command" | "windows" => win = true,
            other => {
                if key.is_some() {
                    return Err("快捷键只能包含一个主键".into());
                }
                key = Some(display_key(other)?);
            }
        }
    }
    let mod_count = (ctrl as u8) + (alt as u8) + (shift as u8) + (win as u8);
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    if win {
        parts.push("Win");
    }
    if let Some(key) = key {
        let bare_ok = key.starts_with('F') && key[1..].parse::<u32>().ok().filter(|n| (1..=24).contains(n)).is_some();
        if mod_count == 0 && !bare_ok {
            return Err("请至少包含 Ctrl、Alt、Shift 或 Win".into());
        }
        parts.push(key.as_str());
        return Ok(parts.join("+"));
    }
    if mod_count < 2 {
        return Err("快捷键需要包含主键，或至少两个功能键组合（如 Ctrl+Alt）".into());
    }
    Ok(parts.join("+"))
}

/// 纯修饰键组合（如 Ctrl+Alt、Ctrl+Shift）返回位掩码：Ctrl=1, Alt=2, Shift=4, Win=8；带主键的返回 None。
pub fn modifier_only_mask(canonical: &str) -> Option<u8> {
    let mut mask = 0u8;
    let mut count = 0u8;
    for part in canonical.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match part {
            "Ctrl" => { mask |= 1; count += 1; }
            "Alt" => { mask |= 2; count += 1; }
            "Shift" => { mask |= 4; count += 1; }
            "Win" => { mask |= 8; count += 1; }
            _ => return None,
        }
    }
    if count >= 2 { Some(mask) } else { None }
}

fn display_key(k: &str) -> Result<String, String> {
    let lower = k.to_ascii_lowercase();
    // 插件 into_string 常见 KeyA / Digit1 / Numpad0
    if let Some(rest) = lower.strip_prefix("key") {
        if rest.chars().count() == 1 {
            let ch = rest.chars().next().unwrap();
            if ch.is_ascii_alphabetic() {
                return Ok(ch.to_ascii_uppercase().to_string());
            }
        }
    }
    if let Some(rest) = lower.strip_prefix("digit") {
        if rest.len() == 1 && rest.chars().next().unwrap().is_ascii_digit() {
            return Ok(rest.to_string());
        }
    }
    if lower == "fn" || lower == "fnlock" || lower == "function" {
        return Err("笔记本 Fn 是硬件层按键，无法设为全局快捷键，请改用 Ctrl / Alt / Shift / Win".into());
    }
    let shown = match lower.as_str() {
        "space" | "spacebar" => "Space".to_string(),
        "esc" | "escape" => return Err("不能把 Esc 设为全局快捷键".into()),
        "enter" | "return" => "Enter".into(),
        "tab" => "Tab".into(),
        "up" | "arrowup" => "Up".into(),
        "down" | "arrowdown" => "Down".into(),
        "left" | "arrowleft" => "Left".into(),
        "right" | "arrowright" => "Right".into(),
        "delete" | "del" => "Delete".into(),
        "backspace" => "Backspace".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        "insert" => "Insert".into(),
        "numpadadd" | "numpad_add" => "NumpadAdd".into(),
        "numpadsubtract" | "numpad_subtract" => "NumpadSubtract".into(),
        "numpadmultiply" | "numpad_multiply" => "NumpadMultiply".into(),
        "numpaddivide" | "numpad_divide" => "NumpadDivide".into(),
        "numpaddecimal" | "numpad_decimal" => "NumpadDecimal".into(),
        other if other.starts_with("numpad") && other.len() == 7 => {
            let d = &other[6..];
            if d.chars().all(|c| c.is_ascii_digit()) {
                return Ok(d.to_string());
            }
            return Err(format!("不支持的按键：{k}"));
        }
        other if other.chars().count() == 1 => {
            let ch = other.chars().next().unwrap();
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_uppercase().to_string()
            } else {
                return Err(format!("不支持的按键：{k}"));
            }
        }
        other => {
            if let Some(rest) = other.strip_prefix('f') {
                if let Ok(n) = rest.parse::<u32>() {
                    if (1..=24).contains(&n) {
                        return Ok(format!("F{n}"));
                    }
                }
            }
            return Err(format!("不支持的按键：{k}"));
        }
    };
    Ok(shown)
}

pub fn accelerator(canonical: &str) -> String {
    canonical
        .split('+')
        .map(|p| match p {
            "Ctrl" => "ctrl".to_string(),
            "Alt" => "alt".to_string(),
            "Shift" => "shift".to_string(),
            "Super" | "Win" => "super".to_string(),
            "Space" => "space".to_string(),
            "Enter" => "enter".to_string(),
            "Tab" => "tab".to_string(),
            "Up" => "up".to_string(),
            "Down" => "down".to_string(),
            "Left" => "left".to_string(),
            "Right" => "right".to_string(),
            "Delete" => "delete".to_string(),
            "Backspace" => "backspace".to_string(),
            "PageUp" => "pageup".to_string(),
            "PageDown" => "pagedown".to_string(),
            "NumpadAdd" => "numpadadd".to_string(),
            "NumpadSubtract" => "numpadsubtract".to_string(),
            "NumpadMultiply" => "numpadmultiply".to_string(),
            "NumpadDivide" => "numpaddivide".to_string(),
            "NumpadDecimal" => "numpaddecimal".to_string(),
            other => other.to_ascii_lowercase(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn normalize_optional_hotkey(value: &Option<String>) -> Result<Option<String>, String> {
    match value {
        None => Ok(None),
        Some(s) if s.trim().is_empty() => Ok(None),
        Some(s) => Ok(Some(canonical_hotkey(s)?)),
    }
}

pub fn validate_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    let len = trimmed.chars().count();
    if len < 1 || len > 64 {
        return Err("名称去掉首尾空白后需要 1 到 64 个字符".into());
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_order_and_case() {
        assert_eq!(canonical_hotkey("shift+ctrl+d").unwrap(), "Ctrl+Shift+D");
        assert_eq!(canonical_hotkey("Alt+Space").unwrap(), "Alt+Space");
        assert!(canonical_hotkey("d").is_err());
        assert_eq!(canonical_hotkey("F12").unwrap(), "F12");
        assert_eq!(canonical_hotkey("control+alt+KeyP").unwrap(), "Ctrl+Alt+P");
        assert_eq!(canonical_hotkey("Ctrl+Alt+Shift+Super+K").unwrap(), "Ctrl+Alt+Shift+Win+K");
        assert!(canonical_hotkey("Fn+F1").is_err());
    }
}
