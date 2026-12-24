<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, assetUrl } from "@/ipc/client";
import { bindSync, bootStores } from "@/boot";
import { useSkin } from "@/composables/useSkin";
import { useDataStore, useSettingsStore, useUiStore } from "@/stores";
import { LANGUAGES, useI18n } from "@/shared/i18n";
import { captureHotkeyEvent, captureHotkeyKeyup } from "@/shared/hotkeyCapture";
import { browserMark } from "@/shared/browserMarks";
import type { BrowserInfo, Category, Page, Settings } from "@/shared/types";

useSkin();
const { t } = useI18n();
const REPO_URL = "https://github.com/michael-lu-2026/DeskTidy";
// 文案里的 {star} 位置渲染成可点击的链接（各语言语序不同，所以用占位符切分）
const starLine = computed(() =>
  t("如果 DeskTidy 用着顺手，您不妨点个 {star}，让更多需要它的人找到。对一个独立维护的项目来说，这是最大的动力。", { star: "\u0001" }).split("\u0001"),
);
function openRepo() {
  void api.openHttp(REPO_URL).catch((error) => ui.toast(String(error)));
}
const dataStore = useDataStore();
const store = useSettingsStore();
const ui = useUiStore();
const initialTab = new URLSearchParams(window.location.search).get("tab");
const pane = ref(initialTab === "appearance" ? "general" : initialTab || "general");
const selectedPageId = ref<string | null>(null);
const editingPageId = ref<string | null>(null);
const editingPageName = ref("");
const editingCatId = ref<string | null>(null);
const editingCatName = ref("");
function startRenamePage(page: Page) {
  editingPageId.value = page.id;
  editingPageName.value = page.name;
  nextTick(() => (document.querySelector(".panel-row-input") as HTMLInputElement | null)?.focus());
}
async function finishRenamePage(page: Page) {
  if (editingPageId.value !== page.id) return;
  const next = editingPageName.value.trim();
  editingPageId.value = null;
  if (next && next !== page.name) await renamePage(page.id, next);
}
function startRenameCategory(cat: Category) {
  editingCatId.value = cat.id;
  editingCatName.value = cat.name;
  nextTick(() => (document.querySelector(".cat-row-input") as HTMLInputElement | null)?.focus());
}
async function finishRenameCategory(cat: Category) {
  if (editingCatId.value !== cat.id) return;
  const next = editingCatName.value.trim();
  editingCatId.value = null;
  if (next && next !== cat.name) await renameCategory(cat.id, next);
}
const version = ref("1.0.8");
const hotkeyError = ref("");
const searchHotkeyError = ref("");
const globalSearchHotkeyError = ref("");
const backups = ref<string[]>([]);
const browsers = ref<BrowserInfo[]>([]);
const importMode = ref<"replace" | "merge">("replace");
const importSettings = ref(true);
const importPath = ref("");

const selectedBrowserId = computed(() => settings.value?.search.browser || "system");
const selectedBrowserName = computed(() => {
  const hit = browsers.value.find((b) => b.id === selectedBrowserId.value);
  return hit?.name || "系统默认";
});

function browserIconSrc(browser: BrowserInfo) {
  // 已安装优先用 exe 图标；未安装用品牌 SVG，避免只显示字母
  if (browser.installed && browser.iconPath) return assetUrl(browser.iconPath);
  return browserMark(browser.id);
}

function selectBrowser(browser: BrowserInfo) {
  if (!browser.installed) return;
  void change((s) => {
    s.search.browser = browser.id;
  });
}

const settings = computed(() => store.settings);
const wheelMode = computed<"off" | "panel" | "icon">(() => {
  const mode = settings.value?.general.wheelMode;
  if (mode === "off" || mode === "panel" || mode === "icon") return mode;
  return settings.value?.general.wheelSelect ? "icon" : "off";
});
const pages = computed(() => dataStore.pages);
const activePage = computed(() => pages.value.find((p) => p.id === selectedPageId.value) ?? pages.value[0] ?? null);
const panes = computed(() => [
  ["general", t("nav.general")],
  ["panels", t("nav.panels")],
  ["invoke", t("nav.invoke")],
  ["search", t("nav.search")],
  ["data", t("nav.data")],
  ["about", t("nav.about")],
]);

onMounted(async () => {
  await bootStores();
  await bindSync();
  await listen<string>("settings:tab", (event) => {
    if (!event.payload || event.payload === "appearance") return;
    pane.value = event.payload;
  });
  version.value = await getVersion().catch(() => "1.0.8");
  backups.value = await api.backups().catch(() => []);
  browsers.value = await api.listBrowsers().catch(() => []);
  const current = settings.value?.search.browser || "system";
  const curInfo = browsers.value.find((b) => b.id === current);
  if (curInfo && !curInfo.installed) {
    await change((s) => {
      s.search.browser = "system";
    });
  }
});

async function change(recipe: (draft: Settings) => void) {
  try {
    await store.patch(recipe);
    hotkeyError.value = "";
  } catch (error) {
    hotkeyError.value = String(error);
    ui.toast(String(error));
  }
}

async function toggleAutostart(enabled: boolean) {
  try {
    await api.setAutostart(enabled);
    if (store.settings) store.settings.general.autostart = enabled;
  } catch (error) {
    ui.toast(String(error));
  }
}

function captureHotkey(event: KeyboardEvent) {
  const result = captureHotkeyEvent(event);
  if (!result.ok) {
    if (result.reason) hotkeyError.value = result.reason;
    return;
  }
  void saveHotkey(result.accelerator);
}

function captureHotkeyUp(event: KeyboardEvent) {
  const result = captureHotkeyKeyup(event);
  if (result?.ok) void saveHotkey(result.accelerator);
}

async function saveHotkey(accelerator: string) {
  try {
    await api.setHotkey({ action: "toggle_panel", accelerator });
    if (store.settings) store.settings.invoke.togglePanelHotkey = accelerator;
    hotkeyError.value = "";
  } catch (error) {
    hotkeyError.value = String(error);
  }
}

function captureGlobalSearchHotkey(event: KeyboardEvent) {
  const result = captureHotkeyEvent(event);
  if (!result.ok) {
    if (result.reason) globalSearchHotkeyError.value = result.reason;
    return;
  }
  void saveGlobalSearchHotkey(result.accelerator);
}

function captureGlobalSearchHotkeyUp(event: KeyboardEvent) {
  const result = captureHotkeyKeyup(event);
  if (result?.ok) void saveGlobalSearchHotkey(result.accelerator);
}

async function saveGlobalSearchHotkey(accelerator: string | null) {
  try {
    await api.setHotkey({ action: "open_search", accelerator });
    if (store.settings) store.settings.search.hotkey = accelerator ?? "";
    globalSearchHotkeyError.value = "";
  } catch (error) {
    globalSearchHotkeyError.value = String(error);
  }
}

function captureSearchHotkey(event: KeyboardEvent) {
  const result = captureHotkeyEvent(event);
  if (!result.ok) {
    if (result.reason) searchHotkeyError.value = result.reason;
    return;
  }
  void saveSearchHotkey(result.accelerator);
}

function captureSearchHotkeyUp(event: KeyboardEvent) {
  const result = captureHotkeyKeyup(event);
  if (result?.ok) void saveSearchHotkey(result.accelerator);
}

async function saveSearchHotkey(accelerator: string) {
  try {
    await change((draft) => {
      draft.general.searchHotkey = accelerator;
    });
    searchHotkeyError.value = "";
  } catch (error) {
    searchHotkeyError.value = String(error);
  }
}

async function addPage() {
  try {
    dataStore.replace(await api.createPage(t("新面板")));
    selectedPageId.value = dataStore.pages[dataStore.pages.length - 1]?.id ?? null;
  } catch (error) {
    ui.toast(String(error));
  }
}

async function renamePage(id: string, name: string) {
  const trimmed = name.trim();
  if (!trimmed) return;
  try {
    dataStore.replace(await api.renamePage(id, trimmed));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function movePage(index: number, delta: number) {
  const target = index + delta;
  if (target < 0 || target >= pages.value.length) return;
  const ids = pages.value.map((p) => p.id);
  const [moved] = ids.splice(index, 1);
  ids.splice(target, 0, moved);
  try {
    dataStore.replace(await api.reorderPages(ids));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function removePage(id: string) {
  if (pages.value.length <= 1) return;
  const page = pages.value.find((p) => p.id === id);
  const count = page?.categories.reduce((n, c) => n + c.items.length, 0) ?? 0;
  if (count && !confirm(t("删除面板「{name}」会从面板移除其中 {count} 个项目的记录（不删除磁盘文件），确定删除吗？", { name: page?.name ?? "", count }))) return;
  try {
    dataStore.replace(await api.deletePage(id, "remove"));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function addCategory(pageId: string) {
  try {
    dataStore.replace(await api.createCategory(pageId, t("新分类")));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function renameCategory(id: string, name: string) {
  const trimmed = name.trim();
  if (!trimmed) return;
  try {
    dataStore.replace(await api.renameCategory(id, trimmed));
  } catch (error) {
    ui.toast(String(error));
  }
}

function visibleCategories(page: Page) {
  return page.categories.filter((c) => !c.hidden);
}

async function moveCategory(pageId: string, index: number, delta: number) {
  const page = pages.value.find((p) => p.id === pageId);
  if (!page) return;
  const visible = visibleCategories(page);
  const target = index + delta;
  if (target < 0 || target >= visible.length) return;
  // 隐藏的「无分类」分组保持原位，只交换可见分类的顺序
  const ids = page.categories.map((c) => c.id);
  const a = ids.indexOf(visible[index].id);
  const b = ids.indexOf(visible[target].id);
  [ids[a], ids[b]] = [ids[b], ids[a]];
  try {
    dataStore.replace(await api.reorderCategories(pageId, ids));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function removeCategory(pageId: string, cat: Category) {
  if (cat.items.length && !confirm(t("删除分类「{name}」会从面板移除其中 {count} 个项目的记录（不删除磁盘文件），确定删除吗？", { name: cat.name, count: cat.items.length }))) return;
  try {
    dataStore.replace(await api.deleteCategory(cat.id, "remove"));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function askHide(hidden: boolean) {
  if (hidden && !confirm(t("确定要隐藏桌面图标吗？文件仍在桌面文件夹中。"))) return;
  try {
    const message = await api.setDesktopIcons(hidden);
    if (store.settings) store.settings.desktop.hideIcons = hidden;
    ui.toast(message);
  } catch (error) {
    ui.toast(String(error));
  }
}

async function restoreIcons() {
  try {
    ui.toast(await api.restoreDesktopIcons());
    if (store.settings) store.settings.desktop.hideIcons = false;
  } catch (error) {
    ui.toast(String(error));
  }
}

async function exportData() {
  const dest = await save({ defaultPath: "DeskTidy.zip", filters: [{ name: t("DeskTidy 数据"), extensions: ["zip"] }] });
  if (!dest) return;
  try {
    await api.exportData(dest);
    ui.toast(t("已导出"));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function pickImport() {
  const picked = await open({ filters: [{ name: t("DeskTidy 数据"), extensions: ["zip"] }] });
  if (typeof picked !== "string") return;
  importPath.value = picked;
  importMode.value = "replace";
  ui.dialog = { type: "import" };
  await api.setBlur(true);
}

async function runImport() {
  try {
    const report = await api.importData(importPath.value, importMode.value, importSettings.value);
    const cleared = report.hotkeysCleared.length ? t("，已清除冲突快捷键 {keys}", { keys: report.hotkeysCleared.join("、") }) : "";
    ui.toast(importMode.value === "merge" ? t("已合并，新增页面 {count}{cleared}", { count: report.pagesAdded, cleared }) : t("已用备份替换当前数据"));
    ui.dialog = null;
    await api.setBlur(false);
  } catch (error) {
    ui.toast(String(error));
  }
}

async function restore(id: string) {
  if (!confirm(t("用这份备份替换当前的数据、设置和窗口位置？会先保留现有文件的备份。"))) return;
  try {
    await api.restoreBackup(id);
    await bootStores();
    ui.toast(t("已从备份恢复"));
  } catch (error) {
    ui.toast(String(error));
  }
}

function addEngine() {
  void change((draft) => {
    draft.search.engines.push({ prefix: ":s", name: t("搜索"), url: "https://example.com/search?q={q}" });
  });
}
function resetEngines() {
  void change((draft) => {
    draft.search.engines = [
      { prefix: ":b", name: t("百度"), url: "https://www.baidu.com/s?wd={q}" },
      { prefix: ":g", name: "Google", url: "https://www.google.com/search?q={q}" },
    ];
  });
}
</script>

<template>
  <div class="settings" v-if="settings">
    <nav class="set-nav">
      <button v-for="item in panes" :key="item[0]" :class="{ active: pane === item[0] }" @click="pane = item[0]">{{ item[1] }}</button>
    </nav>
    <main class="set-main">
      <section v-if="pane === 'general'">
        <h2>{{ t("general.title") }}</h2>
        <div class="control">
          <div class="copy"><strong>{{ t("程序名称") }}</strong><span class="hint">{{ t("显示在主面板左上角，默认 Tidy。") }}</span></div>
          <input
            class="program-name-input"
            type="text"
            :value="settings.general.programName ?? 'Tidy'"
            maxlength="32"
            placeholder="Tidy"
            @change="change(s => { s.general.programName = ($event.target as HTMLInputElement).value.trim() || 'Tidy' })"
          />
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("general.autostart") }}</strong><span class="hint">{{ t("开机后只出现在托盘，不会弹出面板。") }}</span></div>
          <button class="switch" :class="{ on: settings.general.autostart }" @click="toggleAutostart(!settings.general.autostart)"><i></i></button>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("右键快速添加") }}</strong><span class="hint">{{ t("在 exe、文档或快捷方式上点右键，选择“添加到 {name}”，再选分类即可加入面板。", { name: settings.general.programName?.trim() || 'Tidy' }) }}</span></div>
          <button class="switch" :class="{ on: settings.general.explorerMenu }" @click="change(s => { s.general.explorerMenu = !s.general.explorerMenu })"><i></i></button>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("悬浮窗") }}</strong><span class="hint">{{ t("打开后桌面出现小黑猫入口，点击可呼出面板；把 exe、文档或快捷方式拖到猫身上，可快速添加。") }}</span></div>
          <div class="row">
            <button class="switch" :class="{ on: settings.invoke.floater.enabled }" @click="change(s => { s.invoke.floater.enabled = !s.invoke.floater.enabled })"><i></i></button>
            <button class="ghost" :disabled="!settings.invoke.floater.enabled" @click="api.resetFloater().then(() => ui.toast(t('已重置悬浮入口位置')))">{{ t("重置位置") }}</button>
          </div>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("general.language") }}</strong><span class="hint">{{ t("general.languageHint") }}</span></div>
          <select :value="settings.general.language" @change="change(s => { s.general.language = ($event.target as HTMLSelectElement).value })">
            <option v-for="item in LANGUAGES" :key="item.code" :value="item.code">{{ item.label }}</option>
          </select>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("general.launchOn") }}</strong><span class="hint">{{ t("双击模式下，单击只选中项目。") }}</span></div>
          <div class="segment">
            <button :class="{ on: settings.general.launchOn === 'singleClick' }" @click="change(s => { s.general.launchOn = 'singleClick' })">{{ t("general.singleClick") }}</button>
            <button :class="{ on: settings.general.launchOn === 'doubleClick' }" @click="change(s => { s.general.launchOn = 'doubleClick' })">{{ t("general.doubleClick") }}</button>
          </div>
        </div>
        <div class="control">
          <div class="copy">
            <strong>{{ t("鼠标滚轮轮询") }}</strong>
            <span class="hint">{{ t("无操作不接管滚轮。「面板轮询」滚动切换启动板；「图标轮询」在当前面板循环选中图标，光标跟随，只选中不打开。") }}</span>
          </div>
          <div class="segment">
            <button
              :class="{ on: wheelMode === 'off' }"
              @click="change(s => { s.general.wheelMode = 'off'; s.general.wheelSelect = false })"
            >{{ t("无操作") }}</button>
            <button
              :class="{ on: wheelMode === 'panel' }"
              @click="change(s => { s.general.wheelMode = 'panel'; s.general.wheelSelect = false })"
            >{{ t("面板轮询") }}</button>
            <button
              :class="{ on: wheelMode === 'icon' }"
              @click="change(s => { s.general.wheelMode = 'icon'; s.general.wheelSelect = true })"
            >{{ t("图标轮询") }}</button>
          </div>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("打开后隐藏面板") }}</strong><span class="hint">{{ t("启动项目后收回面板。") }}</span></div>
          <button class="switch" :class="{ on: settings.general.hidePanelAfterLaunch }" @click="change(s => { s.general.hidePanelAfterLaunch = !s.general.hidePanelAfterLaunch })"><i></i></button>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("面板失去焦点时隐藏") }}</strong><span class="hint">{{ t("点到其他窗口时自动隐藏。对话框打开时不会隐藏。") }}</span></div>
          <button class="switch" :class="{ on: settings.general.hidePanelOnBlur }" @click="change(s => { s.general.hidePanelOnBlur = !s.general.hidePanelOnBlur })"><i></i></button>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("自动更新") }}</strong><span class="hint">{{ t("开启后检查 GitHub 上的新版本。发现新版本时，面板右上角会出现提醒。") }}</span></div>
          <button class="switch" :class="{ on: settings.general.autoUpdate !== false }" @click="change(s => { s.general.autoUpdate = s.general.autoUpdate === false })"><i></i></button>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("页面导航位置") }}</strong><span class="hint">{{ t("左侧栏、顶部标签、右侧栏或底部标签。") }}</span></div>
          <div class="segment">
            <button :class="{ on: settings.panel.pageNav === 'sidebar' }" @click="change(s => { s.panel.pageNav = 'sidebar' })">{{ t("左侧栏") }}</button>
            <button :class="{ on: settings.panel.pageNav === 'top' }" @click="change(s => { s.panel.pageNav = 'top' })">{{ t("顶部标签") }}</button>
            <button :class="{ on: settings.panel.pageNav === 'right' }" @click="change(s => { s.panel.pageNav = 'right' })">{{ t("右侧栏") }}</button>
            <button :class="{ on: settings.panel.pageNav === 'bottom' }" @click="change(s => { s.panel.pageNav = 'bottom' })">{{ t("底部标签") }}</button>
          </div>
        </div>
        <div class="control hotkey-control">
          <div class="copy-head">
            <strong>{{ t("搜索栏快捷键") }}</strong>
            <span class="hint">{{ t("面板打开时按下即可展开并聚焦搜索框，默认 Ctrl+F。") }}</span>
          </div>
          <div class="hotkey-line">
            <span class="hint">{{ t("当前：{hotkey}", { hotkey: settings.general.searchHotkey || 'Ctrl+F' }) }}</span>
            <div class="row">
              <input class="search" readonly :placeholder="t('按下组合键')" @keydown="captureSearchHotkey" @keyup="captureSearchHotkeyUp" />
              <button class="ghost" @click="saveSearchHotkey('Ctrl+F')">{{ t("恢复默认 Ctrl+F") }}</button>
            </div>
          </div>
          <span v-if="searchHotkeyError" class="warn-text">{{ searchHotkeyError }}</span>
        </div>
      </section>

      <section v-else-if="pane === 'panels'">
        <div class="block">
          <div class="control">
            <h2>{{ t("面板标题与顺序") }}</h2>
            <button class="primary btn-sm" @click="addPage">{{ t("＋ 新建面板") }}</button>
          </div>
          <div
            class="row panel-row"
            :class="{ active: activePage?.id === page.id }"
            v-for="(page, idx) in pages"
            :key="page.id"
            @click="selectedPageId = page.id"
          >
            <input
              v-if="editingPageId === page.id"
              class="panel-row-input"
              v-model="editingPageName"
              @click.stop
              @keydown.enter="finishRenamePage(page)"
              @keydown.esc="editingPageId = null"
              @blur="finishRenamePage(page)"
              :placeholder="t('面板标题')"
            />
            <span v-else class="panel-row-name">{{ page.name }}</span>
            <button class="icon-btn" @click.stop="startRenamePage(page)" :title="t('重命名')">
              <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
                <path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M11.3 2.5a1.5 1.5 0 0 1 2.2 2.2L5.6 12.6 2.5 13.5l.9-3.1 7.9-7.9Z" />
              </svg>
            </button>
            <button class="ghost" :disabled="idx === 0" @click.stop="movePage(idx, -1)" :title="t('上移')">↑</button>
            <button class="ghost" :disabled="idx === pages.length - 1" @click.stop="movePage(idx, 1)" :title="t('下移')">↓</button>
            <button class="icon-btn danger-icon" :disabled="pages.length <= 1" @click.stop="removePage(page.id)" :title="t('删除面板')">
              <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
                <path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M2.8 4.4h10.4M6.2 4.4V3a1 1 0 0 1 1-1h1.6a1 1 0 0 1 1 1v1.4M4.4 4.4l.6 8.4a1.2 1.2 0 0 0 1.2 1.1h3.6a1.2 1.2 0 0 0 1.2-1.1l.6-8.4" />
              </svg>
            </button>
          </div>
        </div>
        <div class="block" v-if="activePage">
          <div class="control">
            <h2>{{ t("「{name}」内分类", { name: activePage.name }) }}</h2>
            <button class="primary btn-sm" @click="addCategory(activePage.id)">{{ t("＋ 新建分类") }}</button>
          </div>
          <p v-if="!visibleCategories(activePage).length" class="hint">{{ t("这个面板目前没有分类，项目会直接显示在面板里。") }}</p>
          <div class="row panel-row" v-for="(cat, idx) in visibleCategories(activePage)" :key="cat.id">
            <input
              v-if="editingCatId === cat.id"
              class="panel-row-input cat-row-input"
              v-model="editingCatName"
              @keydown.enter="finishRenameCategory(cat)"
              @keydown.esc="editingCatId = null"
              @blur="finishRenameCategory(cat)"
              :placeholder="t('分类名称')"
            />
            <span v-else class="panel-row-name">{{ cat.name }}</span>
            <span class="hint">{{ t("{count} 项", { count: cat.items.length }) }}</span>
            <button class="icon-btn" @click="startRenameCategory(cat)" :title="t('重命名')">
              <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
                <path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M11.3 2.5a1.5 1.5 0 0 1 2.2 2.2L5.6 12.6 2.5 13.5l.9-3.1 7.9-7.9Z" />
              </svg>
            </button>
            <button class="ghost" :disabled="idx === 0" @click="moveCategory(activePage.id, idx, -1)" :title="t('上移')">↑</button>
            <button class="ghost" :disabled="idx === visibleCategories(activePage).length - 1" @click="moveCategory(activePage.id, idx, 1)" :title="t('下移')">↓</button>
            <button class="icon-btn danger-icon" @click="removeCategory(activePage.id, cat)" :title="t('删除分类')">
              <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
                <path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M2.8 4.4h10.4M6.2 4.4V3a1 1 0 0 1 1-1h1.6a1 1 0 0 1 1 1v1.4M4.4 4.4l.6 8.4a1.2 1.2 0 0 0 1.2 1.1h3.6a1.2 1.2 0 0 0 1.2-1.1l.6-8.4" />
              </svg>
            </button>
          </div>
        </div>
      </section>

      <section v-else-if="pane === 'invoke'">
        <h2>{{ t("呼出方式") }}</h2>
        <div class="control hotkey-control">
          <div class="copy-head">
            <strong>{{ t("呼出面板快捷键") }}</strong>
            <span class="hint">{{ t("按下组合键即录入，最多 Ctrl+Alt+Shift+Win+主键。") }}</span>
          </div>
          <div class="hotkey-line">
            <span class="hint">{{ t("当前：{hotkey}", { hotkey: settings.invoke.togglePanelHotkey }) }}</span>
            <div class="row">
              <input class="search" readonly :placeholder="t('按下组合键')" @keydown="captureHotkey" @keyup="captureHotkeyUp" />
              <button class="ghost" @click="saveHotkey('Alt+Space')">{{ t("恢复默认 Alt+Space") }}</button>
            </div>
          </div>
          <span class="hint note-warn"><span class="note-mark" aria-hidden="true">⚠</span>{{ t("笔记本 Fn 是硬件键，系统捕捉不到；若默认 Alt+Space 冲突，请改成 Ctrl+Alt+字母。") }}</span>
          <span v-if="hotkeyError" class="warn-text">{{ hotkeyError }}</span>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("鼠标呼出后面板位置") }}</strong><span class="hint">{{ t("中键、悬浮球、托盘等鼠标呼出时使用。记住位置时坐标写入 window.json。") }}</span></div>
          <div class="segment">
            <button :class="{ on: (settings.panel.mousePositionMode ?? 'center') === 'center' }" @click="change(s => { s.panel.mousePositionMode = 'center' })">{{ t("屏幕居中") }}</button>
            <button :class="{ on: settings.panel.mousePositionMode === 'remember' }" @click="change(s => { s.panel.mousePositionMode = 'remember' })">{{ t("记住上次位置") }}</button>
          </div>
        </div>
        <div class="control control-stack" :class="{ 'has-sub': settings.panel.hotkeyPositionMode === 'cursor' }">
          <div class="control-main">
            <div class="copy"><strong>{{ t("快捷键呼出后面板位置") }}</strong><span class="hint">{{ t("仅全局快捷键呼出时使用。选「鼠标附近」可再选光标相对面板的位置。") }}</span></div>
            <div class="segment">
              <button :class="{ on: (settings.panel.hotkeyPositionMode ?? 'center') === 'center' }" @click="change(s => { s.panel.hotkeyPositionMode = 'center' })">{{ t("屏幕居中") }}</button>
              <button :class="{ on: settings.panel.hotkeyPositionMode === 'remember' }" @click="change(s => { s.panel.hotkeyPositionMode = 'remember' })">{{ t("记住上次位置") }}</button>
              <button :class="{ on: settings.panel.hotkeyPositionMode === 'cursor' }" @click="change(s => { s.panel.hotkeyPositionMode = 'cursor'; if (!s.panel.cursorAnchor) s.panel.cursorAnchor = 'center' })">{{ t("鼠标附近") }}</button>
            </div>
          </div>
          <div v-if="settings.panel.hotkeyPositionMode === 'cursor'" class="control-sub">
            <div class="copy">
              <strong>{{ t("光标相对面板") }}</strong>
              <span class="hint">{{ t("光标落在面板的哪个位置。") }}</span>
            </div>
            <div class="segment segment-sub">
              <button :class="{ on: (settings.panel.cursorAnchor ?? 'center') === 'center' }" @click="change(s => { s.panel.cursorAnchor = 'center' })">{{ t("光标为中心") }}</button>
              <button :class="{ on: settings.panel.cursorAnchor === 'topRow' || (settings.panel.cursorAnchor as string) === 'topRight' }" @click="change(s => { s.panel.cursorAnchor = 'topRow' })">{{ t("光标在面板上") }}</button>
              <button :class="{ on: settings.panel.cursorAnchor === 'categoryBar' }" @click="change(s => { s.panel.cursorAnchor = 'categoryBar' })">{{ t("光标在面板分类栏") }}</button>
            </div>
          </div>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("点击托盘图标切换面板") }}</strong><span class="hint">{{ t("关闭时，单击托盘只显示面板。") }}</span></div>
          <button class="switch" :class="{ on: settings.invoke.trayClickToggle }" @click="change(s => { s.invoke.trayClickToggle = !s.invoke.trayClickToggle })"><i></i></button>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("屏幕边缘吸附") }}</strong><span class="hint">{{ t("默认关闭。指针停在屏幕边缘时滑出面板。") }}</span></div>
          <button class="switch" :class="{ on: settings.invoke.edgeDock.enabled }" @click="change(s => { s.invoke.edgeDock.enabled = !s.invoke.edgeDock.enabled })"><i></i></button>
        </div>
        <div v-if="settings.invoke.edgeDock.enabled" class="block">
          <div class="control">
            <span>{{ t("边缘") }}</span>
            <div class="segment">
              <button :class="{ on: settings.invoke.edgeDock.edge === 'left' }" @click="change(s => { s.invoke.edgeDock.edge = 'left' })">{{ t("左") }}</button>
              <button :class="{ on: settings.invoke.edgeDock.edge === 'right' }" @click="change(s => { s.invoke.edgeDock.edge = 'right' })">{{ t("右") }}</button>
              <button :class="{ on: settings.invoke.edgeDock.edge === 'top' }" @click="change(s => { s.invoke.edgeDock.edge = 'top' })">{{ t("上") }}</button>
            </div>
          </div>
          <div class="control">
            <span>{{ t("显示器") }}</span>
            <div class="segment">
              <button :class="{ on: settings.invoke.edgeDock.monitor === 'primary' }" @click="change(s => { s.invoke.edgeDock.monitor = 'primary' })">{{ t("主显示器") }}</button>
              <button :class="{ on: settings.invoke.edgeDock.monitor === 'cursor' }" @click="change(s => { s.invoke.edgeDock.monitor = 'cursor' })">{{ t("鼠标所在显示器") }}</button>
            </div>
          </div>
          <div class="control">
            <span>{{ t("停留延迟 {ms} ms", { ms: settings.invoke.edgeDock.hoverDelayMs }) }}</span>
            <input class="slider" type="range" min="0" max="500" step="10" :value="settings.invoke.edgeDock.hoverDelayMs" @input="change(s => { s.invoke.edgeDock.hoverDelayMs = Number(($event.target as HTMLInputElement).value) })" />
          </div>
        </div>
        <div class="control">
          <div class="copy">
            <strong>{{ t("鼠标中键") }}</strong>
            <span class="hint">{{ t("需要安装鼠标钩子，部分安全软件可能提示拦截。「无操作」不接管中键；「打开父文件夹」按选中图标路径打开其所在文件夹。") }}</span>
          </div>
          <div class="segment">
            <button
              :class="{ on: (settings.invoke.middleClick.mode ?? (settings.invoke.middleClick.enabled ? 'panel' : 'off')) === 'off' }"
              @click="change(s => { s.invoke.middleClick.mode = 'off'; s.invoke.middleClick.enabled = false })"
            >{{ t("无操作") }}</button>
            <button
              :class="{ on: (settings.invoke.middleClick.mode ?? (settings.invoke.middleClick.enabled ? 'panel' : 'off')) === 'panel' }"
              @click="change(s => { s.invoke.middleClick.mode = 'panel'; s.invoke.middleClick.enabled = true })"
            >{{ t("呼出面板") }}</button>
            <button
              :class="{ on: settings.invoke.middleClick.mode === 'parentFolder' }"
              @click="change(s => { s.invoke.middleClick.mode = 'parentFolder'; s.invoke.middleClick.enabled = true })"
            >{{ t("打开父文件夹") }}</button>
          </div>
        </div>
      </section>

      <section v-else-if="pane === 'search'">
        <h2>{{ t("搜索") }}</h2>
        <div class="control hotkey-control">
          <div class="copy-head">
            <strong>{{ t("呼出搜索快捷键") }}</strong>
            <span class="hint">{{ t("全局快捷键：按下后直接呼出面板并聚焦搜索框，留空则不启用。") }}</span>
          </div>
          <div class="hotkey-line">
            <span class="hint">{{ settings.search.hotkey ? t("当前：{hotkey}", { hotkey: settings.search.hotkey }) : t("未设置") }}</span>
            <div class="row">
              <input class="search" readonly :placeholder="t('按下组合键')" @keydown="captureGlobalSearchHotkey" @keyup="captureGlobalSearchHotkeyUp" />
              <button class="ghost" :disabled="!settings.search.hotkey" @click="saveGlobalSearchHotkey(null)">{{ t("清除") }}</button>
            </div>
          </div>
          <span v-if="globalSearchHotkeyError" class="warn-text">{{ globalSearchHotkeyError }}</span>
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("拼音搜索") }}</strong><span class="hint">{{ t("可用全拼或首字母匹配中文名称。") }}</span></div>
          <button class="switch" :class="{ on: settings.search.pinyin }" @click="change(s => { s.search.pinyin = !s.search.pinyin })"><i></i></button>
        </div>
        <div class="block">
          <h2>{{ t("打开搜索的浏览器") }}</h2>
          <p class="hint">{{ t("用 :b / :g 等搜索时，用所选浏览器打开结果页。未安装的浏览器为灰色且不可选。") }}</p>
          <div class="browser-row" role="listbox" :aria-label="t('打开搜索的浏览器')">
            <button
              v-for="browser in browsers"
              :key="browser.id"
              type="button"
              class="browser-icon-btn"
              role="option"
              :aria-selected="selectedBrowserId === browser.id"
              :class="{
                on: selectedBrowserId === browser.id,
                disabled: !browser.installed,
              }"
              :disabled="!browser.installed"
              :title="browser.installed ? t(browser.name) : t('{name}（未安装）', { name: t(browser.name) })"
              @click="selectBrowser(browser)"
            >
              <img class="browser-icon" :src="browserIconSrc(browser)" alt="" />
            </button>
          </div>
          <p class="hint browser-selected">
            {{ t("当前：{name}", { name: t(selectedBrowserName) }) }}
          </p>
        </div>
        <h2>{{ t("搜索引擎快捷方式") }}</h2>
        <div class="list" v-for="(engine, index) in settings.search.engines" :key="index">
          <input :value="engine.prefix" @change="change(s => { s.search.engines[index].prefix = ($event.target as HTMLInputElement).value })" />
          <input :value="engine.name" @change="change(s => { s.search.engines[index].name = ($event.target as HTMLInputElement).value })" />
          <input :value="engine.url" @change="change(s => { s.search.engines[index].url = ($event.target as HTMLInputElement).value })" />
          <button class="text-btn" @click="change(s => { s.search.engines.splice(index, 1) })">{{ t("删除") }}</button>
        </div>
        <div class="row">
          <button class="ghost" @click="addEngine">{{ t("添加") }}</button>
          <button class="ghost" @click="resetEngines">{{ t("恢复默认") }}</button>
        </div>
        <p class="hint">{{ t("URL 模板必须包含 {q}。默认 :b 百度、:g Google。") }}</p>
      </section>

      <section v-else-if="pane === 'data'">
        <h2>{{ t("数据") }}</h2>
        <p class="hint">{{ t("数据是明文 JSON。便携模式在程序旁边的 data 目录，否则在 %APPDATA%\\DeskTidy\\。") }}</p>
        <div class="row">
          <button class="ghost" @click="api.openDataDir()">{{ t("打开数据目录") }}</button>
          <button class="ghost" @click="exportData">{{ t("导出数据") }}</button>
          <button class="ghost" @click="pickImport">{{ t("导入数据") }}</button>
        </div>
        <div class="block" style="margin-top: 22px">
          <h2>{{ t("备份") }}</h2>
          <p v-if="!backups.length" class="hint">{{ t("还没有自动备份。") }}</p>
          <div class="row" v-for="id in backups" :key="id">
            <span>{{ id }}</span>
            <button class="ghost" @click="restore(id)">{{ t("用这份备份恢复") }}</button>
          </div>
        </div>
      </section>

      <section v-else class="about-pane">
        <h2>{{ t("关于") }}</h2>
        <p>DeskTidy {{ version }}</p>
        <p class="hint">{{ t("一款 Windows 桌面收纳与快速启动工具。极简风，看着简单，用着也简单，不把简单的事情复杂化。") }}</p>
        <p class="hint">{{ t("本应用均按照个人习惯订制，如需订制修改，联系 michaellu2026@hotmail.com。") }}</p>
        <p class="hint">{{ starLine[0] }}<a class="star-link" href="#" @click.prevent="openRepo">Star ⭐</a>{{ starLine[1] }}</p>
        <div class="about-cat" aria-hidden="true">
          <svg class="about-cat-svg" viewBox="0 0 100 100" width="120" height="120">
            <path
              d="M62 88 C75 88 81 80 79 71 C77 63 72 60 76 54 C79 50 85 50 86 53 C87 55 83 57 81 56 C78 58 81 63 83 70 C86 81 79 92 62 91 Z"
              fill="#07080b"
            />
            <path
              d="M46 56 C44 63 42 70 43 78 C43 85 45 90 48 91 L60 91 C67 91 71 84 68 76 C65 69 61 64 59 56 Z"
              fill="#07080b"
            />
            <path d="M47 73 C46.5 80 47.5 86 48.5 90" fill="none" stroke="#1e2029" stroke-width="1.4" stroke-linecap="round" />
            <path d="M55.5 73 C55 80 54.5 86 54 90" fill="none" stroke="#1e2029" stroke-width="1.4" stroke-linecap="round" />
            <g transform="rotate(-11 50 42)">
              <path d="M26 44 Q18 44 13 48" fill="none" stroke="#07080b" stroke-width="1.3" stroke-linecap="round" />
              <path d="M26 47 Q19 48 14 53" fill="none" stroke="#07080b" stroke-width="1.2" stroke-linecap="round" />
              <path d="M27 50 Q21 52 17 57" fill="none" stroke="#07080b" stroke-width="1.1" stroke-linecap="round" />
              <path d="M74 44 Q82 44 87 48" fill="none" stroke="#07080b" stroke-width="1.3" stroke-linecap="round" />
              <path d="M74 47 Q81 48 86 53" fill="none" stroke="#07080b" stroke-width="1.2" stroke-linecap="round" />
              <path d="M73 50 Q79 52 83 57" fill="none" stroke="#07080b" stroke-width="1.1" stroke-linecap="round" />
              <path d="M27 36 C24 25 25 14 29 12 C34 11 41 18 45 24 Z" fill="#07080b" />
              <path d="M73 36 C76 25 75 14 71 12 C66 11 59 18 55 24 Z" fill="#07080b" />
              <path d="M29 33 C27.5 25 28.5 18 31 16.5 C34.5 16 39 21 41.5 25 Z" fill="#1b1c22" />
              <path d="M71 33 C72.5 25 71.5 18 69 16.5 C65.5 16 61 21 58.5 25 Z" fill="#1b1c22" />
              <ellipse cx="50" cy="41" rx="25" ry="19.5" fill="#07080b" />
              <g>
                <circle cx="39.5" cy="42.5" r="6.8" fill="#8ce84b" />
                <circle cx="40.6" cy="42.3" r="5.1" fill="#07080b" />
                <circle cx="42.3" cy="40.2" r="1.9" fill="#ffffff" />
                <circle cx="38.2" cy="44.8" r="0.9" fill="#ffffff" opacity="0.85" />
              </g>
              <g>
                <circle cx="60.5" cy="42.5" r="6.8" fill="#8ce84b" />
                <circle cx="59.4" cy="42.3" r="5.1" fill="#07080b" />
                <circle cx="61.2" cy="40.2" r="1.9" fill="#ffffff" />
                <circle cx="57.2" cy="44.8" r="0.9" fill="#ffffff" opacity="0.85" />
              </g>
            </g>
          </svg>
        </div>
      </section>
    </main>
    <div v-if="ui.toasts.length" class="toast">{{ ui.toasts[0].text }}</div>
    <div v-if="ui.dialog?.type === 'import'" class="dialog-mask">
      <div class="dialog" role="dialog">
        <h3>{{ t("导入数据") }}</h3>
        <label class="choice"><input type="radio" value="replace" v-model="importMode" />{{ t("替换（先自动备份）") }}</label>
        <label class="choice"><input type="radio" value="merge" v-model="importMode" />{{ t("合并") }}</label>
        <label class="choice"><input type="checkbox" v-model="importSettings" />{{ t("同时使用导入包里的设置") }}</label>
        <div class="actions">
          <button class="ghost" @click="ui.dialog = null; api.setBlur(false)">{{ t("取消") }}</button>
          <button class="primary" @click="runImport">{{ t("导入") }}</button>
        </div>
      </div>
    </div>
  </div>
</template>
