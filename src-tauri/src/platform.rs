use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{DeskState, HookRun};

static HOOK_FLAG: AtomicIsize = AtomicIsize::new(0);
static HOOK_TX: Mutex<Option<mpsc::Sender<(i32, i32)>>> = Mutex::new(None);
/// 主面板窗口句柄，供鼠标钩子线程直接判断面板是否显示（不经过主线程）。
static PANEL_HWND: AtomicIsize = AtomicIsize::new(0);
/// 当前中键模式：0 无操作 / 1 呼出面板 / 2 打开父文件夹
static MIDDLE_MODE: AtomicU32 = AtomicU32::new(0);

pub fn set_panel_hwnd(hwnd: isize) {
    PANEL_HWND.store(hwnd, Ordering::SeqCst);
}

/// 「打开父文件夹」只在面板显示时接管中键；面板隐藏时把中键原样交还系统，不影响其他程序。
/// 「呼出面板」本身用于呼出隐藏的面板，不受此限制。
#[cfg(windows)]
fn swallow_middle_click() -> bool {
    if MIDDLE_MODE.load(Ordering::SeqCst) != 2 {
        return true;
    }
    let hwnd = PANEL_HWND.load(Ordering::SeqCst);
    if hwnd == 0 {
        return true;
    }
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    unsafe { IsWindowVisible(HWND(hwnd as *mut std::ffi::c_void)).as_bool() }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub build: u32,
    pub mica: bool,
    pub acrylic: bool,
    pub animations: bool,
    pub transparency: bool,
    pub dark: bool,
}

pub fn system_info() -> SystemInfo {
    let version = windows_version::OsVersion::current();
    let build = version.build;
    SystemInfo {
        build,
        mica: build >= 22000,
        acrylic: build >= 17763,
        animations: animations_enabled(),
        transparency: transparency_enabled(),
        dark: apps_use_dark(),
    }
}

pub fn apps_use_dark() -> bool {
    read_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .map(|v| v == 0)
    .unwrap_or(false)
}

pub fn transparency_enabled() -> bool {
    read_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "EnableTransparency",
    )
    .map(|v| v != 0)
    .unwrap_or(true)
}

pub fn animations_enabled() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
        let mut enabled: i32 = 1;
        if SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut i32 as *mut _),
            Default::default(),
        )
        .is_ok()
        {
            return enabled != 0;
        }
    }
    true
}

fn read_dword(subkey: &str, name: &str) -> Option<u32> {
    #[cfg(windows)]
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let sub = wide(subkey);
        let val = wide(name);
        let mut data = 0u32;
        let mut size = 4u32;
        if RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut _),
            Some(&mut size),
        )
        .is_ok()
        {
            return Some(data);
        }
    }
    #[cfg(not(windows))]
    let _ = (subkey, name);
    None
}

pub fn run_action(id: &str) -> Result<(), String> {
    let spawn = |exe: &str, args: &[&str]| {
        std::process::Command::new(exe)
            .args(args)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("无法启动 {exe}：{e}"))
    };
    match id {
        "this_pc" => spawn("explorer.exe", &["shell:MyComputerFolder"]),
        "control_panel" => spawn("control.exe", &[]),
        "powershell" => spawn("powershell.exe", &[]),
        "cmd" => spawn("cmd.exe", &[]),
        "regedit" => spawn("regedit.exe", &[]),
        "notepad" => spawn("notepad.exe", &[]),
        "calc" => spawn("calc.exe", &[]),
        "mspaint" => spawn("mspaint.exe", &[]),
        "snipping" => spawn("cmd.exe", &["/C", "start", "", "ms-screenclip:"]),
        "win_settings" => spawn("cmd.exe", &["/C", "start", "", "ms-settings:"]),
        "lock" => lock_workstation(),
        "sleep" => suspend(false),
        "hibernate" => suspend(true),
        "shutdown" => exit_windows(false),
        "restart" => exit_windows(true),
        "empty_recycle_bin" => empty_recycle(),
        "task_manager" => spawn("taskmgr.exe", &[]),
        _ => Err("未知的系统操作".into()),
    }
}

#[cfg(windows)]
fn lock_workstation() -> Result<(), String> {
    use windows::Win32::System::Shutdown::LockWorkStation;
    unsafe { LockWorkStation().map_err(|e| format!("无法锁屏：{e}")) }
}

#[cfg(windows)]
fn suspend(hibernate: bool) -> Result<(), String> {
    use windows::Win32::System::Power::SetSuspendState;
    unsafe {
        if SetSuspendState(hibernate, false, false) {
            Ok(())
        } else {
            Err(if hibernate { "无法休眠" } else { "无法睡眠" }.into())
        }
    }
}

#[cfg(windows)]
fn empty_recycle() -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI};
    unsafe {
        SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI)
            .map_err(|e| format!("无法清空回收站：{e}"))
    }
}

#[cfg(windows)]
fn exit_windows(restart: bool) -> Result<(), String> {
    use windows::Win32::System::Shutdown::{ExitWindowsEx, EWX_REBOOT, EWX_SHUTDOWN, SHUTDOWN_REASON};
    enable_shutdown_privilege()?;
    let flags = if restart { EWX_REBOOT } else { EWX_SHUTDOWN };
    unsafe { ExitWindowsEx(flags, SHUTDOWN_REASON(0)).map_err(|e| format!("系统拒绝了这个操作：{e}")) }
}

#[cfg(windows)]
fn enable_shutdown_privilege() -> Result<(), String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)
            .map_err(|e| format!("无法调整关机权限：{e}"))?;
        let mut luid = windows::Win32::Foundation::LUID::default();
        LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid).map_err(|e| e.to_string())?;
        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        AdjustTokenPrivileges(token, false, Some(&tp as *const _), 0, None, None).map_err(|e| e.to_string())?;
        let _ = windows::Win32::Foundation::CloseHandle(token);
        Ok(())
    }
}

#[cfg(not(windows))]
fn lock_workstation() -> Result<(), String> {
    Err("仅支持 Windows".into())
}
#[cfg(not(windows))]
fn suspend(_: bool) -> Result<(), String> {
    Err("仅支持 Windows".into())
}
#[cfg(not(windows))]
fn empty_recycle() -> Result<(), String> {
    Err("仅支持 Windows".into())
}
#[cfg(not(windows))]
fn exit_windows(_: bool) -> Result<(), String> {
    Err("仅支持 Windows".into())
}

pub fn desktop_is_hidden() -> Result<bool, String> {
    let list = find_desktop_list().ok_or("未能控制桌面图标")?;
    unsafe {
        Ok(!windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(list).as_bool())
    }
}

pub fn set_desktop_hidden(paths: &crate::paths::Paths, hidden: bool) -> Result<String, String> {
    let currently = desktop_is_hidden()?;
    if hidden == currently {
        if hidden {
            fs::write(paths.desktop_lock(), "hidden").map_err(|e| e.to_string())?;
            return Ok("桌面图标已经隐藏".into());
        }
        let _ = fs::remove_file(paths.desktop_lock());
        return Ok("当前已是显示状态".into());
    }
    toggle_desktop()?;
    let after = desktop_is_hidden().unwrap_or(!hidden);
    if after != hidden {
        return Err("未能控制桌面图标".into());
    }
    if hidden {
        fs::write(paths.desktop_lock(), "hidden").map_err(|e| e.to_string())?;
        Ok("已隐藏桌面图标，文件仍在桌面文件夹中".into())
    } else {
        let _ = fs::remove_file(paths.desktop_lock());
        Ok("已恢复桌面图标".into())
    }
}

pub fn restore_locked_desktop(paths: &crate::paths::Paths) -> Result<String, String> {
    if !paths.desktop_lock().exists() {
        return Ok("没有需要恢复的会话".into());
    }
    let result = if desktop_is_hidden().unwrap_or(false) {
        toggle_desktop()?;
        "已自动恢复上次隐藏的桌面图标".to_string()
    } else {
        "桌面图标已处于显示状态".to_string()
    };
    let _ = fs::remove_file(paths.desktop_lock());
    Ok(result)
}

fn toggle_desktop() -> Result<(), String> {
    let defview = find_def_view().ok_or("未能控制桌面图标")?;
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            defview,
            windows::Win32::UI::WindowsAndMessaging::WM_COMMAND,
            Some(windows::Win32::Foundation::WPARAM(0x7402)),
            Some(windows::Win32::Foundation::LPARAM(0)),
        );
    }
    Ok(())
}

#[cfg(windows)]
fn find_def_view() -> Option<windows::Win32::Foundation::HWND> {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SendMessageW};
    unsafe {
        let progman = FindWindowW(w!("Progman"), windows::core::PCWSTR::null()).ok()?;
        SendMessageW(progman, 0x052C, Some(windows::Win32::Foundation::WPARAM(0)), Some(LPARAM(0)));
        if let Some(def) = child(progman, "SHELLDLL_DefView") {
            return Some(def);
        }
        static FOUND: AtomicIsize = AtomicIsize::new(0);
        FOUND.store(0, Ordering::SeqCst);
        unsafe extern "system" fn enum_proc(hwnd: HWND, _: LPARAM) -> windows::core::BOOL {
            if let Some(def) = child(hwnd, "SHELLDLL_DefView") {
                FOUND.store(def.0 as isize, Ordering::SeqCst);
                return false.into();
            }
            true.into()
        }
        let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(Some(enum_proc), LPARAM(0));
        let value = FOUND.load(Ordering::SeqCst);
        if value == 0 {
            None
        } else {
            Some(HWND(value as *mut _))
        }
    }
}

#[cfg(windows)]
fn child(parent: windows::Win32::Foundation::HWND, class: &str) -> Option<windows::Win32::Foundation::HWND> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    let wide = wide(class);
    unsafe { FindWindowExW(Some(parent), None, PCWSTR(wide.as_ptr()), PCWSTR::null()).ok() }
}

#[cfg(windows)]
fn find_desktop_list() -> Option<windows::Win32::Foundation::HWND> {
    let def = find_def_view()?;
    child(def, "SysListView32").or(Some(def))
}

#[cfg(not(windows))]
fn find_def_view() -> Option<()> {
    None
}
#[cfg(not(windows))]
fn find_desktop_list() -> Option<()> {
    None
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub fn start_hook(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<DeskState>();
    stop_hook(app);
    let mode = app
        .state::<DeskState>()
        .settings_or_default()
        .invoke
        .middle_click
        .mode;
    MIDDLE_MODE.store(
        match mode.as_str() {
            "panel" => 1,
            "parentFolder" => 2,
            _ => 0,
        },
        Ordering::SeqCst,
    );
    let (tx, rx) = mpsc::channel();
    *HOOK_TX.lock().unwrap() = Some(tx);
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let app2 = app.clone();
    let thread = std::thread::spawn(move || hook_thread(app2, rx, stop2));
    state.hook.lock().unwrap().replace(HookRun { stop, thread: Some(thread) });
    log::info!("已安装鼠标中键钩子");
    Ok(())
}

pub fn stop_hook(app: &AppHandle) {
    let state = app.state::<DeskState>();
    let mut slot = state.hook.lock().unwrap();
    if let Some(mut run) = slot.take() {
        run.stop.store(true, Ordering::SeqCst);
        *HOOK_TX.lock().unwrap() = None;
        if let Some(handle) = hook_thread_id() {
            let _ = post_quit(handle);
        }
        // 不在主线程 join，避免阻塞 UI 消息循环
        let _ = run.thread.take();
        log::info!("已卸载鼠标中键钩子");
    }
}

fn hook_thread_id() -> Option<u32> {
    let value = HOOK_THREAD.load(Ordering::SeqCst);
    if value == 0 { None } else { Some(value) }
}

static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);

fn hook_thread(app: AppHandle, rx: mpsc::Receiver<(i32, i32)>, stop: Arc<AtomicBool>) {
    let (ready_tx, ready_rx) = mpsc::channel();
    let pump = std::thread::spawn(move || pump_hook(ready_tx));
    let _ = ready_rx.recv_timeout(Duration::from_secs(2));
    while !stop.load(Ordering::SeqCst) {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok((cx, cy)) => {
                let mode = app
                    .state::<crate::state::DeskState>()
                    .settings_or_default()
                    .invoke
                    .middle_click
                    .mode;
                match mode.as_str() {
                    "panel" => {
                        let _ = crate::winctl::toggle_panel(&app, "middle");
                    }
                    "parentFolder" => {
                        // 带上中键按下时的屏幕坐标，前端优先命中光标下的图标
                        let _ = app.emit(
                            "middle:parent-folder",
                            serde_json::json!({ "x": cx, "y": cy }),
                        );
                    }
                    _ => {}
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(tid) = hook_thread_id() {
        let _ = post_quit(tid);
    }
    let _ = pump.join();
    HOOK_THREAD.store(0, Ordering::SeqCst);
}

fn pump_hook(ready: mpsc::Sender<bool>) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
            HHOOK, MSG, WH_MOUSE_LL, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT,
        };
        let module = GetModuleHandleW(None)
            .ok()
            .map(|handle| windows::Win32::Foundation::HINSTANCE(handle.0));
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
        let Ok(hook) = hook else {
            let _ = ready.send(false);
            return;
        };
        HOOK_FLAG.store(hook.0 as isize, Ordering::SeqCst);
        HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        let _ = ready.send(true);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_QUIT {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(hook);
        HOOK_FLAG.store(0, Ordering::SeqCst);
        let _ = (LPARAM, LRESULT, WPARAM, HHOOK, WM_MBUTTONDOWN, WM_MBUTTONUP, CallNextHookEx);
    }
    #[cfg(not(windows))]
    {
        let _ = ready.send(false);
    }
}

#[cfg(windows)]
unsafe extern "system" fn mouse_proc(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, MSLLHOOKSTRUCT, WM_MBUTTONDOWN, WM_MBUTTONUP,
    };
    if code >= 0 && (wparam.0 == WM_MBUTTONDOWN as usize || wparam.0 == WM_MBUTTONUP as usize) {
        if !swallow_middle_click() {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        if wparam.0 == WM_MBUTTONDOWN as usize {
            let mut pt = (0i32, 0i32);
            if lparam.0 != 0 {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                pt = (info.pt.x, info.pt.y);
            }
            if let Ok(guard) = HOOK_TX.lock() {
                if let Some(tx) = guard.as_ref() {
                    let _ = tx.send(pt);
                }
            }
        }
        return windows::Win32::Foundation::LRESULT(1);
    }
    CallNextHookEx(None, code, wparam, lparam)
}

#[cfg(windows)]
fn post_quit(tid: u32) -> Result<(), String> {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
    unsafe { PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0)).map_err(|e| e.to_string()) }
}

#[cfg(not(windows))]
fn post_quit(_tid: u32) -> Result<(), String> {
    Ok(())
}

/// 把系统光标移到屏幕物理像素坐标。
pub fn cursor_move_to_screen(x: i32, y: i32) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;
        unsafe {
            SetCursorPos(x, y).map_err(|e| format!("无法移动光标：{e}"))?;
        }
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        Err("仅支持 Windows".into())
    }
}

pub fn _join_note(handle: JoinHandle<()>) {
    let _ = handle;
}

fn _path_note(path: &Path) {
    let _ = path;
}
