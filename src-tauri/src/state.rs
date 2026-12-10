use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::model::{AppData, SettingsFile, WindowFile};
use crate::paths::Paths;
use crate::store::Notice;

#[derive(Clone)]
pub enum HotAction {
    TogglePanel,
    OpenSearch,
    Launch(String),
}

pub struct EdgeRun {
    pub stop: Arc<AtomicBool>,
    pub owned: Arc<AtomicBool>,
    pub thread: Option<JoinHandle<()>>,
}

pub struct HookRun {
    pub stop: Arc<AtomicBool>,
    pub thread: Option<JoinHandle<()>>,
}

pub struct DeskState {
    pub paths: Paths,
    pub gate: Mutex<()>,
    pub data: Mutex<Option<AppData>>,
    pub settings: Mutex<Option<SettingsFile>>,
    pub window_file: Mutex<Option<WindowFile>>,
    pub notices: Mutex<Vec<Notice>>,
    pub data_locked: AtomicBool,
    pub settings_locked: AtomicBool,
    pub window_locked: AtomicBool,
    pub blur_suspend: AtomicBool,
    /// 程序化改尺寸/位置时挂起，避免皮肤坞等临时几何写进 window.json
    pub geom_suspend: AtomicBool,
    pub panel_pinned: AtomicBool,
    pub hotkeys: Mutex<HashMap<String, HotAction>>,
    /// 插件 Shortcut::id → 动作，避免字符串格式不一致导致呼出失灵
    pub hotkey_ids: Mutex<HashMap<u32, HotAction>>,
    pub warnings: Mutex<Vec<String>>,
    pub edge: Mutex<Option<EdgeRun>>,
    pub hook: Mutex<Option<HookRun>>,
    pub system_dark: AtomicBool,
    pub animations: AtomicBool,
    pub mica: AtomicBool,
    pub transparency: AtomicBool,
    pub hide_gen: AtomicU64,
    pub app_cache: Mutex<Option<(std::time::Instant, Vec<crate::shell::AppEntry>)>>,
    /// 本次运行内手动关掉悬浮球；不写入设置，下次启动仍按设置显示。
    pub floater_session_hidden: AtomicBool,
}

impl DeskState {
    pub fn settings_or_default(&self) -> SettingsFile {
        self.settings.lock().unwrap().clone().unwrap_or_default()
    }

    pub fn data_ref_clone(&self) -> Option<AppData> {
        self.data.lock().unwrap().clone()
    }

    pub fn window_or_default(&self) -> WindowFile {
        self.window_file.lock().unwrap().clone().unwrap_or_default()
    }
}
