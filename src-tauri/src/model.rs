use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;
pub const FORMAT_VERSION: u32 = 1;

fn empty_string() -> String {
    String::new()
}
fn default_true() -> bool {
    true
}
fn default_floater() -> Toggle {
    Toggle { enabled: true }
}
fn default_language() -> String {
    "zh-CN".into()
}
fn default_program_name() -> String {
    "Tidy".into()
}
fn default_launch_on() -> String {
    "singleClick".into()
}
fn default_hotkey() -> String {
    "Alt+Space".into()
}
fn default_wheel_mode() -> String {
    "off".into()
}

fn default_search_hotkey() -> String {
    "Ctrl+F".into()
}
fn default_edge() -> String {
    "right".into()
}
fn default_monitor() -> String {
    "primary".into()
}
fn default_delay() -> u32 {
    200
}
fn default_position_mode() -> String {
    "center".into()
}
fn default_cursor_anchor() -> String {
    "center".into()
}
fn default_page_nav() -> String {
    "top".into()
}
fn default_skin() -> String {
    "system-auto".into()
}
fn default_theme() -> String {
    "system".into()
}
fn default_accent() -> String {
    // 跟随系统默认：浅色雾蓝强调色
    "#3A7A9C".into()
}
fn default_accent_light() -> Option<String> {
    Some("#3A7A9C".into())
}
fn default_accent_dark() -> Option<String> {
    Some("#6E7CFF".into())
}
fn default_material() -> String {
    "acrylic".into()
}
fn default_bg_mode() -> String {
    "solid".into()
}
fn default_font_family() -> String {
    "system".into()
}
fn default_ui_style() -> String {
    "rounded".into()
}
fn default_font_size() -> u32 {
    12
}
fn default_opacity() -> f64 {
    0.9
}
fn default_icon_size() -> String {
    "medium".into()
}
fn default_icon_px() -> u32 {
    48
}
fn default_icon_gap() -> String {
    "medium".into()
}
fn default_icon_gap_px() -> u32 {
    14
}
fn default_item_name_lines() -> String {
    "multi".into()
}
fn default_texture() -> String {
    "default".into()
}
fn default_width() -> f64 {
    720.0
}
fn default_height() -> f64 {
    520.0
}
fn default_engines() -> Vec<SearchEngine> {
    SettingsFile::default().search.engines
}
fn default_search_browser() -> String {
    "system".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppData {
    pub schema_version: u32,
    #[serde(default)]
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// 若设置：每次打开该面板时，按此路径顶层内容同步项目（不递归）
    #[serde(default)]
    pub folder_sync_path: Option<String>,
    /// 图标自动密铺；新建面板默认开启（旧数据缺省为 false）
    #[serde(default)]
    pub auto_arrange: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub categories: Vec<Category>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
    /// 页面内的「无分类」隐式分组：不显示标题，只用来承接没有分类时直接拖入的项目。
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub pos_x: Option<f64>,
    #[serde(default)]
    pub pos_y: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub source_path: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default = "empty_string")]
    pub args: String,
    #[serde(default = "empty_string")]
    pub working_dir: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub aumid: Option<String>,
    #[serde(default)]
    pub action_id: Option<String>,
    #[serde(default)]
    pub icon_key: Option<String>,
    /// 用户指定的图标文件。有值时优先用它，不再从目标路径提取。
    #[serde(default)]
    pub custom_icon: Option<String>,
    /// 快捷方式（.lnk）自带的图标位置，格式“路径,序号”（序号取不到时回退到第一个图标）。
    /// 添加时就记下来，之后原 .lnk 被删掉也不影响取图标。
    #[serde(default)]
    pub icon_hint: Option<String>,
    #[serde(default)]
    pub hotkey: Option<String>,
    #[serde(default)]
    pub run_as_admin: bool,
    #[serde(default)]
    pub launch_count: u64,
    #[serde(default)]
    pub last_launched_at: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub grid_col: Option<u32>,
    #[serde(default)]
    pub grid_row: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SettingsFile {
    pub schema_version: u32,
    #[serde(default)]
    pub general: GeneralSettings,
    #[serde(default)]
    pub invoke: InvokeSettings,
    #[serde(default)]
    pub panel: PanelSettings,
    #[serde(default)]
    pub appearance: AppearanceSettings,
    #[serde(default)]
    pub search: SearchSettings,
    #[serde(default)]
    pub desktop: DesktopSettings,
    #[serde(default)]
    pub folder_mirror: FolderMirrorSettings,
    #[serde(default)]
    pub ui: UiSettings,
    #[serde(default)]
    pub custom_skins: Vec<CustomSkin>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeneralSettings {
    /// 面板左上角显示的程序名称，默认 Tidy
    #[serde(default = "default_program_name")]
    pub program_name: String,
    #[serde(default)]
    pub autostart: bool,
    /// 资源管理器右键菜单「添加到 Tidy」
    #[serde(default)]
    pub explorer_menu: bool,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_launch_on")]
    pub launch_on: String,
    #[serde(default = "default_true")]
    pub hide_panel_after_launch: bool,
    #[serde(default = "default_true")]
    pub hide_panel_on_blur: bool,
    /// 面板内打开搜索栏，默认 Ctrl+F
    #[serde(default = "default_search_hotkey")]
    pub search_hotkey: String,
    /// 滚轮：off 无操作 / panel 切换面板 / icon 循环选中图标
    #[serde(default = "default_wheel_mode")]
    pub wheel_mode: String,
    /// 兼容旧版开关；与 wheel_mode == icon 同步
    #[serde(default)]
    pub wheel_select: bool,
    /// 自动更新：检查 GitHub 最新发布，有新版本时在面板右上角提醒
    #[serde(default = "default_true")]
    pub auto_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InvokeSettings {
    #[serde(default = "default_hotkey")]
    pub toggle_panel_hotkey: String,
    #[serde(default = "default_true")]
    pub tray_click_toggle: bool,
    #[serde(default)]
    pub edge_dock: EdgeDockSettings,
    #[serde(default)]
    pub middle_click: MiddleClickSettings,
    /// 首次安装默认开启悬浮球（小黑猫）
    #[serde(default = "default_floater")]
    pub floater: Toggle,
}

/// 鼠标中键：off 无操作 / parentFolder 打开父文件夹（只在面板窗口内响应，不用全局钩子）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MiddleClickSettings {
    /// off | parentFolder（旧值 panel 读取时迁移为 off）
    #[serde(default = "default_middle_mode")]
    pub mode: String,
    /// 兼容旧版开关；与 mode 同步（mode != off 即为 true）
    #[serde(default)]
    pub enabled: bool,
}

fn default_middle_mode() -> String {
    "off".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EdgeDockSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_edge")]
    pub edge: String,
    #[serde(default = "default_monitor")]
    pub monitor: String,
    #[serde(default = "default_delay")]
    pub hover_delay_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Toggle {
    #[serde(default)]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PanelSettings {
    /// 兼容旧配置；加载时拆到 mouse / hotkey
    #[serde(default = "default_position_mode")]
    pub position_mode: String,
    /// 鼠标呼出（中键 / 悬浮球 / 托盘）：center | remember
    #[serde(default = "default_position_mode")]
    pub mouse_position_mode: String,
    /// 快捷键呼出：center | remember | cursor
    #[serde(default = "default_position_mode")]
    pub hotkey_position_mode: String,
    /// 快捷键选「鼠标附近」时的锚点：center | topRow | categoryBar（旧值 topRight 视为 topRow）
    #[serde(default = "default_cursor_anchor")]
    pub cursor_anchor: String,
    #[serde(default = "default_page_nav")]
    pub page_nav: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettings {
    #[serde(default = "default_skin")]
    pub skin_id: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_accent")]
    pub accent_color: String,
    #[serde(default = "default_accent_light")]
    pub accent_color_light: Option<String>,
    #[serde(default = "default_accent_dark")]
    pub accent_color_dark: Option<String>,
    #[serde(default = "default_material")]
    pub material: String,
    /// 面板质感：video / lens / frosted，与透明度一样独立叠加
    #[serde(default = "default_texture")]
    pub texture: String,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default = "default_icon_size")]
    pub icon_size: String,
    /// 仅 icon_size == "custom" 时使用，范围 24..=96
    #[serde(default = "default_icon_px")]
    pub icon_px: u32,
    #[serde(default = "default_icon_gap")]
    pub icon_gap: String,
    /// 仅 icon_gap == "custom" 时使用，范围 2..=40
    #[serde(default = "default_icon_gap_px")]
    pub icon_gap_px: u32,
    #[serde(default = "default_true")]
    pub show_item_name: bool,
    /// 图标名称行数：single=单行（悬停时标题栏显示全名）；multi=多行（现状）
    #[serde(default = "default_item_name_lines")]
    pub item_name_lines: String,
    #[serde(default = "default_true")]
    pub animations: bool,
    #[serde(default)]
    pub custom_skin_id: Option<String>,
    #[serde(default = "default_bg_mode")]
    pub bg_mode: String,
    #[serde(default)]
    pub bg_color: Option<String>,
    #[serde(default)]
    pub bg_image: Option<String>,
    /// 液态玻璃叠加纯色（#RRGGBB）；None 表示不着色
    #[serde(default)]
    pub glass_tint: Option<String>,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    /// 界面风格：rounded / tile / flat
    #[serde(default = "default_ui_style")]
    pub ui_style: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchSettings {
    #[serde(default = "default_true")]
    pub pinyin: bool,
    /// 全局呼出搜索快捷键（留空不启用）
    #[serde(default)]
    pub hotkey: String,
    /// 搜索引擎打开所用浏览器：system / chrome / edge / firefox …
    #[serde(default = "default_search_browser")]
    pub browser: String,
    #[serde(default = "default_engines")]
    pub engines: Vec<SearchEngine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchEngine {
    pub prefix: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopSettings {
    #[serde(default)]
    pub hide_icons: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderMirrorSettings {
    #[serde(default)]
    pub show_hidden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiSettings {
    #[serde(default)]
    pub onboarding_done: bool,
    #[serde(default)]
    pub last_backup_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomSkin {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tokens: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    pub background_file: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindowFile {
    pub schema_version: u32,
    #[serde(default)]
    pub panel: PanelWindow,
    #[serde(default)]
    pub floater: FloaterWindow,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PanelWindow {
    #[serde(default = "default_width")]
    pub width: f64,
    #[serde(default = "default_height")]
    pub height: f64,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FloaterWindow {
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportManifest {
    pub app: String,
    pub format_version: u32,
    pub exported_at: String,
    pub data_schema_version: u32,
    pub settings_schema_version: u32,
    pub window_schema_version: u32,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            program_name: default_program_name(),
            autostart: false,
            explorer_menu: false,
            language: default_language(),
            launch_on: default_launch_on(),
            hide_panel_after_launch: true,
            hide_panel_on_blur: true,
            search_hotkey: default_search_hotkey(),
            wheel_mode: default_wheel_mode(),
            wheel_select: false,
            auto_update: true,
        }
    }
}
impl Default for EdgeDockSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            edge: default_edge(),
            monitor: default_monitor(),
            hover_delay_ms: default_delay(),
        }
    }
}
impl Default for Toggle {
    fn default() -> Self {
        Self { enabled: false }
    }
}
impl Default for InvokeSettings {
    fn default() -> Self {
        Self {
            toggle_panel_hotkey: default_hotkey(),
            tray_click_toggle: true,
            edge_dock: EdgeDockSettings::default(),
            middle_click: MiddleClickSettings::default(),
            floater: default_floater(),
        }
    }
}
impl Default for MiddleClickSettings {
    fn default() -> Self {
        Self {
            mode: default_middle_mode(),
            enabled: false,
        }
    }
}
impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            position_mode: default_position_mode(),
            mouse_position_mode: default_position_mode(),
            hotkey_position_mode: default_position_mode(),
            cursor_anchor: default_cursor_anchor(),
            page_nav: default_page_nav(),
        }
    }
}
impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            skin_id: default_skin(),
            theme: default_theme(),
            accent_color: default_accent(),
            accent_color_light: default_accent_light(),
            accent_color_dark: default_accent_dark(),
            material: default_material(),
            texture: default_texture(),
            opacity: default_opacity(),
            icon_size: default_icon_size(),
            icon_px: default_icon_px(),
            icon_gap: default_icon_gap(),
            icon_gap_px: default_icon_gap_px(),
            show_item_name: true,
            item_name_lines: default_item_name_lines(),
            animations: true,
            custom_skin_id: None,
            bg_mode: default_bg_mode(),
            bg_color: None,
            bg_image: None,
            glass_tint: None,
            font_family: default_font_family(),
            font_size: default_font_size(),
            ui_style: default_ui_style(),
        }
    }
}
impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            pinyin: true,
            hotkey: String::new(),
            browser: default_search_browser(),
            engines: vec![
                SearchEngine {
                    prefix: ":b".into(),
                    name: "百度".into(),
                    url: "https://www.baidu.com/s?wd={q}".into(),
                },
                SearchEngine {
                    prefix: ":g".into(),
                    name: "Google".into(),
                    url: "https://www.google.com/search?q={q}".into(),
                },
            ],
        }
    }
}
impl Default for DesktopSettings {
    fn default() -> Self {
        Self { hide_icons: false }
    }
}
impl Default for FolderMirrorSettings {
    fn default() -> Self {
        Self { show_hidden: false }
    }
}
impl Default for UiSettings {
    fn default() -> Self {
        Self {
            onboarding_done: false,
            last_backup_at: None,
        }
    }
}
impl Default for SettingsFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            general: GeneralSettings::default(),
            invoke: InvokeSettings::default(),
            panel: PanelSettings::default(),
            appearance: AppearanceSettings::default(),
            search: SearchSettings::default(),
            desktop: DesktopSettings::default(),
            folder_mirror: FolderMirrorSettings::default(),
            ui: UiSettings::default(),
            custom_skins: Vec::new(),
        }
    }
}
impl Default for PanelWindow {
    fn default() -> Self {
        Self {
            width: default_width(),
            height: default_height(),
            x: None,
            y: None,
        }
    }
}
impl Default for FloaterWindow {
    fn default() -> Self {
        Self { x: None, y: None }
    }
}
impl Default for WindowFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            panel: PanelWindow::default(),
            floater: FloaterWindow::default(),
        }
    }
}

impl AppData {
    pub fn fresh() -> Self {
        let now = crate::util::now_iso();
        let presets: &[(&str, &str)] = &[
            ("this_pc", "此电脑"),
            ("control_panel", "所有控制面板项"),
            ("powershell", "Windows PowerShell"),
            ("cmd", "命令提示符"),
            ("regedit", "注册表编辑器"),
            ("notepad", "记事本"),
            ("calc", "计算器"),
            ("mspaint", "画图"),
            ("snipping", "截图工具"),
            ("win_settings", "设置"),
            ("lock", "锁定"),
            ("shutdown", "关机"),
        ];
        let items = presets
            .iter()
            .enumerate()
            .map(|(idx, (action_id, label))| Item {
                id: crate::util::nid("i_"),
                kind: "system_action".into(),
                name: (*label).into(),
                source_path: None,
                target: None,
                args: String::new(),
                working_dir: String::new(),
                url: None,
                aumid: None,
                action_id: Some((*action_id).into()),
                icon_key: None,
                custom_icon: None,
                icon_hint: None,
                hotkey: None,
                run_as_admin: false,
                launch_count: 0,
                last_launched_at: None,
                created_at: now.clone(),
                updated_at: now.clone(),
                grid_col: Some((idx % 6) as u32),
                grid_row: Some((idx / 6) as u32),
            })
            .collect();
        Self {
            schema_version: SCHEMA_VERSION,
            pages: vec![Page {
                id: crate::util::nid("p_"),
                name: "常用".into(),
                icon: None,
                folder_sync_path: None,
                auto_arrange: true,
                created_at: now.clone(),
                updated_at: now.clone(),
                categories: vec![Category {
                    id: crate::util::nid("c_"),
                    name: "未分类".into(),
                    collapsed: false,
                    hidden: true,
                    created_at: now.clone(),
                    updated_at: now,
                    items,
                    pos_x: None,
                    pos_y: None,
                }],
            }],
        }
    }
}

pub fn builtin_skin_ids() -> &'static [&'static str] {
    &[
        "system-auto",
        "light",
        "dark",
        "mist-blue",
        "midnight",
        "amber",
        "agate",
        "jade",
        "custom",
    ]
}

pub fn action_ids() -> &'static [&'static str] {
    &[
        "this_pc",
        "control_panel",
        "powershell",
        "cmd",
        "regedit",
        "notepad",
        "calc",
        "mspaint",
        "snipping",
        "win_settings",
        "lock",
        "sleep",
        "hibernate",
        "shutdown",
        "restart",
        "empty_recycle_bin",
        "task_manager",
    ]
}

pub fn action_needs_confirm(id: &str) -> bool {
    matches!(id, "shutdown" | "restart" | "empty_recycle_bin")
}

pub fn action_label(id: &str) -> &'static str {
    match id {
        "this_pc" => "此电脑",
        "control_panel" => "所有控制面板项",
        "powershell" => "Windows PowerShell",
        "cmd" => "命令提示符",
        "regedit" => "注册表编辑器",
        "notepad" => "记事本",
        "calc" => "计算器",
        "mspaint" => "画图",
        "snipping" => "截图工具",
        "win_settings" => "设置",
        "lock" => "锁定",
        "sleep" => "睡眠",
        "hibernate" => "休眠",
        "shutdown" => "关机",
        "restart" => "重启",
        "empty_recycle_bin" => "清空回收站",
        "task_manager" => "任务管理器",
        _ => "系统操作",
    }
}
