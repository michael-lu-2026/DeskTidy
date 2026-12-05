//! 采样面板窗外一圈像素的平均亮度，供液态玻璃切换字色。

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, GetWindowRect, SM_CXSCREEN, SM_CYSCREEN};

use crate::state::DeskState;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackdropLuma {
    pub dark: bool,
    pub luma: f64,
    pub samples: u32,
}

/// 在面板窗口外侧取若干点，避免采到半透明面板自身。
pub fn sample_panel_backdrop(app: &AppHandle) -> Result<BackdropLuma, String> {
    let Some(window) = app.get_webview_window("panel") else {
        return Err("面板窗口不存在".into());
    };
    let hwnd = HWND(
        window
            .hwnd()
            .map_err(|e| format!("无法获取面板句柄：{e}"))?
            .0,
    );
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect).map_err(|e| format!("GetWindowRect 失败：{e}"))?;
    }
    let left = rect.left;
    let top = rect.top;
    let right = rect.right;
    let bottom = rect.bottom;
    let w = (right - left).max(1);
    let h = (bottom - top).max(1);
    let pad = 12i32;

    let (sw, sh) = unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
        )
    };

    // 四边外侧 + 四角外侧 + 上下边四分点
    let raw = [
        (left + w / 2, top - pad),
        (left + w / 2, bottom + pad),
        (left - pad, top + h / 2),
        (right + pad, top + h / 2),
        (left - pad, top - pad),
        (right + pad, top - pad),
        (left - pad, bottom + pad),
        (right + pad, bottom + pad),
        (left + w / 4, top - pad),
        (left + (3 * w) / 4, top - pad),
        (left + w / 4, bottom + pad),
        (left + (3 * w) / 4, bottom + pad),
        (left - pad, top + h / 4),
        (left - pad, top + (3 * h) / 4),
        (right + pad, top + h / 4),
        (right + pad, top + (3 * h) / 4),
    ];

    let mut sum = 0.0f64;
    let mut n = 0u32;
    for (x, y) in raw {
        if x < 0 || y < 0 || x >= sw || y >= sh {
            continue;
        }
        if let Some((r, g, b)) = sample_screen_pixel(x, y) {
            sum += 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
            n += 1;
        }
    }

    if n == 0 {
        // 采样失败时回退系统深浅色
        let dark = app
            .state::<DeskState>()
            .system_dark
            .load(std::sync::atomic::Ordering::SeqCst);
        return Ok(BackdropLuma {
            dark,
            luma: if dark { 40.0 } else { 220.0 },
            samples: 0,
        });
    }

    let luma = sum / f64::from(n);
    // 偏亮桌面用深色字；阈值略抬高，避免浅灰壁纸仍判成「深」
    Ok(BackdropLuma {
        dark: luma < 155.0,
        luma,
        samples: n,
    })
}

fn sample_screen_pixel(x: i32, y: i32) -> Option<(u8, u8, u8)> {
    unsafe {
        let hdc = GetDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let color = GetPixel(hdc, x, y);
        let _ = ReleaseDC(None, hdc);
        // CLR_INVALID == 0xFFFFFFFF
        if color.0 == u32::MAX {
            return None;
        }
        let c = color.0;
        let r = (c & 0xFF) as u8;
        let g = ((c >> 8) & 0xFF) as u8;
        let b = ((c >> 16) & 0xFF) as u8;
        Some((r, g, b))
    }
}
