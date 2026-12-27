export type ItemType =
  | "app"
  | "shortcut"
  | "file"
  | "folder"
  | "url"
  | "store_app"
  | "folder_mirror"
  | "system_action";

export interface Item {
  id: string;
  type: ItemType;
  name: string;
  sourcePath: string | null;
  target: string | null;
  args: string;
  workingDir: string;
  url: string | null;
  aumid: string | null;
  actionId: string | null;
  iconKey: string | null;
  /** 用户指定的图标文件；空则按目标自动提取 */
  customIcon: string | null;
  /** 快捷方式自带的图标位置“路径,序号”，由后端使用 */
  iconHint?: string | null;
  hotkey: string | null;
  runAsAdmin: boolean;
  launchCount: number;
  lastLaunchedAt: string | null;
  createdAt: string;
  updatedAt: string;
  gridCol?: number | null;
  gridRow?: number | null;
}

export interface Category {
  id: string;
  name: string;
  collapsed: boolean;
  /** 隐式「无分类」分组：不显示标题，承接未分类时直接拖入的项目 */
  hidden?: boolean;
  createdAt: string;
  updatedAt: string;
  items: Item[];
  posX?: number | null;
  posY?: number | null;
}

export interface Page {
  id: string;
  name: string;
  icon: string | null;
  /** 有值时：打开面板会按该文件夹顶层内容同步一次 */
  folderSyncPath?: string | null;
  /** 图标自动密铺；新建面板默认 true */
  autoArrange?: boolean;
  createdAt: string;
  updatedAt: string;
  categories: Category[];
}

export interface AppData {
  schemaVersion: number;
  pages: Page[];
}

export interface SearchEngine {
  prefix: string;
  name: string;
  url: string;
}

export interface CustomSkin {
  id: string;
  name: string;
  tokens: Record<string, string | number>;
  backgroundFile: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface Settings {
  schemaVersion: number;
  general: {
    programName: string;
    autostart: boolean;
    explorerMenu: boolean;
    language: string;
    launchOn: "singleClick" | "doubleClick";
    hidePanelAfterLaunch: boolean;
    hidePanelOnBlur: boolean;
    /** 面板内打开搜索栏，默认 Ctrl+F */
    searchHotkey: string;
    /** 滚轮：off 无操作 / panel 切换面板 / icon 循环选中图标 */
    wheelMode?: "off" | "panel" | "icon";
    /** @deprecated 兼容旧配置；等同 wheelMode === "icon" */
    wheelSelect?: boolean;
    /** 自动更新，默认开启 */
    autoUpdate?: boolean;
  };
  invoke: {
    togglePanelHotkey: string;
    trayClickToggle: boolean;
    edgeDock: { enabled: boolean; edge: "left" | "right" | "top"; monitor: "primary" | "cursor"; hoverDelayMs: number };
    /** off=无操作；parentFolder=打开父文件夹（只在面板窗口内响应）。旧值 panel=呼出面板 已取消，读取时迁移为 off */
    middleClick: { mode: "off" | "parentFolder"; enabled?: boolean };
    floater: { enabled: boolean };
  };
  panel: {
    /** @deprecated 兼容旧配置 */
    positionMode?: "center" | "remember" | "cursor";
    mousePositionMode: "center" | "remember";
    hotkeyPositionMode: "center" | "remember" | "cursor";
    /** 快捷键「鼠标附近」时：光标为中心 / 面板第一行居中 / 分类栏 */
    cursorAnchor: "center" | "topRow" | "categoryBar";
    pageNav: "sidebar" | "top" | "right" | "bottom";
  };
  appearance: {
    skinId: string;
    theme: "system" | "light" | "dark";
    accentColor: string;
    /** 浅色模式下的强调色；未设则回退 accentColor */
    accentColorLight?: string | null;
    /** 深色模式下的强调色；未设则回退 accentColor */
    accentColorDark?: string | null;
    material: "none" | "mica" | "acrylic";
    /** 默认=预设/纯色；其余为纯玻璃质感（不用预设/纯色） */
    texture?: "default" | "liquid" | "clear" | "frosted" | "video" | "lens";
    opacity: number;
    iconSize: "small" | "medium" | "large" | "custom";
    /** 仅 iconSize === "custom" 时生效，单位 px，范围见 ICON_PX_MIN/MAX */
    iconPx?: number;
    iconGap?: "compact" | "medium" | "relaxed" | "custom";
    /** 仅 iconGap === "custom" 时生效，单位 px */
    iconGapPx?: number;
    showItemName: boolean;
    /** 单行：悬停时标题栏显示全名；多行：与现在一样可折两行 */
    itemNameLines?: "single" | "multi";
    animations: boolean;
    customSkinId: string | null;
    bgMode?: "solid" | "image";
    bgColor?: string | null;
    bgImage?: string | null;
    /** 液态玻璃叠加纯色（#RRGGBB）；空则不着色 */
    glassTint?: string | null;
    fontFamily?: "system" | "yahei" | "pingfang" | "mono";
    fontSize?: number;
    /** 界面风格：圆角=当前默认；磁贴=选中描边+紧间距；扁平=直角 */
    uiStyle?: "rounded" | "tile" | "flat";
  };
  search: {
    pinyin: boolean;
    /** 全局呼出搜索快捷键（留空不启用） */
    hotkey?: string;
    /** system=系统默认；其余为 chrome/edge/firefox 等 */
    browser?: string;
    engines: SearchEngine[];
  };
  desktop: { hideIcons: boolean };
  folderMirror: { showHidden: boolean };
  ui: { onboardingDone: boolean; lastBackupAt: string | null };
  customSkins: CustomSkin[];
}

export interface BrowserInfo {
  id: string;
  name: string;
  installed: boolean;
  path?: string;
  iconPath?: string;
}

export interface WindowState {
  schemaVersion: number;
  panel: { width: number; height: number; x: number | null; y: number | null };
  floater: { x: number | null; y: number | null };
}

export interface Notice {
  level: string;
  file: string;
  code: string;
  message: string;
  bakAvailable: boolean;
}

export interface SystemInfo {
  build: number;
  mica: boolean;
  acrylic: boolean;
  animations: boolean;
  transparency: boolean;
  dark: boolean;
}

export interface IconRef {
  itemId: string;
  path: string;
}

export interface StartupPayload {
  data: AppData | null;
  settings: Settings;
  window: WindowState;
  notices: Notice[];
  dataLocked: boolean;
  settingsLocked: boolean;
  windowLocked: boolean;
  hotkeyWarnings: string[];
  system: SystemInfo;
  icons: IconRef[];
}

export interface FailRow {
  path: string;
  reason: string;
}

export interface AddPayload {
  added: Item[];
  failed: FailRow[];
  data: AppData;
}

export interface AppEntry {
  name: string;
  kind: string;
  sourcePath: string | null;
  target: string | null;
  args: string;
  workingDir: string;
  aumid: string | null;
  iconHint?: string | null;
}

export interface DirRow {
  name: string;
  relativePath: string;
  isDir: boolean;
  size: number;
}

export interface LaunchResult {
  status: "ok" | "not_found" | "need_confirm" | "failed" | string;
  message: string;
}

export interface MenuItemModel {
  id: string;
  label: string;
  danger?: boolean;
  disabled?: boolean;
  separator?: boolean;
  checked?: boolean;
  children?: MenuItemModel[];
}

export const ACTION_LABELS: Record<string, string> = {
  lock: "锁屏",
  sleep: "睡眠",
  hibernate: "休眠",
  shutdown: "关机",
  restart: "重启",
  empty_recycle_bin: "清空回收站",
  task_manager: "打开任务管理器",
};

export interface UpdateInfo {
  current: string;
  latest: string;
  newer: boolean;
  releaseUrl: string;
  assetName: string | null;
  assetUrl: string | null;
  installKind: "nsis" | "msi" | "portable";
}
