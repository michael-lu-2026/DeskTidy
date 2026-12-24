import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  AddPayload,
  AppData,
  AppEntry,
  DirRow,
  FailRow,
  Item,
  LaunchResult,
  Settings,
  StartupPayload,
  SystemInfo,
  WindowState,
} from "@/shared/types";

export const api = {
  startup: () => invoke<StartupPayload>("startup_state"),
  resolveStartup: (file: string, action: string) => invoke<StartupPayload>("startup_resolve", { file, action }),
  load: () => invoke<AppData>("data_load"),
  createPage: (name?: string) => invoke<AppData>("page_create", { name }),
  renamePage: (id: string, name: string) => invoke<AppData>("page_rename", { id, name }),
  deletePage: (id: string, strategy: string, targetPageId?: string) =>
    invoke<AppData>("page_delete", { id, strategy, targetPageId }),
  reorderPages: (ids: string[]) => invoke<AppData>("page_reorder", { ids }),
  createCategory: (pageId: string, name?: string) => invoke<AppData>("category_create", { pageId, name }),
  ensureDefaultCategory: (pageId: string) => invoke<AppData>("category_ensure_default", { pageId }),
  renameCategory: (id: string, name: string) => invoke<AppData>("category_rename", { id, name }),
  deleteCategory: (id: string, strategy: string, targetCategoryId?: string) =>
    invoke<AppData>("category_delete", { id, strategy, targetCategoryId }),
  placeCategory: (id: string, x: number, y: number) => invoke<AppData>("category_place", { id, x, y }),
  reorderCategories: (pageId: string, ids: string[]) => invoke<AppData>("category_reorder", { pageId, ids }),
  setCollapsed: (id: string, collapsed: boolean) => invoke<AppData>("category_set_collapsed", { id, collapsed }),
  addPaths: (paths: string[], categoryId: string, force = false, at?: { col: number; row: number } | null, wrap?: number) =>
    invoke<AddPayload>("item_add_paths", {
      paths,
      categoryId,
      force,
      gridCol: at?.col ?? null,
      gridRow: at?.row ?? null,
      gridWrap: wrap ?? null,
    }),
  addUrl: (url: string, categoryId: string, name?: string) => invoke<AddPayload>("item_add_url", { url, name, categoryId }),
  addApps: (apps: AppEntry[], categoryId: string, at?: { col: number; row: number } | null, wrap?: number) =>
    invoke<AddPayload>("item_add_apps", {
      apps,
      categoryId,
      gridCol: at?.col ?? null,
      gridRow: at?.row ?? null,
      gridWrap: wrap ?? null,
    }),
  addActions: (actionIds: string[], categoryId: string) =>
    invoke<AddPayload>("item_add_system_action", { actionIds, categoryId }),
  addMirror: (path: string, categoryId: string) => invoke<AddPayload>("item_add_folder_mirror", { path, categoryId }),
  /** 选文件夹 → 新建同名顶栏面板，仅导入该层文件与子文件夹快捷方式 */
  importFolder: (path: string, force = false) =>
    invoke<{ pageId: string; added: Item[]; failed: FailRow[]; data: AppData }>("item_import_folder", { path, force }),
  /** 绑定文件夹的面板：按磁盘顶层内容同步一次 */
  syncFolderPage: (pageId: string) => invoke<AppData>("page_sync_folder", { pageId }),
  autoArrangePage: (pageId: string, cols?: number) =>
    invoke<AppData>("page_auto_arrange", { pageId, cols: cols ?? null }),
  setPageAutoArrange: (pageId: string, enabled: boolean, cols?: number) =>
    invoke<AppData>("page_set_auto_arrange", { pageId, enabled, cols: cols ?? null }),
  updateItem: (payload: {
    id: string;
    name?: string;
    hotkey?: string;
    clearHotkey?: boolean;
    runAsAdmin?: boolean;
    target?: string;
    sourcePath?: string;
    args?: string;
    workingDir?: string;
    url?: string;
    aumid?: string;
    customIcon?: string;
    clearCustomIcon?: boolean;
  }) => invoke<AppData>("item_update", payload),
  /** 属性页预览：exe / dll / lnk 抽第一个图标，返回 PNG 路径 */
  previewIcon: (path: string) => invoke<string>("icon_preview", { path }),
  removeItems: (ids: string[]) => invoke<AppData>("item_remove", { ids }),
  placeItem: (id: string, categoryId: string, col: number, row: number, fromCol?: number, fromRow?: number, swapId?: string) =>
    invoke<AppData>("item_place", { id, categoryId, col, row, fromCol, fromRow, swapId }),
  moveItem: (id: string, targetCategoryId: string, index: number) =>
    invoke<AppData>("item_move", { id, targetCategoryId, index }),
  launch: (id: string, confirmed = false, asAdmin = false) =>
    invoke<LaunchResult>("item_launch", { id, confirmed, asAdmin }),
  reveal: (id: string) => invoke<void>("item_reveal", { id }),
  copyPath: (id: string) => invoke<string>("item_copy_path", { id }),
  paste: (categoryId: string) => invoke<AddPayload>("item_paste", { categoryId }),
  listMirror: (itemId: string, relativePath?: string) =>
    invoke<DirRow[]>("folder_mirror_list", { itemId, relativePath }),
  openMirror: (itemId: string, relativePath: string) =>
    invoke<void>("folder_mirror_open", { itemId, relativePath }),
  openHttp: (url: string, browser?: string | null) =>
    invoke<void>("open_http", { url, browser: browser ?? null }),
  listBrowsers: () => invoke<import("@/shared/types").BrowserInfo[]>("browsers_list"),
  scanApps: () => invoke<AppEntry[]>("app_library_scan"),
  settings: () => invoke<Settings>("settings_get"),
  saveSettings: (settings: Settings) => invoke<Settings>("settings_update", { settings }),
  setBgImage: (path: string | null) => invoke<Settings>("bg_image_set", { path }),
  importSkin: (path: string, applyNow = true) => invoke<Settings>("skin_import", { path, applyNow }),
  exportSkin: (dest: string, name: string, tokens: Record<string, string>) =>
    invoke<void>("skin_export", { dest, name, tokens }),
  deleteSkin: (id: string) => invoke<Settings>("skin_delete", { id }),
  showPanel: () => invoke<void>("panel_show"),
  hidePanel: () => invoke<void>("panel_hide"),
  togglePanel: (source?: string) => invoke<void>("panel_toggle", { source }),
  setHotkey: (payload: { action?: string; itemId?: string; accelerator?: string | null }) =>
    invoke<void>("hotkey_set", payload),
  setAutostart: (enabled: boolean) => invoke<void>("autostart_set", { enabled }),
  explorerAddTake: () => invoke<{ paths: string[]; apps: AppEntry[] }>("explorer_add_take"),
  setDesktopIcons: (hidden: boolean) => invoke<string>("desktop_icons_set", { hidden }),
  restoreDesktopIcons: () => invoke<string>("desktop_icons_restore"),
  exportData: (path: string) => invoke<void>("data_export", { path }),
  importData: (path: string, mode: string, useImportedSettings: boolean) =>
    invoke<{ mode: string; pagesAdded: number; hotkeysCleared: string[] }>("data_import", { path, mode, useImportedSettings }),
  backups: () => invoke<string[]>("backup_list"),
  restoreBackup: (id: string) => invoke<void>("backup_restore", { id }),
  openDataDir: () => invoke<void>("open_data_dir"),
  /** 编辑属性「浏览…」的初始目录：文本框有内容用其所在文件夹，否则用默认工作目录 */
  browseInitialDir: (value: string, workingDir: string, target: string, sourcePath: string) =>
    invoke<string | null>("browse_initial_dir", { value, workingDir, target, sourcePath }),
  /** 自动更新：查询 GitHub 最新发布；开关关闭时后端不联网 */
  updateCheck: () => invoke<import("@/shared/types").UpdateInfo>("update_check"),
  /** 自动更新：下载并启动安装包（started，随后应退出），或打开发布页面（opened） */
  updateInstall: () => invoke<{ action: "started" | "opened"; path: string | null }>("update_install"),
  openSettings: (tab?: string) => invoke<void>("open_settings", { tab: tab ?? null }),
  quitApp: () => invoke<void>("app_quit"),
  setBlur: (suspended: boolean) => invoke<void>("blur_set", { suspended }),
  /** 皮肤坞等临时改窗体尺寸/位置时挂起，避免写进 window.json */
  setGeomPersist: (suspended: boolean) => invoke<void>("geom_persist_set", { suspended }),
  setPanelLock: (locked: boolean) => invoke<void>("panel_lock_set", { locked }),
  /**
   * 打开系统文件/目录对话框期间挂起失焦隐藏，结束后按打开前的可见状态还原：
   * 原先显示则只抢回焦点，不套已保存尺寸（皮肤坞加宽时选图不能把主窗口缩回去）；
   * 原先隐藏则继续隐藏。
   */
  withNativeDialog: async <T>(run: () => Promise<T>): Promise<T> => {
    const { panelVisible } = await invoke<{ panelVisible: boolean }>("floater_menu_state");
    await invoke<void>("blur_set", { suspended: true });
    try {
      return await run();
    } finally {
      await invoke<void>("blur_set", { suspended: false });
      if (panelVisible) {
        await invoke<void>("panel_focus").catch(() => undefined);
      } else {
        await invoke<void>("panel_hide").catch(() => undefined);
      }
    }
  },
  /** look：带给过场动画的外观信息（尾巴摆到哪了、面板底色和圆角） */
  pounceFloater: (look?: { tail: number | null; color: [number, number, number] | null; radius: number | null }) =>
    invoke<void>("floater_pounce", { look: look ?? null }),
  moveFloater: (x: number, y: number) => invoke<void>("floater_move", { x, y }),
  resetFloater: () => invoke<void>("floater_reset"),
  floaterMenuState: () =>
    invoke<{ floaterOn: boolean; panelVisible: boolean; autostart: boolean; restoreIcons: boolean }>("floater_menu_state"),
  setFloaterSession: (enabled: boolean) => invoke<void>("floater_session_set", { enabled }),
  prepareFloaterMenu: (width: number, height: number) => invoke<[number, number]>("floater_prepare_menu", { width, height }),
  restoreFloaterBall: (x: number, y: number) => invoke<void>("floater_restore_ball", { x, y }),
  finishOnboarding: () => invoke<void>("onboarding_done"),
  system: () => invoke<SystemInfo>("system_info"),
  /** 采样面板周围桌面亮度，液态玻璃用来切字色 */
  panelBackdropLuma: () => invoke<{ dark: boolean; luma: number; samples: number }>("panel_backdrop_luma"),
  /** 把系统光标移到屏幕物理像素坐标 */
  moveCursorTo: (x: number, y: number) => invoke<void>("cursor_move_to", { x, y }),
};

export function assetUrl(path: string) {
  return convertFileSrc(path);
}

export type { Item };
