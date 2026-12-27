<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { LogicalPosition, LogicalSize } from "@tauri-apps/api/dpi";
import { getCurrentWindow, monitorFromPoint } from "@tauri-apps/api/window";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { api, assetUrl } from "@/ipc/client";
import { applyData, bindSync, bootStores } from "@/boot";
import { useSkin } from "@/composables/useSkin";
import { useI18n } from "@/shared/i18n";
import { matchesName } from "@/composables/usePinyin";
import { useDataStore, useSettingsStore, useUiStore } from "@/stores";
import { ACTION_LABELS, type UpdateInfo, type AppEntry, type Category, type Item, type MenuItemModel, type Page } from "@/shared/types";
import { iconLayoutMetrics, resolveIconGap, resolveIconPx } from "@/styles/skins";
import { useTexture } from "@/composables/useTexture";
import { captureHotkeyEvent, captureHotkeyKeyup, eventMatchesHotkey } from "@/shared/hotkeyCapture";
import AppearancePane from "@/components/AppearancePane.vue";

/** 外观吸附窗宽度（含与主面板间距） */
const APPEARANCE_DOCK_W = 372;

const { hasBg, scheduleProbe, glassBackdropDark } = useSkin({ probeGlassBackdrop: true });
const { t } = useI18n();
const data = useDataStore();
const settingsStore = useSettingsStore();
const ui = useUiStore();
const shellRef = ref<HTMLElement | null>(null);
const {
  style: textureStyle,
  glass: hasGlassTexture,
  filterId: glassFilterId,
  procedural: glassProcedural,
  divisor: glassDivisor,
  refresh: refreshTexture,
} = useTexture(shellRef);
watch(glassBackdropDark, () => refreshTexture());
const mirrorRows = ref<{ name: string; relativePath: string; isDir: boolean }[]>([]);
const appQuery = ref("");
const appHits = ref<{ name: string; kind: string; sourcePath: string | null; target: string | null; args: string; workingDir: string; aumid: string | null; iconHint?: string | null }[]>([]);
const appPicked = ref<string[]>([]);
const appError = ref("");
const broken = ref<Record<string, boolean>>({});
const pinned = ref(false);

/** 主面板是否正在显示：隐藏时，面板内的中键「打开父文件夹」、搜索栏快捷键、滚轮轮询都不生效 */
const panelShown = ref(false);
const themeMenuOpen = ref(false);
const boardMenuOpen = ref(false);
const appearanceDockOpen = ref(false);
/** 单行名称模式下，悬停图标时在标题栏显示全名 */
const hoverItemName = ref("");
let appearanceDockBusy = false;
/** 打开皮肤坞前主面板的逻辑坐标与尺寸，关闭时还原 */
let appearanceDockRestore: { x: number; y: number; w: number; h: number } | null = null;
const searchShown = ref(false);
const searchOpen = computed(() => searchShown.value);
let searchHideTimer: ReturnType<typeof setTimeout> | null = null;
function clearSearchHideTimer() {
  if (searchHideTimer) {
    clearTimeout(searchHideTimer);
    searchHideTimer = null;
  }
}
function closeSearch() {
  clearSearchHideTimer();
  searchShown.value = false;
  ui.query = "";
  (document.getElementById("search") as HTMLInputElement | null)?.blur();
}
/** 仅悬浮在眼睛上才展开搜索框（标题名不算） */
function onEyesEnter() {
  clearSearchHideTimer();
  hoverItemName.value = "";
  searchShown.value = true;
}
/**
 * 延迟后：焦点不在搜索框，且鼠标也不在眼睛 / 搜索框上 → 隐藏并清空。
 */
function tryHideSearch() {
  clearSearchHideTimer();
  searchHideTimer = setTimeout(() => {
    searchHideTimer = null;
    const eyes = document.querySelector(".cat-eyes");
    const drawer = document.querySelector(".search-drawer");
    const input = document.getElementById("search") as HTMLInputElement | null;
    if (eyes?.matches(":hover")) return;
    if (drawer?.matches(":hover")) return;
    if (input && document.activeElement === input) return;
    searchShown.value = false;
    ui.query = "";
  }, 180);
}
function onEyesLeave() {
  tryHideSearch();
}
function onSearchDrawerEnter() {
  clearSearchHideTimer();
}
function onSearchDrawerLeave() {
  tryHideSearch();
}
function onSearchBlur() {
  tryHideSearch();
}
const themeMode = computed<"light" | "dark" | "system">(() => settings.value?.appearance.theme ?? "system");

const settings = computed(() => settingsStore.settings);

/** 自动更新：有新版本时在右上角按钮左侧显示提醒图标 */
const updateInfo = ref<UpdateInfo | null>(null);
const updateBusy = ref(false);
let updateTimer: number | undefined;
let updateCheckedAt = 0;
const UPDATE_RECHECK_MS = 6 * 60 * 60 * 1000;
const autoUpdateOn = computed(() => settings.value?.general.autoUpdate !== false);
const updateAvailable = computed(() => autoUpdateOn.value && !!updateInfo.value?.newer);

async function checkUpdate(force = false) {
  if (!autoUpdateOn.value) {
    updateInfo.value = null;
    return;
  }
  if (!force && Date.now() - updateCheckedAt < UPDATE_RECHECK_MS) return;
  updateCheckedAt = Date.now();
  try {
    updateInfo.value = await api.updateCheck();
  } catch {
    // 网络不通等情况不打扰用户，下次呼出面板时再查
    updateCheckedAt = 0;
  }
}

function askUpdate() {
  const info = updateInfo.value;
  if (!info?.newer || updateBusy.value) return;
  ui.closeMenu();
  themeMenuOpen.value = false;
  boardMenuOpen.value = false;
  openDialog({ type: "update", version: info.latest });
}

async function confirmUpdate() {
  closeDialog();
  if (updateBusy.value) return;
  updateBusy.value = true;
  ui.toast(t("正在下载更新…"));
  try {
    const result = await api.updateInstall();
    if (result.action === "started") {
      await api.quitApp();
      return;
    }
  } catch (error) {
    ui.toast(String(error));
    const url = updateInfo.value?.releaseUrl;
    if (url) await api.openHttp(url).catch(() => undefined);
  } finally {
    updateBusy.value = false;
  }
}

watch(autoUpdateOn, (on) => {
  if (on) void checkUpdate(true);
  else updateInfo.value = null;
});
const itemNameSingle = computed(() => (settings.value?.appearance.itemNameLines ?? "multi") === "single");
watch(itemNameSingle, (on) => {
  if (!on) hoverItemName.value = "";
});
function onTileNameEnter(name: string) {
  if (searchShown.value) return;
  if (itemNameSingle.value) hoverItemName.value = name;
}
function onTileNameLeave() {
  hoverItemName.value = "";
}
const page = computed(() => data.pages.find((item) => item.id === ui.currentPageId) ?? data.pages[0]);
const pageTitle = computed(() => page.value?.name?.trim() || "");
const programTitle = computed(() => settings.value?.general.programName?.trim() || "Tidy");
/** 眼睛后方：分栏名；单行悬停时为「分栏 · 图标名」 */
const brandAfterEyes = computed(() => {
  const pageName = pageTitle.value;
  if (hoverItemName.value) {
    return pageName ? `${pageName} · ${hoverItemName.value}` : hoverItemName.value;
  }
  return pageName;
});
/** 文件夹同步面板，或开启了自动排列：图标密铺换行 */
const folderBoard = computed(() => !!page.value?.folderSyncPath || !!page.value?.autoArrange);
const boardItems = computed(() => visibleCategories.value.flatMap((category) => category.items));
const boardFlowRef = ref<HTMLElement | null>(null);
const boardFlowWidth = ref(0);
let boardFlowRo: ResizeObserver | null = null;
/** 多选：框选 / Ctrl 点选 */
const selectedIds = ref<string[]>([]);
const marquee = ref<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
let marqueeActive = false;

function isSelected(id: string) {
  return selectedIds.value.includes(id);
}
/** 中键模式为「打开父文件夹」且面板正在显示时，才在面板窗口内处理中键 */
function middleParentActive() {
  return panelShown.value && settings.value?.invoke.middleClick.mode === "parentFolder";
}
function onPanelMiddleDown(event: MouseEvent) {
  if (event.button !== 1 || !middleParentActive()) return;
  // 阻止 WebView 的中键自动滚动
  event.preventDefault();
  const target = event.target instanceof Element ? event.target : null;
  const hit = (target?.closest("[data-item-id]")
    ?? document.elementFromPoint(event.clientX, event.clientY)?.closest("[data-item-id]")) as HTMLElement | null;
  void openParentOfMiddleClick(hit?.dataset.itemId);
}
function onPanelMiddleAux(event: MouseEvent) {
  if (event.button !== 1 || !middleParentActive()) return;
  event.preventDefault();
}
function clearSelection() {
  selectedIds.value = [];
  ui.selectedId = "";
}
function selectOnly(id: string) {
  selectedIds.value = [id];
  ui.selectedId = id;
}

/** 中键「打开父文件夹」：优先光标下的图标，其次当前选中项 */
async function openParentOfMiddleClick(hitId?: string) {
  // 面板隐藏时不响应「打开父文件夹」
  if (!panelShown.value) return;
  let id = hitId?.trim() || "";
  if (!id) id = ui.selectedId;
  if (!id) {
    ui.toast(t("请先在面板中选中一个项目"));
    return;
  }
  selectOnly(id);
  try {
    await api.reveal(id);
  } catch (error) {
    ui.toast(String(error));
  }
}
function toggleSelect(id: string) {
  if (selectedIds.value.includes(id)) {
    selectedIds.value = selectedIds.value.filter((x) => x !== id);
  } else {
    selectedIds.value = [...selectedIds.value, id];
  }
  ui.selectedId = selectedIds.value[selectedIds.value.length - 1] ?? "";
}
function selectionRect() {
  const m = marquee.value;
  if (!m) return null;
  return {
    left: Math.min(m.x0, m.x1),
    top: Math.min(m.y0, m.y1),
    width: Math.abs(m.x1 - m.x0),
    height: Math.abs(m.y1 - m.y0),
  };
}
function hitTilesInMarquee() {
  const box = selectionRect();
  if (!box || box.width < 3 || box.height < 3) return [] as string[];
  const root = boardFlowRef.value?.closest(".content.board") ?? boardFlowRef.value;
  if (!root) return [];
  const ids: string[] = [];
  root.querySelectorAll<HTMLElement>("[data-item-id]").forEach((el) => {
    const r = el.getBoundingClientRect();
    const overlap =
      r.left < box.left + box.width &&
      r.left + r.width > box.left &&
      r.top < box.top + box.height &&
      r.top + r.height > box.top;
    if (overlap && el.dataset.itemId) ids.push(el.dataset.itemId);
  });
  return ids;
}
function startMarquee(event: PointerEvent) {
  if (event.button !== 0 || ui.editing || ui.mirror) return;
  const target = event.target as HTMLElement;
  if (target.closest(".tile, .cat-card, .cat-card-head, button, input, a, .mirror")) return;
  event.preventDefault();
  marqueeActive = true;
  marquee.value = { x0: event.clientX, y0: event.clientY, x1: event.clientX, y1: event.clientY };
  if (!event.ctrlKey && !event.metaKey) clearSelection();
  const onMove = (ev: PointerEvent) => {
    if (!marqueeActive || !marquee.value) return;
    marquee.value = { ...marquee.value, x1: ev.clientX, y1: ev.clientY };
  };
  const onUp = () => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onUp);
    if (!marqueeActive) return;
    marqueeActive = false;
    const hits = hitTilesInMarquee();
    marquee.value = null;
    if (!hits.length) return;
    if (event.ctrlKey || event.metaKey) {
      const set = new Set(selectedIds.value);
      for (const id of hits) set.add(id);
      selectedIds.value = [...set];
    } else {
      selectedIds.value = hits;
    }
    ui.selectedId = selectedIds.value[selectedIds.value.length - 1] ?? "";
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onUp);
}

function measureBoardFlow() {
  const el = boardFlowRef.value ?? (document.querySelector(".cat-flow") as HTMLElement | null);
  if (!el) return;
  boardFlowWidth.value = el.clientWidth;
}

/** 中文输入法常打出全角冒号，统一成半角再匹配 :b / :g */
function normalizeSearchQuery(raw: string) {
  return raw.trim().replace(/^：/, ":");
}

function isSearchEngineQuery(q: string) {
  const query = normalizeSearchQuery(q);
  if (!query) return false;
  return !!settings.value?.search.engines.some((engine) => query.startsWith(engine.prefix));
}

const visibleCategories = computed(() => {
  const current = page.value;
  if (!current) return [];
  const q = normalizeSearchQuery(ui.query);
  // :b / :g 等搜索引擎前缀：不做名称过滤，避免把「:b」当成拼音去匹配图标
  if (!q || isSearchEngineQuery(q)) return current.categories;
  const pinyin = settings.value?.search.pinyin !== false;
  return current.categories
    .map((category) => ({
      ...category,
      items: category.items.filter((item) => matchesName(item.name, q, pinyin)),
    }))
    .filter((category) => category.items.length > 0);
});

const searchMatches = computed(() => visibleCategories.value.flatMap((category) => category.items));

function pageMatchesQuery(target: Page, q: string) {
  const pinyin = settings.value?.search.pinyin !== false;
  return target.categories.some((category) =>
    category.items.some((item) => matchesName(item.name, q, pinyin)),
  );
}

/** 当前页没有命中时，自动切到第一个有结果的页面，并选中第一个匹配项 */
watch(
  () => ui.query,
  async (raw) => {
    const q = normalizeSearchQuery(raw);
    if (!q) return;
    if (isSearchEngineQuery(q)) return;
    const current = page.value;
    if (!(current && pageMatchesQuery(current, q))) {
      const hit = data.pages.find((item) => pageMatchesQuery(item, q));
      if (hit) {
        ui.currentPageId = hit.id;
        ui.mirror = null;
      }
    }
    await nextTick();
    const first = searchMatches.value[0];
    if (first) selectOnly(first.id);
    else clearSelection();
  },
);

const gridMetrics = computed(() => {
  const appearance = settings.value?.appearance ?? { iconSize: "medium", iconGap: "medium" };
  const m = iconLayoutMetrics(resolveIconPx(appearance), resolveIconGap(appearance));
  return { w: m.cell, h: m.tileH, gapX: m.gapX, gapY: m.gapY };
});

function flowCols() {
  const m = gridMetrics.value;
  const w = boardFlowWidth.value || 720;
  return Math.max(1, Math.floor((w + m.gapX) / (m.w + m.gapX)));
}

function layoutCategory(cat: Category, opts?: { pack?: boolean }) {
  const m = gridMetrics.value;
  const stepX = m.w + m.gapX;
  const stepY = m.h + m.gapY;
  const cols = flowCols();
  const pack = opts?.pack || folderBoard.value;
  const used = new Set<string>();
  const coords = new Map<string, { col: number; row: number }>();
  if (!pack) {
    for (const it of cat.items) {
      if (it.gridCol != null && it.gridRow != null) {
        coords.set(it.id, { col: it.gridCol, row: it.gridRow });
        used.add(`${it.gridCol},${it.gridRow}`);
      }
    }
  }
  let autoCol = 0;
  let autoRow = 0;
  for (const it of cat.items) {
    if (coords.has(it.id)) continue;
    while (used.has(`${autoCol},${autoRow}`)) {
      autoCol += 1;
      if (autoCol >= cols) {
        autoCol = 0;
        autoRow += 1;
      }
    }
    coords.set(it.id, { col: autoCol, row: autoRow });
    used.add(`${autoCol},${autoRow}`);
  }
  let maxRow = 0;
  for (const pos of coords.values()) {
    if (pos.row > maxRow) maxRow = pos.row;
  }
  const minH = Math.max(m.h, (maxRow + 1) * stepY);
  return { coords, stepX, stepY, minH, cols };
}

const dragTile = ref<{ item: Item; itemId: string; catId: string; col: number; row: number; x: number; y: number } | null>(null);
let justDraggedTile = false;

function startTileDrag(event: PointerEvent, item: Item, cat: Category) {
  if (event.button !== 0 || ui.editing) return;
  event.preventDefault();
  const startX = event.clientX;
  const startY = event.clientY;
  let active = false;
  const m = gridMetrics.value;
  const stepX = m.w + m.gapX;
  const stepY = m.h + m.gapY;

  const updateTarget = (cx: number, cy: number) => {
    const hit = document.elementFromPoint(cx, cy) as HTMLElement | null;
    const cardEl = hit?.closest(".cat-card[data-category-id]") as HTMLElement | null;
    if (cardEl) {
      const targetCatId = cardEl.getAttribute("data-category-id") ?? cat.id;
      const bodyEl = (cardEl.querySelector(".cat-card-body") as HTMLElement | null) ?? cardEl;
      const rect = bodyEl.getBoundingClientRect();
      const col = Math.max(0, Math.floor((cx - rect.left) / stepX));
      const row = Math.max(0, Math.floor((cy - rect.top) / stepY));
      dragTile.value = { item, itemId: item.id, catId: targetCatId, col, row, x: cx, y: cy };
      return;
    }
    const flowEl = (document.querySelector(".cat-flow") as HTMLElement | null) ?? (document.querySelector(".content.board") as HTMLElement | null);
    if (!flowEl) return;
    const rect = flowEl.getBoundingClientRect();
    const targetCatId = looseCat.value?.id ?? "__loose__";
    let col = Math.max(0, Math.floor((cx - rect.left) / stepX));
    let row = Math.max(0, Math.floor((cy - rect.top) / stepY));
    // 松散摆放时避开分类卡片，避免图标被分组框盖住
    const cats = currentCatRects();
    if (cats.length && cats.some((c) => rectsOverlap(looseCellRect(col, row), c, CAT_GAP))) {
      const clear = findLooseCellClearOfCats(col, row, new Set(), cats);
      col = clear.col;
      row = clear.row;
    }
    dragTile.value = { item, itemId: item.id, catId: targetCatId, col, row, x: cx, y: cy };
  };

  const onMove = (next: PointerEvent) => {
    if (!active && Math.hypot(next.clientX - startX, next.clientY - startY) > 6) {
      active = true;
      justDraggedTile = true;
    }
    if (active) updateTarget(next.clientX, next.clientY);
  };

  const originPos = layoutCategory(cat).coords.get(item.id);

  const onUp = async () => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onUp);
    const drop = dragTile.value;
    dragTile.value = null;
    if (active && drop) {
      let targetCatId = drop.catId;
      if (targetCatId === "__loose__") {
        const created = await ensureBoardCategory();
        if (!created) return;
        targetCatId = created;
      }
      let swapId: string | undefined;
      const targetCat = data.categoryOf(targetCatId)?.category;
      if (targetCat) {
        const map = layoutCategory(targetCat).coords;
        for (const [otherId, pos] of map.entries()) {
          if (otherId !== drop.itemId && pos.col === drop.col && pos.row === drop.row) {
            swapId = otherId;
            break;
          }
        }
      }
      try {
        applyData(await api.placeItem(drop.itemId, targetCatId, drop.col, drop.row, originPos?.col, originPos?.row, swapId));
        scheduleResolveBoard();
      } catch (error) {
        ui.toast(String(error));
      }
      window.setTimeout(() => {
        justDraggedTile = false;
      }, 60);
    }
  };

  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onUp);
}

// 分类拖动：原位保留半透明占位，鼠标处显示缩小的半透明缩略图；松手时挤进目标位置，挡路的分类被挤开
const catDrag = ref<{ id: string; name: string; icons: string[]; w: number; h: number; x: number; y: number } | null>(null);
const catSlot = ref<{ x: number; y: number; w: number; h: number } | null>(null);
const catPreview = ref<Map<string, { x: number; y: number }> | null>(null);
const CAT_GAP = 12;

// 无分类松散图标（隐藏分类）
const looseCat = computed<Category | null>(() => visibleCategories.value.find((c) => c.hidden) ?? null);

type BoardRect = { x: number; y: number; w: number; h: number };

function rectsOverlap(a: BoardRect, b: BoardRect, gap = CAT_GAP) {
  return a.x < b.x + b.w + gap && a.x + a.w + gap > b.x && a.y < b.y + b.h + gap && a.y + a.h + gap > b.y;
}

function snap16(n: number) {
  return Math.max(0, Math.round(n / 16) * 16);
}

function catBasePos(cat: Category, index: number) {
  if (cat.posX != null && cat.posY != null) return { x: cat.posX, y: cat.posY };
  // 默认按行排开；如果上面已有松散图标，初始排在它下面，但之后可以自由拖到面板任意位置
  const step = gridMetrics.value.w + 34;
  const loose = looseCat.value;
  const top = loose && loose.items.length ? layoutCategory(loose).minH + 24 : 0;
  return { x: index * step, y: top };
}

function catCardPos(cat: Category, index: number) {
  if (catDrag.value?.id !== cat.id) {
    const preview = catPreview.value?.get(cat.id);
    if (preview) return preview;
  }
  return catBasePos(cat, index);
}

function estimateCatSize(cat: Category) {
  const el = document.querySelector<HTMLElement>(`.cat-card[data-category-id="${cat.id}"]`);
  if (el) return { w: el.offsetWidth || 160, h: el.offsetHeight || 130 };
  const m = gridMetrics.value;
  const n = Math.max(1, cat.items.length);
  const cols = Math.min(n, Math.max(1, flowCols()));
  const rows = Math.ceil(n / cols);
  return { w: cols * (m.w + 10) + 24, h: 40 + rows * (m.h + 10) + 16 };
}

function catCanvasHeight(cats: Category[]) {
  const m = gridMetrics.value;
  const stepY = m.h + m.gapY;
  // 只有松散图标时按内容高度（去掉末行多余的行距），不再强制撑出滚动条
  let maxY = cats.some((c) => !c.hidden) ? 260 : 0;
  if (looseCat.value) {
    maxY = Math.max(maxY, layoutCategory(looseCat.value).minH - m.gapY);
  }
  if (dragTile.value && (dragTile.value.catId === "__loose__" || dragTile.value.catId === looseCat.value?.id)) {
    maxY = Math.max(maxY, (dragTile.value.row + 1) * stepY + 40);
  }
  cats
    .filter((c) => !c.hidden)
    .forEach((c, idx) => {
      const p = catCardPos(c, idx);
      const size = estimateCatSize(c);
      maxY = Math.max(maxY, p.y + size.h + 24);
    });
  return maxY;
}

// 计算把 dragId 放到 (x, y) 后，其余分类的新位置：挡路的分类向右或向下挤开
function canvasBases() {
  return visibleCategories.value
    .filter((c) => !c.hidden)
    .map((cat, idx) => ({ cat, base: catBasePos(cat, idx) }));
}

function squeezeLayout(dragId: string, x: number, y: number, w: number, h: number) {
  const rects = new Map<string, BoardRect>();
  for (const { cat, base } of canvasBases()) {
    if (cat.id === dragId) continue;
    const size = estimateCatSize(cat);
    rects.set(cat.id, { x: base.x, y: base.y, w: size.w, h: size.h });
  }
  const placed = new Map<string, BoardRect>();
  placed.set(dragId, { x, y, w, h });
  const queue: string[] = [dragId];
  let guard = 0;
  while (queue.length && guard < 400) {
    guard += 1;
    const cur = placed.get(queue.shift()!)!;
    for (const [id, rect] of rects) {
      if (placed.has(id) || !rectsOverlap(cur, rect)) continue;
      // 优先右移；若右移后仍与拖动块纵向大面积重叠且下方更空，则改下移
      let moved: BoardRect = { ...rect, x: snap16(cur.x + cur.w + CAT_GAP) };
      if (rectsOverlap(cur, moved)) {
        moved = { ...rect, x: snap16(rect.x), y: snap16(cur.y + cur.h + CAT_GAP) };
      }
      placed.set(id, moved);
      queue.push(id);
    }
  }
  return placed;
}

/** 松散图标格子对应的画布矩形 */
function looseCellRect(col: number, row: number): BoardRect {
  const m = gridMetrics.value;
  return {
    x: col * (m.w + m.gapX),
    y: row * (m.h + m.gapY),
    w: m.w,
    h: m.h,
  };
}

/** 当前所有可见分类卡片的占位矩形 */
function currentCatRects(excludeId?: string): BoardRect[] {
  return canvasBases()
    .filter(({ cat }) => cat.id !== excludeId)
    .map(({ cat, base }) => {
      const size = estimateCatSize(cat);
      return { x: base.x, y: base.y, w: size.w, h: size.h };
    });
}

/** 找一个不与任何分类卡片重叠的松散格子（从起点螺旋外扩） */
function findLooseCellClearOfCats(startCol: number, startRow: number, occupied: Set<string>, catRects: BoardRect[]) {
  const cols = flowCols();
  const maxR = 40;
  for (let r = 0; r <= maxR; r += 1) {
    for (let dy = -r; dy <= r; dy += 1) {
      for (let dx = -r; dx <= r; dx += 1) {
        if (Math.max(Math.abs(dx), Math.abs(dy)) !== r) continue;
        const col = Math.max(0, startCol + dx);
        const row = Math.max(0, startRow + dy);
        if (col >= cols && r === 0) continue;
        const key = `${col},${row}`;
        if (occupied.has(key)) continue;
        const cell = looseCellRect(col, row);
        if (catRects.some((c) => rectsOverlap(cell, c, CAT_GAP))) continue;
        return { col, row };
      }
    }
  }
  // 兜底：排到所有分类卡片下方
  let bottom = 0;
  for (const c of catRects) bottom = Math.max(bottom, c.y + c.h);
  const m = gridMetrics.value;
  const row = Math.max(0, Math.ceil((bottom + CAT_GAP) / (m.h + m.gapY)));
  return { col: Math.min(startCol, Math.max(0, cols - 1)), row };
}

let resolveBusy = false;

/** 消解：分类之间、分类与松散图标之间的重叠，并写回位置 */
async function resolveBoardCollisions() {
  if (resolveBusy || folderBoard.value || catDrag.value || dragTile.value) return;
  resolveBusy = true;
  try {
    await nextTick();
    measureBoardFlow();
    // —— 1) 分类卡片互不重叠 ——
    const bases = canvasBases();
    const order = bases.map(({ cat }) => cat.id);
    const placed = new Map<string, BoardRect>();
    for (const { cat, base } of bases) {
      const size = estimateCatSize(cat);
      let rect: BoardRect = { x: base.x, y: base.y, w: size.w, h: size.h };
      let guard = 0;
      while (guard < 80) {
        guard += 1;
        const hit = Array.from(placed.values()).find((other) => rectsOverlap(rect, other));
        if (!hit) break;
        // 先右移，仍重叠则下移到对方下方
        const right = { ...rect, x: snap16(hit.x + hit.w + CAT_GAP) };
        if (!Array.from(placed.values()).some((other) => rectsOverlap(right, other))) {
          rect = right;
          break;
        }
        rect = { ...rect, x: snap16(rect.x), y: snap16(hit.y + hit.h + CAT_GAP) };
      }
      placed.set(cat.id, rect);
    }
    for (const id of order) {
      const rect = placed.get(id);
      const old = bases.find((b) => b.cat.id === id)?.base;
      if (!rect || !old) continue;
      if (old.x === rect.x && old.y === rect.y) continue;
      applyData(await api.placeCategory(id, rect.x, rect.y));
    }

    // —— 2) 松散图标不得压在分类卡片下 ——
    const loose = looseCat.value;
    if (!loose || !loose.items.length) return;
    await nextTick();
    const catRects = currentCatRects();
    const layout = layoutCategory(loose);
    const occupied = new Set<string>();
    const moves: { id: string; col: number; row: number }[] = [];
    for (const item of loose.items) {
      const pos = layout.coords.get(item.id) ?? { col: 0, row: 0 };
      const cell = looseCellRect(pos.col, pos.row);
      const blocked = catRects.some((c) => rectsOverlap(cell, c, CAT_GAP)) || occupied.has(`${pos.col},${pos.row}`);
      if (!blocked) {
        occupied.add(`${pos.col},${pos.row}`);
        continue;
      }
      const next = findLooseCellClearOfCats(pos.col, pos.row, occupied, catRects);
      occupied.add(`${next.col},${next.row}`);
      if (next.col !== pos.col || next.row !== pos.row) {
        moves.push({ id: item.id, col: next.col, row: next.row });
      }
    }
    for (const move of moves) {
      applyData(await api.placeItem(move.id, loose.id, move.col, move.row));
    }
  } catch (error) {
    ui.toast(String(error));
  } finally {
    resolveBusy = false;
  }
}

function scheduleResolveBoard() {
  window.setTimeout(() => void resolveBoardCollisions(), 40);
}

function startCatDrag(event: PointerEvent, cat: Category, index: number) {
  if (event.button !== 0 || ui.editing || cat.hidden) return;
  if ((event.target as HTMLElement).closest(".tile, input, button")) return;
  event.preventDefault();
  const startX = event.clientX;
  const startY = event.clientY;
  const origin = catBasePos(cat, index);
  const cardEl = event.currentTarget as HTMLElement;
  const w = cardEl.offsetWidth || 160;
  const h = cardEl.offsetHeight || 130;
  const icons = cat.items.slice(0, 9).map((item) => iconOf(item)).filter((src): src is string => !!src);
  let active = false;

  const onMove = (next: PointerEvent) => {
    if (!active && Math.hypot(next.clientX - startX, next.clientY - startY) > 6) {
      active = true;
      catDrag.value = { id: cat.id, name: cat.name, icons, w, h, x: next.clientX, y: next.clientY };
    }
    if (!active) return;
    catDrag.value = { ...catDrag.value!, x: next.clientX, y: next.clientY };
    const tx = Math.max(0, Math.round((origin.x + (next.clientX - startX)) / 16) * 16);
    const ty = Math.max(0, Math.round((origin.y + (next.clientY - startY)) / 16) * 16);
    catSlot.value = { x: tx, y: ty, w, h };
    const layout = squeezeLayout(cat.id, tx, ty, w, h);
    layout.delete(cat.id);
    catPreview.value = new Map(Array.from(layout, ([id, r]) => [id, { x: r.x, y: r.y }] as [string, { x: number; y: number }]));
  };

  const onUp = async () => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onUp);
    const slot = catSlot.value;
    const wasActive = active;
    active = false;
    catDrag.value = null;
    catSlot.value = null;
    if (!wasActive || !slot) {
      catPreview.value = null;
      return;
    }
    // 松手：挤进目标位置，只提交位置变化的分类
    const layout = squeezeLayout(cat.id, slot.x, slot.y, slot.w, slot.h);
    const bases = new Map(canvasBases().map(({ cat: c, base }) => [c.id, base]));
    try {
      for (const [id, rect] of layout) {
        const old = bases.get(id);
        if (old && old.x === rect.x && old.y === rect.y) continue;
        applyData(await api.placeCategory(id, rect.x, rect.y));
      }
      scheduleResolveBoard();
    } catch (error) {
      ui.toast(String(error));
    } finally {
      catPreview.value = null;
    }
  };

  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onUp);
}

const unlisteners: UnlistenFn[] = [];
let disposed = false;
let lastDropSig = "";
let lastDropTime = 0;

function clearPanelListeners() {
  const prev = (window as unknown as { __desktidyPanelOff?: UnlistenFn[] }).__desktidyPanelOff;
  if (prev) {
    for (const off of prev.splice(0)) off();
  }
  for (const off of unlisteners.splice(0)) off();
}

onMounted(async () => {
  disposed = false;
  clearPanelListeners();
  await bootStores();
  await bindSync();
  if (disposed) return;
  const offs = await Promise.all([
    listen<{ paths: string[]; apps?: AppEntry[]; x: number; y: number }>("drop:files", async (event) => {
      const paths = event.payload.paths ?? [];
      const apps = event.payload.apps ?? [];
      const sig = [...paths, ...apps.map((app) => app.aumid || app.name)].join("|");
      const now = Date.now();
      if (sig === lastDropSig && now - lastDropTime < 600) return;
      lastDropSig = sig;
      lastDropTime = now;
      // 先按当前画面算落点，再创建分类，避免空面板补分类后坐标原点变了
      const dropAt = folderBoard.value ? null : looseDropCell(event.payload.x, event.payload.y);
      const categoryId = await resolveDropCategory(event.payload.x, event.payload.y);
      clearDrop();
      if (!categoryId) {
        ui.toast(t("先添加一个启动板，再把快捷方式拖进来"));
        return;
      }
      await addDropped(paths, apps, categoryId, dropAt);
    }),
    listen<{ x: number; y: number }>("drop:hover", (event) => highlightDrop(event.payload.x, event.payload.y)),
    listen("drop:leave", () => clearDrop()),
    listen<{ itemId: string }>("folder_mirror:updated", () => {
      if (ui.mirror) void loadMirror();
    }),
    listen<{ locked: boolean }>("panel:lock", (event) => {
      pinned.value = event.payload.locked;
    }),
    listen("settings:changed", () => scheduleProbe(120)),
    listen("explorer:add", () => void takeExplorerAdd()),
    listen("panel:shown", () => {
      panelShown.value = true;
      void checkUpdate();
      scheduleProbe(160);
      void syncFolderPageIfNeeded();
    }),
    listen("panel:focus-search", () => {
      openSearchBox();
    }),
    // 主面板被隐藏时（热键 / 失焦等）收起皮肤吸附，下次呼出不再带着打开状态
    listen("panel:hidden", () => {
      panelShown.value = false;
      if (appearanceDockOpen.value) void closeAppearanceDock();
    }),
  ]);
  void getCurrentWindow().isVisible().then((visible) => {
    panelShown.value = visible;
  }).catch(() => undefined);
  scheduleProbe(250);
  void checkUpdate(true);
  updateTimer = window.setInterval(() => void checkUpdate(), UPDATE_RECHECK_MS);
  if (disposed) {
    for (const off of offs) off();
    return;
  }
  void takeExplorerAdd();
  unlisteners.push(...offs);
  (window as unknown as { __desktidyPanelOff?: UnlistenFn[] }).__desktidyPanelOff = [...offs];
  window.addEventListener("keydown", onKey);
  // 中键「打开父文件夹」只在面板窗口内接收，不安装全局鼠标钩子；面板外的中键照常交给其他程序
  window.addEventListener("mousedown", onPanelMiddleDown, true);
  window.addEventListener("auxclick", onPanelMiddleAux, true);
  await nextTick();
  attachBoardFlowObserver();
  scheduleResolveBoard();
});

function attachBoardFlowObserver() {
  measureBoardFlow();
  if (typeof ResizeObserver === "undefined") return;
  boardFlowRo?.disconnect();
  boardFlowRo = new ResizeObserver(() => measureBoardFlow());
  if (boardFlowRef.value) boardFlowRo.observe(boardFlowRef.value);
}

watch(
  () =>
    [
      ui.currentPageId,
      folderBoard.value,
      looseCat.value?.items.length ?? 0,
      visibleCategories.value.filter((c) => !c.hidden).map((c) => `${c.id}:${c.items.length}:${c.posX ?? ""}:${c.posY ?? ""}`).join("|"),
    ] as const,
  async () => {
    await nextTick();
    attachBoardFlowObserver();
    scheduleResolveBoard();
  },
);
onUnmounted(() => {
  disposed = true;
  if (updateTimer !== undefined) window.clearInterval(updateTimer);
  boardFlowRo?.disconnect();
  boardFlowRo = null;
  clearPanelListeners();
  clearSearchHideTimer();
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("mousedown", onPanelMiddleDown, true);
  window.removeEventListener("auxclick", onPanelMiddleAux, true);
});

async function togglePin() {
  pinned.value = !pinned.value;
  await api.setPanelLock(pinned.value);
}

async function setTheme(mode: "light" | "dark" | "system") {
  themeMenuOpen.value = false;
  try {
    await settingsStore.patch((s) => {
      s.appearance.theme = mode;
      s.appearance.bgColor = null;
      const dark =
        mode === "dark" || (mode === "system" && (settingsStore.system?.dark ?? false));
      const accent = dark
        ? s.appearance.accentColorDark || s.appearance.accentColor
        : s.appearance.accentColorLight || s.appearance.accentColor;
      if (accent) s.appearance.accentColor = accent;
    });
  } catch (error) {
    ui.toast(String(error));
  }
}

function highlightDrop(x: number, y: number) {
  clearDrop();
  const hit = document.elementFromPoint(x, y);
  const catZone = hit?.closest(".cat-dropzone") ?? hit?.closest(".cat-section")?.querySelector(".cat-dropzone");
  if (catZone) {
    catZone.classList.add("drop");
  } else if (!document.querySelector(".cat-dropzone")) {
    document.querySelector(".board")?.classList.add("drop");
  }
  const pageId = hit?.closest("[data-page-id]")?.getAttribute("data-page-id");
  if (pageId && pageId !== page.value?.id) {
    window.setTimeout(() => {
      if (document.querySelector(".drop")) ui.currentPageId = pageId;
    }, 400);
  }
}
async function ensureBoardCategory() {
  const current = page.value;
  if (!current) return null;
  const existing = current.categories.find((category) => category.hidden);
  if (existing) return existing.id;
  applyData(await api.ensureDefaultCategory(current.id));
  return data.pageOf(current.id)?.categories.find((category) => category.hidden)?.id ?? null;
}
async function resolveDropCategory(x: number, y: number) {
  const hit = document.elementFromPoint(x, y);
  const catId = hit?.closest("[data-category-id]")?.getAttribute("data-category-id");
  if (catId) return catId;
  const pageId = hit?.closest("[data-page-id]")?.getAttribute("data-page-id");
  if (pageId) ui.currentPageId = pageId;
  return ensureBoardCategory();
}
function openBoardMenu(event: MouseEvent) {
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
  ui.menu = {
    x: Math.max(8, rect.right - 136),
    y: rect.bottom + 6,
    items: [
      { id: "open-settings", label: t("设置") },
      { id: "open-about", label: t("关于") },
      { id: "sep-quit", label: "", separator: true },
      { id: "quit-app", label: "", danger: true },
    ],
  };
}
async function importFolderAsPanel() {
  const picked = await open({ directory: true });
  if (typeof picked !== "string") return;
  try {
    measureBoardFlow();
    const result = await api.importFolder(picked, false);
    applyData(result.data);
    if (result.pageId) {
      ui.currentPageId = result.pageId;
      // 再按当前面板宽度密铺一次，保证「自动排列」从一开始就是勾选且生效
      applyData(await api.setPageAutoArrange(result.pageId, true, flowCols()));
    }
    if (result.failed[0]) ui.toast(result.failed[0].reason);
  } catch (error) {
    ui.toast(String(error));
  }
}
function clearDrop() {
  document.querySelectorAll(".drop").forEach((el) => el.classList.remove("drop"));
}

/** 把屏幕坐标换成松散图标格子。自动排列时不用。 */
function looseDropCell(x: number, y: number) {
  const m = gridMetrics.value;
  const stepX = m.w + m.gapX;
  const stepY = m.h + m.gapY;
  const flowEl = document.querySelector(".cat-flow") as HTMLElement | null;
  const boardEl = document.querySelector(".content.board") as HTMLElement | null;
  const originEl = flowEl ?? boardEl;
  if (!originEl) return { col: 0, row: 0 };
  const rect = originEl.getBoundingClientRect();
  // 还没有网格时，图标会落在内容区内边距之后，不能拿边框当原点
  let originX = rect.left;
  let originY = rect.top;
  if (!flowEl && boardEl) {
    const style = getComputedStyle(boardEl);
    originX += Number.parseFloat(style.paddingLeft) || 0;
    originY += Number.parseFloat(style.paddingTop) || 0;
  }
  let col = Math.max(0, Math.floor((x - originX) / stepX));
  let row = Math.max(0, Math.floor((y - originY) / stepY));
  const cats = currentCatRects();
  if (cats.length && cats.some((c) => rectsOverlap(looseCellRect(col, row), c, CAT_GAP))) {
    const occupied = new Set<string>();
    const loose = looseCat.value;
    if (loose) {
      for (const pos of layoutCategory(loose).coords.values()) occupied.add(`${pos.col},${pos.row}`);
    }
    const clear = findLooseCellClearOfCats(col, row, occupied, cats);
    col = clear.col;
    row = clear.row;
  }
  return { col, row };
}

/** 非自动排列时，把新拖入的图标放到落点；多个则从落点向右排开 */
async function placeDropped(items: Item[], categoryId: string, at: { col: number; row: number }) {
  const cat = data.categoryOf(categoryId)?.category;
  if (!cat?.hidden || folderBoard.value || !items.length) return;
  const wrap = Math.max(flowCols(), at.col + 1);
  let col = at.col;
  let row = at.row;
  for (const item of items) {
    applyData(await api.placeItem(item.id, categoryId, col, row));
    col += 1;
    if (col >= wrap) {
      col = 0;
      row += 1;
    }
  }
  scheduleResolveBoard();
}

async function addPaths(paths: string[], categoryId: string, at?: { col: number; row: number } | null) {
  await addDropped(paths, [], categoryId, at);
}

async function addDropped(
  paths: string[],
  apps: AppEntry[],
  categoryId: string,
  at?: { col: number; row: number } | null,
) {
  if (!paths.length && !apps.length) return;
  const cat = data.categoryOf(categoryId)?.category;
  const canPlace = !!at && !!cat?.hidden && !folderBoard.value;
  const wrap = canPlace && at ? Math.max(flowCols(), at.col + 1) : undefined;
  let placeAt = canPlace ? at : null;
  try {
    let latest = null as Awaited<ReturnType<typeof api.addPaths>>["data"] | null;
    if (paths.length) {
      const result = await api.addPaths(paths, categoryId, false, placeAt, wrap);
      latest = result.data;
      if (result.failed.length) {
        const dup = result.failed.filter((row) => row.reason.includes("已经"));
        if (dup.length && confirm(`${dup.map((row) => row.reason).join("\n")}\n${t("仍然添加？")}`)) {
          const again = await api.addPaths(dup.map((row) => row.path), categoryId, true, placeAt, wrap);
          latest = again.data;
        } else if (!dup.length) {
          ui.toast(result.failed[0].reason);
        }
      }
      if (placeAt && result.added.length) {
        let col = placeAt.col + result.added.length;
        let row = placeAt.row;
        const w = wrap ?? Math.max(flowCols(), placeAt.col + 1);
        while (col >= w) {
          col -= w;
          row += 1;
        }
        placeAt = { col, row };
      }
    }
    if (apps.length) {
      const result = await api.addApps(apps, categoryId, placeAt, wrap);
      latest = result.data;
      if (result.failed.length) ui.toast(result.failed[0].reason);
    }
    if (latest) applyData(latest);
  } catch (error) {
    ui.toast(String(error));
  }
}

async function dragWindow(event: PointerEvent) {
  if ((event.target as HTMLElement).closest("button, input")) return;
  await getCurrentWindow().startDragging();
  // 拖完后重采周围桌面亮度，换字色
  scheduleProbe(180);
}
async function hide() {
  if (appearanceDockOpen.value) await closeAppearanceDock();
  await api.hidePanel();
}
async function openSettings(tab?: string) {
  await api.openSettings(tab);
}

async function toggleAppearanceDock() {
  if (appearanceDockOpen.value) return closeAppearanceDock();
  return openAppearanceDock();
}

async function openAppearanceDock() {
  boardMenuOpen.value = false;
  themeMenuOpen.value = false;
  ui.closeMenu();
  if (appearanceDockOpen.value || appearanceDockBusy) return;
  appearanceDockBusy = true;
  try {
    const win = getCurrentWindow();
    // 挂起几何持久化：皮肤坞临时加宽/挪位不能写进已保存尺寸
    await api.setGeomPersist(true);
    const factor = await win.scaleFactor();
    // 与 Rust set_size / Resized 一致，用客户区内尺寸，避免 outer 阴影把窗体越撑越大
    const size = await win.innerSize();
    const pos = await win.outerPosition();
    const w = size.width / factor;
    const h = size.height / factor;
    appearanceDockRestore = { x: pos.x / factor, y: pos.y / factor, w, h };
    const newW = w + APPEARANCE_DOCK_W;
    // 主面板 + 皮肤面板总宽，在当前显示器工作区居中
    let newX = Math.max(8, appearanceDockRestore.x - APPEARANCE_DOCK_W / 2);
    let newY = appearanceDockRestore.y;
    const cx = pos.x + size.width / 2;
    const cy = pos.y + size.height / 2;
    const monitor = await monitorFromPoint(cx, cy);
    if (monitor?.workArea) {
      const margin = 8;
      const workLeft = monitor.workArea.position.x / factor;
      const workTop = monitor.workArea.position.y / factor;
      const workW = monitor.workArea.size.width / factor;
      const workH = monitor.workArea.size.height / factor;
      newX = workLeft + (workW - newW) / 2;
      newY = workTop + (workH - h) / 2;
      const minX = workLeft + margin;
      const maxX = Math.max(minX, workLeft + workW - margin - newW);
      const minY = workTop + margin;
      const maxY = Math.max(minY, workTop + workH - margin - h);
      newX = Math.min(maxX, Math.max(minX, newX));
      newY = Math.min(maxY, Math.max(minY, newY));
    }
    appearanceDockOpen.value = true;
    await nextTick();
    await win.setSize(new LogicalSize(newW, h));
    await win.setPosition(new LogicalPosition(newX, newY));
  } catch (error) {
    appearanceDockOpen.value = false;
    appearanceDockRestore = null;
    await api.setGeomPersist(false).catch(() => undefined);
    ui.toast(String(error));
  } finally {
    appearanceDockBusy = false;
  }
}

async function closeAppearanceDock() {
  if (!appearanceDockOpen.value || appearanceDockBusy) return;
  appearanceDockBusy = true;
  try {
    const win = getCurrentWindow();
    const restore = appearanceDockRestore;
    appearanceDockOpen.value = false;
    await nextTick();
    if (restore) {
      await win.setSize(new LogicalSize(restore.w, restore.h));
      await win.setPosition(new LogicalPosition(restore.x, restore.y));
    } else {
      const factor = await win.scaleFactor();
      const size = await win.innerSize();
      const w = size.width / factor;
      const h = size.height / factor;
      await win.setSize(new LogicalSize(Math.max(420, w - APPEARANCE_DOCK_W), h));
    }
  } catch (error) {
    ui.toast(String(error));
  } finally {
    appearanceDockRestore = null;
    appearanceDockBusy = false;
    // 稍等 Resized 落地后再恢复持久化，避免异步事件把临时尺寸写回去
    window.setTimeout(() => {
      void api.setGeomPersist(false);
    }, 120);
  }
}

function selectPage(id: string) {
  ui.currentPageId = id;
  ui.mirror = null;
  clearSelection();
}

async function syncFolderPageIfNeeded(pageId?: string) {
  const id = pageId ?? ui.currentPageId;
  const target = data.pages.find((p) => p.id === id);
  if (!target?.folderSyncPath) return;
  try {
    applyData(await api.syncFolderPage(id));
  } catch (error) {
    ui.toast(String(error));
  }
}

watch(
  () => ui.currentPageId,
  (id) => {
    hoverItemName.value = "";
    if (id) void syncFolderPageIfNeeded(id);
  },
);

function startEdit(editing: { kind: "page" | "category" | "item"; id: string; name: string }) {
  ui.editing = editing;
  void nextTick(() => {
    const input = document.querySelector("input.rename") as HTMLInputElement | null;
    input?.focus();
    input?.select();
  });
}

async function createPage() {
  const next = await api.createPage();
  applyData(next);
  const created = next.pages[next.pages.length - 1];
  ui.currentPageId = created.id;
  startEdit({ kind: "page", id: created.id, name: created.name });
}

let justCommittedEdit = false;
async function commitEdit() {
  const editing = ui.editing;
  if (!editing) return;
  ui.editing = null;
  justCommittedEdit = true;
  window.setTimeout(() => {
    justCommittedEdit = false;
  }, 220);
  if (editing.kind === "page") applyData(await api.renamePage(editing.id, editing.name));
  if (editing.kind === "category") applyData(await api.renameCategory(editing.id, editing.name));
  if (editing.kind === "item") applyData(await api.updateItem({ id: editing.id, name: editing.name }));
}

function openMenu(event: MouseEvent, items: MenuItemModel[]) {
  event.preventDefault();
  const height = items.reduce((sum, item) => sum + (item.separator ? 9 : 30), 12);
  ui.menu = {
    x: Math.min(event.clientX, Math.max(8, window.innerWidth - 220)),
    y: Math.min(event.clientY, Math.max(8, window.innerHeight - height)),
    items,
  };
}
function tabsMenu(event: MouseEvent) {
  openMenu(event, [
    { id: "add-board", label: t("＋  添加面板") },
    { id: "add-folder-panel", label: t("＋  添加文件夹") },
  ]);
}
function pageMenu(event: MouseEvent, item: Page) {
  ui.currentPageId = item.id;
  const autoOn = !!(item.autoArrange || item.folderSyncPath);
  openMenu(event, [
    { id: "auto-arrange", label: t("自动排列"), checked: autoOn },
    { id: "sep-page", label: "", separator: true },
    { id: "rename", label: t("重命名") },
    { id: "up", label: t("上移") },
    { id: "down", label: t("下移") },
    { id: "delete", label: t("删除"), danger: true, disabled: data.pages.length <= 1 },
  ]);
  ui.dialog = { type: "page-menu", pageId: item.id };
}
function categoryMenu(event: MouseEvent, category: Category) {
  openMenu(event, addItems(category.id).concat([
    { id: "new-cat", label: t("新建分类") },
    { id: "rename-cat", label: t("重命名分类") },
    { id: "fold", label: category.collapsed ? t("展开") : t("折叠") },
    { id: "delete-cat", label: t("删除分类"), danger: true },
  ]));
  ui.dialog = { ...(ui.dialog ?? {}), menuCategory: category.id };
}
function itemMenu(event: MouseEvent, item: Item) {
  if (!isSelected(item.id)) selectOnly(item.id);
  else ui.selectedId = item.id;
  const multi = selectedIds.value.length > 1 && isSelected(item.id);
  if (multi) {
    openMenu(event, [
      { id: "move", label: t("移动到分类") },
      { id: "sep", label: "", separator: true },
      { id: "remove", label: t("从面板移除"), danger: true },
    ]);
    return;
  }
  const canAdmin = item.type === "app" || item.type === "shortcut" || item.type === "file";
  const hasPath = !!(item.sourcePath || item.target);
  openMenu(event, [
    { id: "open", label: t("打开") },
    { id: "admin", label: t("以管理员身份运行"), disabled: !canAdmin },
    { id: "reveal", label: t("打开文件所在位置"), disabled: !hasPath || item.type === "url" },
    { id: "copy", label: t("复制路径"), disabled: !hasPath && !item.url },
    { id: "rename-item", label: t("重命名") },
    { id: "props", label: t("编辑属性…") },
    { id: "move", label: t("移动到分类") },
    { id: "hotkey", label: t("设置快捷键…") },
    { id: "sep", label: "", separator: true },
    { id: "remove", label: t("从面板移除"), danger: true },
  ]);
}
function addItems(categoryId: string): MenuItemModel[] {
  return [
    { id: "add-file", label: t("添加文件…") },
    { id: "add-folder", label: t("添加文件夹…") },
    { id: "add-url", label: t("添加网址…") },
    { id: "add-apps", label: t("从应用库添加…") },
    { id: "add-action", label: t("添加系统操作") },
    { id: "add-mirror", label: t("添加实时文件夹…") },
  ].map((item) => ({ ...item, id: `${item.id}:${categoryId}` }));
}
function blankMenu(event: MouseEvent) {
  if ((event.target as HTMLElement).closest(".tile, .section-head, .nav-item")) return;
  if (selectedIds.value.length > 1) {
    openMenu(event, [
      { id: "move", label: t("移动到分类") },
      { id: "sep", label: "", separator: true },
      { id: "remove", label: t("从面板移除"), danger: true },
    ]);
    return;
  }
  clearSelection();
  openMenu(event, [
    { id: "new-cat", label: t("新建分类") },
    { id: "paste", label: t("粘贴") },
  ]);
}

async function runMenu(id: string) {
  if (id === "add-board") {
    ui.menu = null;
    return createPage();
  }
  if (id === "add-folder-panel") {
    ui.menu = null;
    return importFolderAsPanel();
  }
  if (id === "open-skin") {
    ui.menu = null;
    return openAppearanceDock();
  }
  if (id === "open-settings") {
    ui.menu = null;
    return openSettings("general");
  }
  if (id === "open-about") {
    ui.menu = null;
    return openSettings("about");
  }
  if (id === "quit-app") {
    ui.menu = null;
    return api.quitApp();
  }
  const menuCategory = typeof ui.dialog?.menuCategory === "string" ? ui.dialog.menuCategory : page.value?.categories[0]?.id;
  const pageId = typeof ui.dialog?.pageId === "string" ? ui.dialog.pageId : page.value?.id;
  if (ui.dialog?.type === "page-menu") ui.dialog = null;
  ui.menu = null;
  if (id.startsWith("add-file:")) return pickFiles(id.split(":")[1], false);
  if (id.startsWith("add-folder:")) return pickFiles(id.split(":")[1], true);
  if (id.startsWith("add-url:")) return openDialog({ type: "url", categoryId: id.split(":")[1], url: "", name: "" });
  if (id.startsWith("add-apps:")) return openLibrary(id.split(":")[1]);
  if (id.startsWith("add-action:")) return openDialog({ type: "actions", categoryId: id.split(":")[1], picked: [] as string[] });
  if (id.startsWith("add-mirror:")) return pickMirror(id.split(":")[1]);
  if (id === "paste" || id.startsWith("paste:")) {
    try {
      const categoryId = id.startsWith("paste:") ? id.split(":")[1] : await ensureBoardCategory();
      if (categoryId) applyData((await api.paste(categoryId)).data);
    } catch (error) {
      ui.toast(String(error));
    }
    return;
  }
  if (id === "auto-arrange" && pageId) {
    try {
      const target = data.pages.find((p) => p.id === pageId);
      // 添加文件夹得到的面板：自动排列固定勾选，不可关掉
      if (target?.folderSyncPath) {
        if (!target.autoArrange) {
          measureBoardFlow();
          applyData(await api.setPageAutoArrange(pageId, true, flowCols()));
        }
        return;
      }
      measureBoardFlow();
      const next = !(target?.autoArrange ?? false);
      applyData(await api.setPageAutoArrange(pageId, next, flowCols()));
    } catch (error) {
      ui.toast(String(error));
    }
    return;
  }
  if (id === "rename" && pageId) {
    const found = data.pageOf(pageId);
    if (found) startEdit({ kind: "page", id: pageId, name: found.name });
  }
  if ((id === "up" || id === "down") && pageId) {
    const ids = data.pages.map((item) => item.id);
    const index = ids.indexOf(pageId);
    const swap = id === "up" ? index - 1 : index + 1;
    if (swap >= 0 && swap < ids.length) {
      [ids[index], ids[swap]] = [ids[swap], ids[index]];
      applyData(await api.reorderPages(ids));
    }
  }
  if (id === "delete" && pageId) return askDeletePage(pageId);
  if (id === "new-cat" && page.value) {
    openDialog({ type: "new-category", pageId: page.value.id, name: "" });
    nextTick(() => (document.querySelector(".dialog input") as HTMLInputElement | null)?.focus());
    return;
  }
  if (id === "rename-cat" && menuCategory) {
    const found = data.categoryOf(menuCategory);
    if (found) ui.editing = { kind: "category", id: menuCategory, name: found.category.name };
  }
  if (id === "fold" && menuCategory) {
    const found = data.categoryOf(menuCategory);
    if (found) applyData(await api.setCollapsed(menuCategory, !found.category.collapsed));
  }
  if (id === "delete-cat" && menuCategory) return askDeleteCategory(menuCategory);
  if (id === "open" && ui.selectedId) return activate(data.itemOf(ui.selectedId)?.item);
  if (id === "admin" && ui.selectedId) return activate(data.itemOf(ui.selectedId)?.item, true);
  if (id === "reveal" && ui.selectedId) await api.reveal(ui.selectedId);
  if (id === "copy" && ui.selectedId) ui.toast(t("已复制 {path}", { path: await api.copyPath(ui.selectedId) }));
  if (id === "rename-item" && ui.selectedId) {
    const found = data.itemOf(ui.selectedId);
    if (found) startEdit({ kind: "item", id: found.item.id, name: found.item.name });
  }
  if (id === "props" && ui.selectedId) {
    const found = data.itemOf(ui.selectedId);
    if (found) openProps(found.item);
  }
  if (id === "hotkey" && ui.selectedId) {
    const found = data.itemOf(ui.selectedId);
    if (found) openDialog({ type: "hotkey", itemId: found.item.id, name: found.item.name, hotkey: found.item.hotkey ?? "" });
  }
  if (id === "remove" && (selectedIds.value.length || ui.selectedId)) {
    const ids = selectedIds.value.length ? [...selectedIds.value] : [ui.selectedId];
    if (ids.length > 1) {
      openDialog({
        type: "remove",
        itemId: ids[0],
        itemIds: ids,
        name: t("{n} 个项目", { n: ids.length }),
      });
      return;
    }
    const found = data.itemOf(ids[0]);
    if (found) openDialog({ type: "remove", itemId: found.item.id, name: found.item.name });
  }
  if (id === "move" && (selectedIds.value.length || ui.selectedId)) {
    const ids = selectedIds.value.length ? [...selectedIds.value] : [ui.selectedId];
    openDialog({
      type: "move",
      itemId: ids[0],
      itemIds: ids,
      categoryId: page.value?.categories.find((item) => !item.items.some((entry) => entry.id === ids[0]))?.id ?? "",
    });
  }
}

function openDialog(value: Record<string, unknown>) {
  ui.dialog = value;
  void api.setBlur(true);
}
function closeDialog() {
  ui.dialog = null;
  ui.menu = null;
  void api.setBlur(false);
}

// 移动到分类：列出所有页面里的分类（排除项目当前所在的分类）
const moveTargets = computed(() => {
  const itemId = String(ui.dialog?.itemId ?? "");
  const current = itemId ? data.itemOf(itemId)?.category.id : undefined;
  const rows: { id: string; pageName: string; label: string }[] = [];
  for (const p of data.pages) {
    for (const c of p.categories) {
      if (c.id === current) continue;
      rows.push({ id: c.id, pageName: p.name, label: c.hidden ? t("无分类（面板）") : c.name });
    }
  }
  return rows;
});
// 资源管理器右键「添加到 Tidy」：取走待添加的路径，弹出选择分类的对话框
async function takeExplorerAdd() {
  let payload: { paths: string[]; apps: AppEntry[] } = { paths: [], apps: [] };
  try {
    payload = await api.explorerAddTake();
  } catch {
    return;
  }
  const paths = payload.paths ?? [];
  const apps = payload.apps ?? [];
  if (!paths.length && !apps.length) return;
  const existingPaths = ui.dialog?.type === "explorer-add" ? (ui.dialog.paths as string[]) : [];
  const existingApps = ui.dialog?.type === "explorer-add" ? ((ui.dialog.apps as AppEntry[]) ?? []) : [];
  const mergedPaths = [...existingPaths];
  for (const path of paths) if (!mergedPaths.includes(path)) mergedPaths.push(path);
  const mergedApps = [...existingApps];
  for (const app of apps) {
    if (!mergedApps.some((row) => (row.aumid && row.aumid === app.aumid) || row.name === app.name)) {
      mergedApps.push(app);
    }
  }
  if (existingPaths.length || existingApps.length) {
    ui.dialog = { ...ui.dialog, paths: mergedPaths, apps: mergedApps };
  } else {
    openDialog({ type: "explorer-add", paths: mergedPaths, apps: mergedApps });
  }
}

function baseName(path: string) {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

const explorerAddSummary = computed(() => {
  const paths = Array.isArray(ui.dialog?.paths) ? (ui.dialog!.paths as string[]) : [];
  const apps = Array.isArray(ui.dialog?.apps) ? (ui.dialog!.apps as AppEntry[]) : [];
  const names = [...paths.map(baseName), ...apps.map((app) => app.name)].slice(0, 3).join(", ");
  const count = paths.length + apps.length;
  return count > 3 ? t("{names} 等 {count} 项", { names, count }) : names;
});

const explorerAddTargets = computed(() => {
  const rows: { id: string; pageName: string; label: string }[] = [];
  const pages = [...data.pages].sort((a, b) => Number(b.id === ui.currentPageId) - Number(a.id === ui.currentPageId));
  for (const p of pages) {
    for (const c of p.categories) {
      rows.push({ id: c.id, pageName: p.name, label: c.hidden ? t("无分类（面板）") : c.name });
    }
  }
  return rows;
});

async function explorerAddTo(categoryId: string) {
  const paths = Array.isArray(ui.dialog?.paths) ? [...(ui.dialog!.paths as string[])] : [];
  const apps = Array.isArray(ui.dialog?.apps) ? [...(ui.dialog!.apps as AppEntry[])] : [];
  closeDialog();
  if (!paths.length && !apps.length) return;
  await addDropped(paths, apps, categoryId);
}

async function moveItemTo(categoryId: string) {
  const dialog = ui.dialog;
  const ids = Array.isArray(dialog?.itemIds)
    ? (dialog.itemIds as string[])
    : dialog?.itemId
      ? [String(dialog.itemId)]
      : selectedIds.value.length
        ? [...selectedIds.value]
        : [];
  closeDialog();
  if (!ids.length) return;
  const target = data.categoryOf(categoryId)?.category;
  try {
    let next = await api.load();
    for (const itemId of ids) {
      next = await api.moveItem(itemId, categoryId, target?.items.length ?? 0);
    }
    applyData(next);
    clearSelection();
  } catch (error) {
    ui.toast(String(error));
  }
}

async function pickFiles(categoryId: string, directory: boolean) {
  const picked = await open({ multiple: !directory, directory });
  if (!picked) return;
  const paths = Array.isArray(picked) ? picked : [picked];
  await addPaths(paths, categoryId);
}
async function pickMirror(categoryId: string) {
  const picked = await open({ directory: true });
  if (typeof picked === "string") applyData((await api.addMirror(picked, categoryId)).data);
}
async function openLibrary(categoryId: string) {
  appError.value = "";
  appHits.value = [];
  appPicked.value = [];
  openDialog({ type: "library", categoryId });
  try {
    appHits.value = await api.scanApps();
  } catch (error) {
    appError.value = String(error);
  }
}

async function activate(item?: Item, asAdmin = false) {
  if (!item) return;
  if (item.type === "folder_mirror") {
    ui.mirror = { itemId: item.id, path: "" };
    await loadMirror();
    return;
  }
  await doLaunch(item, asAdmin, false);
}
async function clickItem(item: Item, event: MouseEvent) {
  if (justDraggedTile || justCommittedEdit || ui.editing) return;
  if (event.ctrlKey || event.metaKey) {
    toggleSelect(item.id);
    return;
  }
  if (settings.value?.general.launchOn === "doubleClick" && event.detail < 2) {
    selectOnly(item.id);
    return;
  }
  selectOnly(item.id);
  await activate(item);
}
async function doLaunch(item: Item, asAdmin: boolean, confirmed: boolean) {
  const result = await api.launch(item.id, confirmed, asAdmin);
  if (result.status === "not_found") {
    broken.value = { ...broken.value, [item.id]: true };
    openDialog({ type: "missing", itemId: item.id, name: item.name });
  } else if (result.status === "need_confirm") {
    openDialog({ type: "confirm-action", itemId: item.id, message: result.message });
  } else if (result.status === "failed") ui.toast(result.message);
  else applyData(await api.load());
}

async function loadMirror() {
  if (!ui.mirror) return;
  mirrorRows.value = await api.listMirror(ui.mirror.itemId, ui.mirror.path);
}
async function openMirrorRow(row: { name: string; relativePath: string; isDir: boolean }) {
  if (!ui.mirror) return;
  if (row.isDir) {
    ui.mirror = { ...ui.mirror, path: row.relativePath };
    await loadMirror();
    return;
  }
  try {
    await api.openMirror(ui.mirror.itemId, row.relativePath);
    if (settings.value?.general.hidePanelAfterLaunch) await hide();
  } catch (error) {
    ui.toast(String(error));
  }
}

async function askDeletePage(id: string) {
  const found = data.pageOf(id);
  if (!found) return;
  if (data.pages.length <= 1) return ui.toast(t("至少要保留一个页面"));
  const empty = found.categories.every((category) => category.items.length === 0) && found.categories.length <= 1;
  if (empty) {
    applyData(await api.deletePage(id, "remove"));
    ui.currentPageId = data.pages[0]?.id ?? "";
    return;
  }
  openDialog({ type: "delete-page", pageId: id, strategy: "move", target: data.pages.find((item) => item.id !== id)?.id ?? "" });
}
async function askDeleteCategory(id: string) {
  const found = data.categoryOf(id);
  if (!found) return;
  if (found.category.items.length === 0) {
    applyData(await api.deleteCategory(id, "remove"));
    return;
  }
  const other = found.page.categories.find((category) => category.id !== id && !category.hidden);
  openDialog({ type: "delete-category", categoryId: id, strategy: other ? "move" : "remove", target: other?.id ?? "", canMove: !!other });
}

function openSearchBox() {
  clearSearchHideTimer();
  hoverItemName.value = "";
  searchShown.value = true;
  nextTick(() => {
    const input = document.getElementById("search") as HTMLInputElement | null;
    input?.focus();
    input?.select();
  });
}

function onKey(event: KeyboardEvent) {
  if (ui.editing) return;
  if (ui.dialog && event.key === "Escape") {
    closeDialog();
    return;
  }
  if (event.key === "Escape") {
    if (appearanceDockOpen.value) {
      void closeAppearanceDock();
      return;
    }
    if (searchShown.value || ui.query) closeSearch();
    else void hide();
    return;
  }
  const searchAccel = settings.value?.general.searchHotkey || "Ctrl+F";
  // 搜索栏快捷键只在面板显示时生效
  if (panelShown.value && eventMatchesHotkey(event, searchAccel)) {
    event.preventDefault();
    openSearchBox();
    return;
  }
  if (event.ctrlKey && event.key === "Tab") {
    event.preventDefault();
    const ids = data.pages.map((item) => item.id);
    const index = Math.max(0, ids.indexOf(ui.currentPageId));
    const next = event.shiftKey ? (index - 1 + ids.length) % ids.length : (index + 1) % ids.length;
    ui.currentPageId = ids[next] ?? ui.currentPageId;
    return;
  }
  const target = event.target as HTMLElement;
  if (target.tagName === "INPUT" || target.tagName === "TEXTAREA") {
    // 主搜索框已由 @keydown.enter 处理；对话框里的 .search 不要误触发
    return;
  }
  if (event.key === "Enter") void searchEnter();
  if (event.key === "F2" && ui.selectedId) {
    const found = data.itemOf(ui.selectedId);
    if (found) ui.editing = { kind: "item", id: found.item.id, name: found.item.name };
  }
  if (event.key === "Delete" && (selectedIds.value.length || ui.selectedId)) {
    const ids = selectedIds.value.length ? [...selectedIds.value] : [ui.selectedId];
    if (ids.length > 1) {
      openDialog({ type: "remove", itemId: ids[0], itemIds: ids, name: t("{n} 个项目", { n: ids.length }) });
    } else {
      const found = data.itemOf(ids[0]);
      if (found) openDialog({ type: "remove", itemId: found.item.id, name: found.item.name });
    }
  }
  if (event.key === "Escape" && (selectedIds.value.length || marquee.value)) {
    clearSelection();
    marquee.value = null;
  }
  if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)) {
    event.preventDefault();
    moveSelection(event.key.replace("Arrow", "").toLowerCase() as "left" | "right" | "up" | "down");
  }
}
async function searchEnter() {
  // 先固定关键字，避免回车关闭搜索框时把 query 清掉，误打开列表第一项（比如「此电脑」）
  const q = normalizeSearchQuery(ui.query);
  if (!q) return;
  const engine = settings.value?.search.engines.find((item) => q.startsWith(item.prefix));
  if (engine) {
    const keyword = q.slice(engine.prefix.length).trim();
    if (!keyword) {
      ui.toast(t("请在前缀后面输入关键词"));
      return;
    }
    if (!engine.url.includes("{q}")) {
      ui.toast(t("搜索引擎地址需要包含 {q}"));
      return;
    }
    try {
      await api.openHttp(
        engine.url.replaceAll("{q}", encodeURIComponent(keyword)),
        settings.value?.search.browser || "system",
      );
      closeSearch();
      if (settings.value?.general.hidePanelAfterLaunch) await hide();
    } catch (error) {
      ui.toast(String(error));
    }
    return;
  }
  const matches = searchMatches.value;
  const selected = ui.selectedId ? matches.find((item) => item.id === ui.selectedId) : undefined;
  const target = selected ?? matches[0];
  if (target) {
    await activate(target);
    closeSearch();
  } else {
    ui.toast(t("没有匹配的项目"));
  }
}
function moveSelection(dir: "left" | "right" | "up" | "down") {
  const nodes = [...document.querySelectorAll<HTMLElement>("[data-item-id]")];
  if (!nodes.length) return;
  const current = nodes.find((node) => node.dataset.itemId === ui.selectedId) ?? nodes[0];
  const rect = current.getBoundingClientRect();
  let best: HTMLElement | null = null;
  let score = Number.POSITIVE_INFINITY;
  for (const node of nodes) {
    if (node === current) continue;
    const box = node.getBoundingClientRect();
    const dx = box.left - rect.left;
    const dy = box.top - rect.top;
    if (dir === "left" && dx >= -4) continue;
    if (dir === "right" && dx <= 4) continue;
    if (dir === "up" && dy >= -4) continue;
    if (dir === "down" && dy <= 4) continue;
    const primary = dir === "left" || dir === "right" ? Math.abs(dx) : Math.abs(dy);
    const secondary = dir === "left" || dir === "right" ? Math.abs(dy) : Math.abs(dx);
    const next = primary + secondary * 2;
    if (next < score) {
      score = next;
      best = node;
    }
  }
  if (best?.dataset.itemId) selectOnly(best.dataset.itemId);
}

type BoardTile = { el: HTMLElement; id: string; x: number; y: number; h: number };

function layoutSortTiles(items: BoardTile[]) {
  if (!items.length) return [] as { el: HTMLElement; id: string }[];
  const rowSlop = Math.max(20, Math.min(...items.map((r) => r.h)) * 0.55);
  const sorted = [...items].sort((a, b) => {
    if (Math.abs(a.y - b.y) > rowSlop) return a.y - b.y;
    return a.x - b.x;
  });
  return sorted.map(({ el, id }) => ({ el, id }));
}

function tileFromEl(el: HTMLElement): BoardTile | null {
  const id = el.dataset.itemId;
  if (!id) return null;
  const r = el.getBoundingClientRect();
  return { el, id, x: r.left + r.width / 2, y: r.top + r.height / 2, h: r.height };
}

/**
 * 轮询顺序（以数据为准，避免散落图标因位置更靠上抢到分类前面）：
 * 1) 所有非隐藏分类：分类卡片先上后下、同行左→右；卡内图标按屏幕布局
 * 2) 最后才是分类外的散落图标（hidden 分类），同样按布局
 */
function boardTilesByLayout() {
  const root = document.querySelector(".content.board");
  const ordered: { el: HTMLElement; id: string }[] = [];
  const seen = new Set<string>();

  const cats = visibleCategories.value.filter((c) => !c.hidden && c.items.length);
  const catEntries = cats.map((cat, idx) => {
    const pos = catCardPos(cat, idx);
    return { cat, idx, x: pos.x, y: pos.y };
  });
  const catSlop = 48;
  catEntries.sort((a, b) => {
    if (Math.abs(a.y - b.y) > catSlop) return a.y - b.y;
    return a.x - b.x;
  });

  for (const { cat } of catEntries) {
    const cardEl = root?.querySelector<HTMLElement>(`.cat-card[data-category-id="${cat.id}"]`) ?? null;
    const tiles: BoardTile[] = [];
    for (const item of cat.items) {
      const el =
        cardEl?.querySelector<HTMLElement>(`[data-item-id="${CSS.escape(item.id)}"]`) ??
        root?.querySelector<HTMLElement>(`[data-item-id="${CSS.escape(item.id)}"]`) ??
        null;
      if (!el) continue;
      const tile = tileFromEl(el);
      if (tile) tiles.push(tile);
    }
    for (const tile of layoutSortTiles(tiles)) {
      if (seen.has(tile.id)) continue;
      seen.add(tile.id);
      ordered.push(tile);
    }
  }

  const loose = looseCat.value;
  if (loose?.items.length) {
    const tiles: BoardTile[] = [];
    for (const item of loose.items) {
      if (seen.has(item.id)) continue;
      const el = root?.querySelector<HTMLElement>(`[data-item-id="${CSS.escape(item.id)}"]`);
      // 只收分类外的散落图标
      if (!el || el.closest(".cat-card")) continue;
      const tile = tileFromEl(el);
      if (tile) tiles.push(tile);
    }
    for (const tile of layoutSortTiles(tiles)) {
      if (seen.has(tile.id)) continue;
      seen.add(tile.id);
      ordered.push(tile);
    }
  }

  return ordered;
}

function wheelPollMode(): "off" | "panel" | "icon" {
  const mode = settings.value?.general.wheelMode;
  if (mode === "off" || mode === "panel" || mode === "icon") return mode;
  return settings.value?.general.wheelSelect ? "icon" : "off";
}

/** 滚轮轮询：面板切换，或只切换选中不打开（顺序跟屏幕布局走） */
function onBoardWheel(event: WheelEvent) {
  if (!panelShown.value) return;
  const mode = wheelPollMode();
  if (mode === "off") return;
  if (ui.dialog || ui.menu || ui.mirror || searchShown.value || appearanceDockOpen.value) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest("input, textarea, .search-drawer, .menu, .dialog-mask, .appearance-dock")) return;
  const delta = event.deltaY !== 0 ? event.deltaY : event.deltaX;
  if (delta === 0) return;

  if (mode === "panel") {
    const ids = data.pages.map((item) => item.id);
    if (ids.length <= 1) return;
    event.preventDefault();
    const index = Math.max(0, ids.indexOf(ui.currentPageId));
    const next = delta > 0 ? (index + 1) % ids.length : (index - 1 + ids.length) % ids.length;
    const pageId = ids[next];
    if (pageId) selectPage(pageId);
    return;
  }

  const tiles = boardTilesByLayout();
  if (!tiles.length) return;
  event.preventDefault();
  let idx = tiles.findIndex((tile) => tile.id === ui.selectedId);
  if (idx < 0) idx = delta > 0 ? -1 : 0;
  const next = delta > 0 ? (idx + 1) % tiles.length : (idx - 1 + tiles.length) % tiles.length;
  const tile = tiles[next];
  if (!tile) return;
  selectOnly(tile.id);
  void nextTick(async () => {
    const el = tile.el.isConnected
      ? tile.el
      : document.querySelector<HTMLElement>(`.content.board [data-item-id="${tile.id}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "nearest", inline: "nearest" });
    // 光标跟随到图标中心，方便直接左键打开
    try {
      const glyph = el.querySelector(".glyph") as HTMLElement | null;
      const hit = (glyph ?? el).getBoundingClientRect();
      const win = getCurrentWindow();
      const factor = await win.scaleFactor();
      const pos = await win.innerPosition();
      const screenX = Math.round(pos.x + (hit.left + hit.width / 2) * factor);
      const screenY = Math.round(pos.y + (hit.top + hit.height / 2) * factor);
      await api.moveCursorTo(screenX, screenY);
    } catch {
      /* ignore */
    }
  });
}

const svgIcon = (body: string) =>
  `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48">${body}</svg>`)}`;

const ACTION_ICONS: Record<string, string> = {
  this_pc: svgIcon('<rect x="5" y="7" width="38" height="26" rx="3" fill="#2699fb"/><rect x="8" y="10" width="32" height="20" rx="1.5" fill="#4fc3f7"/><rect x="19" y="33" width="10" height="5" fill="#90a4ae"/><rect x="13" y="38" width="22" height="3" rx="1.5" fill="#b0bec5"/>'),
  control_panel: svgIcon('<rect x="6" y="8" width="36" height="32" rx="4" fill="#38a5ff"/><circle cx="18" cy="24" r="7" fill="#0d47a1"/><path d="M18 17v7h7a7 7 0 0 0-7-7z" fill="#ffca28"/><rect x="29" y="16" width="9" height="3" rx="1.5" fill="#fff"/><rect x="29" y="23" width="9" height="3" rx="1.5" fill="#fff"/><rect x="29" y="30" width="9" height="3" rx="1.5" fill="#fff"/>'),
  powershell: svgIcon('<path d="M10 9h31l-7 30H3z" fill="#2f6ce5"/><path d="M15 17l9 7-11 7" fill="none" stroke="#fff" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/><path d="M25 31h8" stroke="#fff" stroke-width="3.2" stroke-linecap="round"/>'),
  cmd: svgIcon('<rect x="5" y="8" width="38" height="32" rx="4" fill="#1e222a"/><rect x="5" y="8" width="38" height="7" rx="3" fill="#3b4252"/><path d="M12 22l6 4-6 4M22 30h8" fill="none" stroke="#fff" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>'),
  regedit: svgIcon('<g fill="#2196f3" stroke="#0d47a1" stroke-width="1"><rect x="10" y="24" width="10" height="10" rx="1.5"/><rect x="21" y="24" width="10" height="10" rx="1.5"/><rect x="10" y="13" width="10" height="10" rx="1.5"/><rect x="27" y="10" width="10" height="10" rx="1.5" transform="rotate(14 32 15)"/></g>'),
  notepad: svgIcon('<rect x="10" y="7" width="28" height="35" rx="4" fill="#4fc3f7"/><rect x="10" y="7" width="28" height="8" rx="3" fill="#0288d1"/><path d="M16 21h16M16 27h16M16 33h11" stroke="#01579b" stroke-width="2.6" stroke-linecap="round"/>'),
  calc: svgIcon('<rect x="10" y="5" width="28" height="38" rx="4" fill="#78909c"/><rect x="14" y="9" width="20" height="8" rx="2" fill="#cfd8dc"/><g fill="#eceff1"><rect x="14" y="21" width="5" height="5" rx="1"/><rect x="21.5" y="21" width="5" height="5" rx="1"/><rect x="14" y="28" width="5" height="5" rx="1"/><rect x="21.5" y="28" width="5" height="5" rx="1"/><rect x="14" y="35" width="5" height="5" rx="1"/><rect x="21.5" y="35" width="5" height="5" rx="1"/></g><rect x="29" y="21" width="5" height="19" rx="1.5" fill="#1e88e5"/>'),
  mspaint: svgIcon('<path d="M24 7C14 7 7 14.5 7 24s7.5 17 17 17c2.8 0 4.5-1.6 4.5-3.8 0-1-.4-1.9-1-2.6-.6-.7-.9-1.4-.9-2.2 0-1.6 1.3-2.8 2.9-2.8H33c4.8 0 8-3.4 8-8.2C41 13 33.5 7 24 7z" fill="#29b6f6"/><circle cx="15" cy="21" r="2.8" fill="#ef5350"/><circle cx="20" cy="14" r="2.8" fill="#ffca28"/><circle cx="29" cy="14" r="2.8" fill="#66bb6a"/><circle cx="34" cy="21" r="2.8" fill="#ab47bc"/>'),
  snipping: svgIcon('<rect x="8" y="8" width="28" height="28" rx="4" fill="#eceff1" stroke="#ff7043" stroke-width="2.5" stroke-dasharray="5 3"/><circle cx="29" cy="34" r="5" fill="none" stroke="#1e88e5" stroke-width="2.6"/><circle cx="19" cy="34" r="5" fill="none" stroke="#1e88e5" stroke-width="2.6"/><path d="M21 30L31 16M27 30L17 16" stroke="#607d8b" stroke-width="2.8" stroke-linecap="round"/>'),
  win_settings: svgIcon('<circle cx="24" cy="24" r="13" fill="none" stroke="#78909c" stroke-width="6" stroke-dasharray="6 4"/><circle cx="24" cy="24" r="9" fill="#90a4ae"/><circle cx="24" cy="24" r="5" fill="#1565c0"/>'),
  lock: svgIcon('<path d="M16 21v-6a8 8 0 0 1 16 0v6" fill="none" stroke="#ffa000" stroke-width="4" stroke-linecap="round"/><rect x="11" y="20" width="26" height="21" rx="5" fill="#ffb300"/><circle cx="24" cy="30" r="3" fill="#795548"/>'),
  shutdown: svgIcon('<circle cx="24" cy="24" r="18" fill="#e53935"/><path d="M17 17l14 14M31 17L17 31" stroke="#fff" stroke-width="4" stroke-linecap="round"/>'),
};

const FOLDER_ICON = svgIcon(
  '<path d="M8 12h12l4 4h16v22H8z" fill="#ffc107"/><path d="M8 16h32v22H8z" fill="#ffd54f"/>',
);

const propIconSrc = computed(() => {
  const dialog = ui.dialog;
  if (!dialog || dialog.type !== "props") return "";
  const iconPath = String(dialog.iconPath ?? "").trim();
  if (dialog.clearIcon || !iconPath) {
    const item = data.itemOf(String(dialog.itemId ?? ""))?.item;
    if (!item || item.customIcon) return "";
    return iconOf(item);
  }
  const preview = String(dialog.iconPreview ?? "").trim();
  if (preview) return assetUrl(preview);
  if (/\.(png|jpe?g|gif|webp|bmp|ico)$/i.test(iconPath)) return assetUrl(iconPath);
  const item = data.itemOf(String(dialog.itemId ?? ""))?.item;
  if (item && iconPath === (item.customIcon ?? "")) return iconOf(item);
  return "";
});

async function refreshPropIconPreview(path: string) {
  if (!ui.dialog || ui.dialog.type !== "props") return;
  const trimmed = path.trim();
  if (!trimmed || /\.(png|jpe?g|gif|webp|bmp|ico)$/i.test(trimmed)) {
    ui.dialog.iconPreview = "";
    return;
  }
  if (!/\.(exe|dll|lnk|icl|cpl|scr)$/i.test(trimmed)) {
    ui.dialog.iconPreview = "";
    return;
  }
  try {
    ui.dialog.iconPreview = await api.previewIcon(trimmed);
  } catch {
    ui.dialog.iconPreview = "";
  }
}

function iconOf(item: Item) {
  if (settingsStore.iconPaths[item.id]) return assetUrl(settingsStore.iconPaths[item.id]);
  if (item.type === "system_action" && item.actionId && ACTION_ICONS[item.actionId]) {
    return ACTION_ICONS[item.actionId];
  }
  // 系统图标尚未抽出时：文件夹先显示文件夹形，其它类型等 shell 图标，避免全员变成同一张灰纸
  if (item.type === "folder" || item.type === "folder_mirror") return FOLDER_ICON;
  return "";
}
function filteredApps() {
  const q = appQuery.value.trim().toLowerCase();
  return appHits.value.filter((item) => !q || item.name.toLowerCase().includes(q));
}

// 面板标签拖动：鼠标处出现跟随的标签缩略图，其他标签实时让位，松手后落到新位置
const tabDrag = ref<{ id: string; name: string; x: number; y: number } | null>(null);
const tabOrder = ref<string[] | null>(null);
let justDraggedTab = false;

const orderedPages = computed(() => {
  const order = tabOrder.value;
  if (!order) return data.pages;
  const map = new Map(data.pages.map((item) => [item.id, item]));
  return order.map((id) => map.get(id)).filter((item): item is Page => !!item);
});

function onTabClick(id: string) {
  if (justDraggedTab) return;
  selectPage(id);
}

function startTabDrag(event: PointerEvent, item: Page) {
  if (event.button !== 0 || ui.editing) return;
  if ((event.target as HTMLElement).closest("input")) return;
  const startX = event.clientX;
  const startY = event.clientY;
  const vertical = ["sidebar", "right"].includes(settings.value?.panel.pageNav ?? "top");
  let active = false;

  const onMove = (next: PointerEvent) => {
    if (!active && Math.hypot(next.clientX - startX, next.clientY - startY) > 6) {
      active = true;
      justDraggedTab = true;
      tabOrder.value = data.pages.map((p) => p.id);
    }
    if (!active) return;
    tabDrag.value = { id: item.id, name: item.name, x: next.clientX, y: next.clientY };
    const order = tabOrder.value;
    if (!order) return;
    const cur = order.indexOf(item.id);
    const pos = vertical ? next.clientY : next.clientX;
    const centers = order.map((id) => {
      const el = document.querySelector<HTMLElement>(`.tabs .tab[data-page-id="${id}"]`);
      if (!el) return 0;
      const rect = el.getBoundingClientRect();
      return vertical ? rect.top + rect.height / 2 : rect.left + rect.width / 2;
    });
    let target = cur;
    for (let i = cur + 1; i < order.length; i += 1) if (pos > centers[i]) target = i;
    for (let i = cur - 1; i >= 0; i -= 1) if (pos < centers[i]) target = i;
    if (target !== cur) {
      const nextOrder = order.slice();
      nextOrder.splice(cur, 1);
      nextOrder.splice(target, 0, item.id);
      tabOrder.value = nextOrder;
    }
  };

  const onUp = async () => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onUp);
    const order = tabOrder.value;
    tabDrag.value = null;
    if (!active || !order) {
      tabOrder.value = null;
      return;
    }
    const changed = order.some((id, i) => id !== data.pages[i]?.id);
    try {
      if (changed) applyData(await api.reorderPages(order));
    } catch (error) {
      ui.toast(String(error));
    } finally {
      tabOrder.value = null;
      window.setTimeout(() => (justDraggedTab = false), 60);
    }
  };

  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onUp);
}

let drag: { kind: "item" | "category"; id: string; x: number; y: number; moved: boolean } | null = null;
function pointerDown(event: PointerEvent) {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement;
  const handle = target.closest("[data-drag-category]") as HTMLElement | null;
  const itemEl = target.closest("[data-item-id]") as HTMLElement | null;
  if (handle?.dataset.dragCategory) drag = { kind: "category", id: handle.dataset.dragCategory, x: event.clientX, y: event.clientY, moved: false };
  else if (itemEl?.dataset.itemId) drag = { kind: "item", id: itemEl.dataset.itemId, x: event.clientX, y: event.clientY, moved: false };
  if (!drag) return;
  window.addEventListener("pointermove", pointerMove);
  window.addEventListener("pointerup", pointerUp);
  window.addEventListener("pointercancel", pointerUp);
}
function pointerMove(event: PointerEvent) {
  if (!drag) return;
  if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) > 4) drag.moved = true;
}
async function pointerUp(event: PointerEvent) {
  const current = drag;
  drag = null;
  window.removeEventListener("pointermove", pointerMove);
  window.removeEventListener("pointerup", pointerUp);
  window.removeEventListener("pointercancel", pointerUp);
  if (!current?.moved || !page.value) return;
  const el = document.elementFromPoint(event.clientX, event.clientY);
  if (current.kind === "category") {
    const target = el?.closest("[data-category-id]")?.getAttribute("data-category-id");
    if (!target || target === current.id) return;
    const ids = page.value.categories.map((item) => item.id);
    const from = ids.indexOf(current.id);
    const to = ids.indexOf(target);
    ids.splice(from, 1);
    ids.splice(to, 0, current.id);
    applyData(await api.reorderCategories(page.value.id, ids));
  }
  if (current.kind === "item") {
    const categoryId = el?.closest("[data-category-id]")?.getAttribute("data-category-id");
    if (!categoryId) return;
    const siblings = [...document.querySelectorAll<HTMLElement>(`[data-category-id="${categoryId}"] [data-item-id]`)];
    let index = siblings.findIndex((node) => node.contains(el) || node === el);
    if (index < 0) index = siblings.length;
    applyData(await api.moveItem(current.id, categoryId, index));
  }
}

async function saveUrl() {
  const dialog = ui.dialog;
  if (!dialog) return;
  const result = await api.addUrl(String(dialog.url ?? ""), String(dialog.categoryId), String(dialog.name ?? ""));
  applyData(result.data);
  if (result.failed.length) ui.toast(result.failed[0].reason);
  closeDialog();
}
async function saveActions() {
  const dialog = ui.dialog;
  if (!dialog) return;
  applyData((await api.addActions((dialog.picked as string[]) ?? [], String(dialog.categoryId))).data);
  closeDialog();
}
async function saveLibrary() {
  const dialog = ui.dialog;
  if (!dialog) return;
  const apps = appHits.value.filter((item) => appPicked.value.includes(item.aumid || item.sourcePath || item.name));
  applyData((await api.addApps(apps, String(dialog.categoryId))).data);
  closeDialog();
}
async function saveHotkey() {
  const dialog = ui.dialog;
  if (!dialog) return;
  try {
    await api.setHotkey({ itemId: String(dialog.itemId), accelerator: dialog.hotkey ? String(dialog.hotkey) : null });
    applyData(await api.load());
    closeDialog();
  } catch (error) {
    ui.toast(String(error));
  }
}
async function confirmRemove() {
  const dialog = ui.dialog;
  if (!dialog) return;
  const ids = Array.isArray(dialog.itemIds) ? (dialog.itemIds as string[]) : [String(dialog.itemId)];
  applyData(await api.removeItems(ids));
  clearSelection();
  closeDialog();
}
async function confirmDeletePage() {
  const dialog = ui.dialog;
  if (!dialog) return;
  applyData(await api.deletePage(String(dialog.pageId), String(dialog.strategy), dialog.strategy === "move" ? String(dialog.target) : undefined));
  ui.currentPageId = data.pages[0]?.id ?? "";
  closeDialog();
}
async function confirmNewCategory() {
  if (!ui.dialog || ui.dialog.type !== "new-category") return;
  const name = String(ui.dialog.name ?? "").trim();
  if (!name) {
    ui.toast(t("请输入分类名称"));
    return;
  }
  try {
    applyData(await api.createCategory(String(ui.dialog.pageId), name));
    closeDialog();
  } catch (error) {
    ui.toast(String(error));
  }
}

async function confirmDeleteCategory() {
  const dialog = ui.dialog;
  if (!dialog) return;
  applyData(await api.deleteCategory(String(dialog.categoryId), String(dialog.strategy), dialog.strategy === "move" ? String(dialog.target) : undefined));
  closeDialog();
}
function openProps(item: Item) {
  const path =
    item.type === "url" ? (item.url ?? "") : item.type === "store_app" ? (item.aumid ?? "") : (item.target ?? "");
  openDialog({
    type: "props",
    itemId: item.id,
    kind: item.type,
    name: item.name,
    path,
    sourcePath: item.sourcePath ?? "",
    args: item.args ?? "",
    workingDir: item.workingDir ?? "",
    runAsAdmin: item.runAsAdmin,
    iconPath: item.customIcon ?? "",
    iconPreview: "",
    clearIcon: false,
  });
}

function propKind() {
  return String(ui.dialog?.kind ?? "");
}

function propPathLabel() {
  const kind = propKind();
  if (kind === "url") return t("网址");
  if (kind === "store_app") return t("应用标识");
  if (kind === "folder" || kind === "folder_mirror") return t("文件夹路径");
  return t("目标路径");
}

function onPropIconInput() {
  if (!ui.dialog) return;
  ui.dialog.clearIcon = !String(ui.dialog.iconPath ?? "").trim();
  void refreshPropIconPreview(String(ui.dialog.iconPath ?? ""));
}

function resetPropIcon() {
  if (!ui.dialog) return;
  ui.dialog.iconPath = "";
  ui.dialog.iconPreview = "";
  ui.dialog.clearIcon = true;
}

async function browseProp(field: "path" | "sourcePath" | "workingDir" | "iconPath") {
  const dialog = ui.dialog;
  if (!dialog) return;
  const kind = String(dialog.kind ?? "");
  const directory = field === "workingDir" || (field === "path" && (kind === "folder" || kind === "folder_mirror"));
  const filters =
    field === "iconPath"
      ? [{ name: "图标", extensions: ["png", "jpg", "jpeg", "ico", "bmp", "gif", "webp", "tif", "tiff", "exe", "dll", "lnk"] }]
      : undefined;
  // 初始目录：文本框有内容时打开其所在文件夹，为空时打开默认工作目录
  let defaultPath: string | undefined;
  try {
    const dir = await api.browseInitialDir(
      String(dialog[field] ?? ""),
      String(dialog.workingDir ?? ""),
      String(dialog.path ?? ""),
      String(dialog.sourcePath ?? ""),
    );
    if (dir) defaultPath = dir;
  } catch {
    /* 取不到初始目录时交给系统默认 */
  }
  if (ui.dialog !== dialog) return;
  const picked = await api.withNativeDialog(() => open({ directory, multiple: false, filters, defaultPath }));
  if (typeof picked !== "string" || !ui.dialog) return;
  ui.dialog[field] = picked;
  if (field === "iconPath") {
    ui.dialog.clearIcon = false;
    void refreshPropIconPreview(picked);
  }
}

async function saveProperties() {
  const dialog = ui.dialog;
  if (!dialog || dialog.type !== "props") return;
  const id = String(dialog.itemId ?? "");
  const found = data.itemOf(id);
  if (!found) return;
  const item = found.item;
  const kind = item.type;
  const name = String(dialog.name ?? "").trim();
  if (!name) {
    ui.toast(t("请输入名称"));
    return;
  }
  const payload: Parameters<typeof api.updateItem>[0] = { id, name };
  if (kind === "url") {
    payload.url = String(dialog.path ?? "").trim();
  } else if (kind === "store_app") {
    payload.aumid = String(dialog.path ?? "").trim();
  } else if (kind !== "system_action") {
    payload.target = String(dialog.path ?? "").trim();
    if (kind === "folder" || kind === "folder_mirror") payload.sourcePath = payload.target;
    if (kind === "app" || kind === "shortcut" || kind === "file") {
      payload.sourcePath = String(dialog.sourcePath ?? "").trim();
      payload.args = String(dialog.args ?? "");
      payload.workingDir = String(dialog.workingDir ?? "").trim();
      payload.runAsAdmin = !!dialog.runAsAdmin;
    }
  }
  const iconPath = String(dialog.iconPath ?? "").trim();
  const prevIcon = item.customIcon ?? "";
  if (dialog.clearIcon || iconPath !== prevIcon) {
    if (!iconPath) payload.clearCustomIcon = true;
    else payload.customIcon = iconPath;
  }
  try {
    applyData(await api.updateItem(payload));
    if (
      (payload.clearCustomIcon && (kind === "system_action" || kind === "url"))
      || (kind === "url" && payload.url && payload.url !== (item.url ?? "") && !payload.customIcon)
    ) {
      settingsStore.clearIcon(id);
    }
    broken.value = { ...broken.value, [id]: false };
    closeDialog();
  } catch (error) {
    ui.toast(String(error));
  }
}

async function relocate() {
  const dialog = ui.dialog;
  if (!dialog) return;
  const picked = await open({ multiple: false });
  if (typeof picked === "string") {
    applyData(await api.updateItem({ id: String(dialog.itemId), target: picked, sourcePath: picked }));
    broken.value = { ...broken.value, [String(dialog.itemId)]: false };
    closeDialog();
  }
}
async function resolveNotice(file: string, action: string) {
  const payload = await api.resolveStartup(file, action);
  data.replace(payload.data);
  if (settingsStore.settings) Object.assign(settingsStore.settings, payload.settings);
  ui.notices = payload.notices;
  if (!payload.notices.length) closeDialog();
}
function togglePicked(key: string) {
  appPicked.value = appPicked.value.includes(key) ? appPicked.value.filter((item) => item !== key) : [...appPicked.value, key];
}
function toggleAction(id: string) {
  const picked = new Set((ui.dialog?.picked as string[]) ?? []);
  if (picked.has(id)) picked.delete(id);
  else picked.add(id);
  if (ui.dialog) ui.dialog = { ...ui.dialog, picked: [...picked] };
}
function captureHotkey(event: KeyboardEvent) {
  const result = captureHotkeyEvent(event);
  if (!result.ok) {
    if (result.reason) ui.toast(result.reason);
    return;
  }
  if (ui.dialog) ui.dialog = { ...ui.dialog, hotkey: result.accelerator };
}
function captureHotkeyUp(event: KeyboardEvent) {
  const result = captureHotkeyKeyup(event);
  if (result?.ok && ui.dialog) ui.dialog = { ...ui.dialog, hotkey: result.accelerator };
}
</script>

<template>
  <div class="panel-frame" :class="{ 'appearance-open': appearanceDockOpen }">
  <div
    ref="shellRef"
    class="shell"
    :class="{ 'has-bg': hasBg, 'has-texture': hasGlassTexture }"
    :data-item-name-lines="settings?.appearance.itemNameLines ?? 'multi'"
    @pointerdown="pointerDown"
    @click="ui.closeMenu(); themeMenuOpen = false; boardMenuOpen = false"
  >
    <!--
      过程化液态折射：Chromium backdrop-filter 会丢掉 feImage PNG，
      必须用 feFlood/Sobel 在滤镜内生成位移图（vantezzen / Aave）。
    -->
    <div class="shell-glass" aria-hidden="true">
      <!-- 液态内部明暗：有机光斑/暗部，不是均匀固态玻璃 -->
      <div class="shell-glass-liquid" aria-hidden="true"></div>
      <svg
        v-if="hasGlassTexture && glassProcedural"
        class="shell-glass-svg"
        width="0"
        height="0"
        aria-hidden="true"
      >
        <defs>
          <filter
            :id="glassFilterId"
            filterUnits="userSpaceOnUse"
            primitiveUnits="userSpaceOnUse"
            color-interpolation-filters="sRGB"
            :x="-40"
            :y="-40"
            :width="glassProcedural.width + 80"
            :height="glassProcedural.height + 80"
          >
            <feFlood flood-color="#000000" result="bg" />
            <feFlood
              flood-color="#ffffff"
              x="0"
              y="0"
              :width="glassProcedural.width"
              :height="glassProcedural.height"
              result="rect"
            />
            <feComposite in="rect" in2="bg" operator="over" result="mask" />
            <feGaussianBlur in="mask" :stdDeviation="Math.max(10, glassProcedural.edge * 3)" result="soft" />
            <feComponentTransfer in="soft" result="shape">
              <feFuncR type="linear" slope="40" intercept="-19.5" />
              <feFuncG type="linear" slope="40" intercept="-19.5" />
              <feFuncB type="linear" slope="40" intercept="-19.5" />
              <feFuncA type="linear" slope="0" intercept="1" />
            </feComponentTransfer>
            <feGaussianBlur in="shape" :stdDeviation="glassProcedural.edge" result="edgeSoft" />
            <feComponentTransfer in="edgeSoft" result="edge">
              <feFuncA type="linear" slope="0" intercept="1" />
            </feComponentTransfer>
            <feConvolveMatrix
              in="edge"
              order="3"
              kernelMatrix="1 0 -1 2 0 -2 1 0 -1"
              :divisor="glassDivisor"
              bias="0.5"
              preserveAlpha="true"
              edgeMode="duplicate"
              result="gx"
            />
            <feConvolveMatrix
              in="edge"
              order="3"
              kernelMatrix="1 2 1 0 0 0 -1 -2 -1"
              :divisor="glassDivisor"
              bias="0.5"
              preserveAlpha="true"
              edgeMode="duplicate"
              result="gy"
            />
            <feColorMatrix
              in="gx"
              type="matrix"
              values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0"
              result="r"
            />
            <feColorMatrix
              in="gy"
              type="matrix"
              values="0 0 0 0 0  1 0 0 0 0  0 0 0 0 0  0 0 0 1 0"
              result="g"
            />
            <feComposite in="r" in2="g" operator="arithmetic" k2="1" k3="1" result="map" />
            <feGaussianBlur in="SourceGraphic" :stdDeviation="glassProcedural.blur" result="blurred" />
            <feColorMatrix
              in="blurred"
              type="saturate"
              :values="String(glassProcedural.saturate)"
              result="source"
            />
            <feDisplacementMap
              in="source"
              in2="map"
              :scale="glassProcedural.scale"
              xChannelSelector="R"
              yChannelSelector="G"
              result="disp"
            />
            <feMerge>
              <feMergeNode in="disp" />
            </feMerge>
          </filter>
        </defs>
      </svg>
    </div>
    <header class="topbar" @pointerdown="dragWindow">
      <div class="brand-search" :class="{ open: searchOpen }">
        <div class="brand">
          <span class="brand-name brand-app">{{ programTitle }}</span>
          <svg
            class="cat-eyes"
            viewBox="0 0 44 16"
            width="44"
            height="16"
            aria-hidden="true"
            @pointerdown.stop
            @mouseenter="onEyesEnter"
            @mouseleave="onEyesLeave"
          >
            <g class="cat-eye">
              <path class="eye-shape" d="M2 4.5 C7.5 2.5 14.5 5.2 18.5 10.5 C13 12.6 5.5 11.2 2 4.5 Z" />
              <ellipse class="eye-pupil" cx="10.8" cy="7.9" rx="3.1" ry="3.1" />
              <circle class="eye-glint" cx="9.6" cy="6.6" r="0.85" />
            </g>
            <g class="cat-eye">
              <path class="eye-shape" d="M42 4.5 C36.5 2.5 29.5 5.2 25.5 10.5 C31 12.6 38.5 11.2 42 4.5 Z" />
              <ellipse class="eye-pupil" cx="33.2" cy="7.9" rx="3.1" ry="3.1" />
              <circle class="eye-glint" cx="32.0" cy="6.6" r="0.85" />
            </g>
          </svg>
          <span
            v-if="!searchOpen && brandAfterEyes"
            class="brand-name brand-page"
            :class="{ 'brand-hover-name': !!hoverItemName }"
            :title="brandAfterEyes"
          >{{ brandAfterEyes }}</span>
        </div>
        <div
          class="search-drawer"
          @mouseenter="onSearchDrawerEnter"
          @mouseleave="onSearchDrawerLeave"
        >
          <input
            id="search"
            class="search"
            v-model="ui.query"
            :placeholder="t('panel.searchPlaceholder')"
            @keydown.enter.prevent.stop="searchEnter"
            @keydown.esc.prevent.stop="closeSearch()"
            @blur="onSearchBlur"
          />
        </div>
      </div>
      <button
        v-if="updateAvailable"
        class="icon-btn update-hint"
        :title="t('发现新版本 {version}', { version: updateInfo?.latest ?? '' })"
        @click.stop="askUpdate()"
      >
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.4" />
          <path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M8 11V5M5.6 7.3 8 4.9l2.4 2.4" />
        </svg>
      </button>
      <div class="theme-picker" @click.stop>
        <button class="icon-btn" :title="t('主题模式')" @click="ui.closeMenu(); boardMenuOpen = false; themeMenuOpen = !themeMenuOpen">
          <svg v-if="themeMode === 'light'" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <circle cx="8" cy="8" r="3" fill="currentColor" />
            <path stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M8 1.5v1.6M8 12.9v1.6M1.5 8h1.6M12.9 8h1.6M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M12.6 3.4l-1.1 1.1M4.5 11.5l-1.1 1.1" />
          </svg>
          <svg v-else-if="themeMode === 'dark'" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M12.5 9.8A5.2 5.2 0 1 1 6.2 3.5a4.2 4.2 0 0 0 6.3 6.3Z" />
          </svg>
          <svg v-else viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <circle cx="8" cy="8" r="5.5" fill="none" stroke="currentColor" stroke-width="1.4" />
            <path fill="currentColor" d="M8 2.5a5.5 5.5 0 0 0 0 11Z" />
          </svg>
        </button>
        <div v-if="themeMenuOpen" class="theme-menu">
          <button :class="{ active: themeMode === 'light' }" @click="setTheme('light')">
            <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
              <circle cx="8" cy="8" r="3" fill="currentColor" />
              <path stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M8 1.5v1.6M8 12.9v1.6M1.5 8h1.6M12.9 8h1.6M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M12.6 3.4l-1.1 1.1M4.5 11.5l-1.1 1.1" />
            </svg>
            <span>{{ t("浅色") }}</span>
          </button>
          <button :class="{ active: themeMode === 'dark' }" @click="setTheme('dark')">
            <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
              <path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M12.5 9.8A5.2 5.2 0 1 1 6.2 3.5a4.2 4.2 0 0 0 6.3 6.3Z" />
            </svg>
            <span>{{ t("深色") }}</span>
          </button>
          <button :class="{ active: themeMode === 'system' }" @click="setTheme('system')">
            <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
              <circle cx="8" cy="8" r="5.5" fill="none" stroke="currentColor" stroke-width="1.4" />
              <path fill="currentColor" d="M8 2.5a5.5 5.5 0 0 0 0 11Z" />
            </svg>
            <span>{{ t("跟随") }}</span>
          </button>
        </div>
      </div>
      <button
        class="icon-btn"
        :class="{ locked: appearanceDockOpen }"
        :title="t('皮肤')"
        @click.stop="toggleAppearanceDock()"
      >
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <path fill="none" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round" d="M8 2.2a5.8 5.8 0 1 0 0 11.6c.9 0 1.5-.6 1.5-1.3 0-.4-.2-.7-.4-1-.2-.3-.3-.6-.3-1 0-.7.6-1.2 1.3-1.2h1.3A2.4 2.4 0 0 0 13.8 7 5.2 5.2 0 0 0 8 2.2Z" />
          <circle cx="5.4" cy="7.2" r="0.8" fill="currentColor" />
          <circle cx="7.6" cy="5.2" r="0.8" fill="currentColor" />
          <circle cx="10.4" cy="5.8" r="0.8" fill="currentColor" />
        </svg>
      </button>
      <div class="theme-picker" @click.stop>
        <button class="icon-btn" :title="t('菜单')" @click="ui.closeMenu(); themeMenuOpen = false; boardMenuOpen = !boardMenuOpen">
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M2.5 4h11M2.5 8h11M2.5 12h11" />
          </svg>
        </button>
        <div v-if="boardMenuOpen" class="theme-menu">
          <button @click="boardMenuOpen = false; openSettings('general')">
            <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
              <circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.35" />
              <path fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" d="M8 2v1.4M8 12.6V14M2 8h1.4M12.6 8H14M3.8 3.8l1 1M11.2 11.2l1 1M12.2 3.8l-1 1M4.8 11.2l-1 1" />
            </svg>
            <span>{{ t("设置") }}</span>
          </button>
          <button @click="boardMenuOpen = false; openSettings('about')">
            <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
              <circle cx="8" cy="8" r="5.6" fill="none" stroke="currentColor" stroke-width="1.35" />
              <path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" d="M8 7.2v3.6" />
              <circle cx="8" cy="5.1" r="0.8" fill="currentColor" />
            </svg>
            <span>{{ t("关于") }}</span>
          </button>
          <hr class="menu-sep" />
          <button class="quit-power quit-power--inline" :title="t('退出')" @click="boardMenuOpen = false; api.quitApp()">
            <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
              <path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M8 2.2v5.2M4.8 4.2a5.2 5.2 0 1 0 6.4 0" />
            </svg>
            <span>{{ t("退出") }}</span>
          </button>
        </div>
      </div>
      <button class="icon-btn" :class="{ locked: pinned }" :title="pinned ? t('已锁定，点其他地方也不会隐藏') : t('锁定后可以去拖桌面快捷方式')" @click.stop="togglePin">
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <path v-if="pinned" fill="currentColor" d="M5 7V5a3 3 0 0 1 6 0v2h.5A1.5 1.5 0 0 1 13 8.5v5A1.5 1.5 0 0 1 11.5 15h-7A1.5 1.5 0 0 1 3 13.5v-5A1.5 1.5 0 0 1 4.5 7H5zm1.2 0h3.6V5a1.8 1.8 0 0 0-3.6 0v2z" />
          <path v-else fill="currentColor" d="M10.2 7V5a2.2 2.2 0 0 0-4.3-.6.8.8 0 1 1-1.5-.5A3.8 3.8 0 0 1 11.8 5v2h.2A1.5 1.5 0 0 1 13.5 8.5v5a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 3.5 13.5v-5A1.5 1.5 0 0 1 5 7h5.2z" />
        </svg>
      </button>
      <button class="icon-btn" :title="t('隐藏')" @click="hide">✕</button>
    </header>
    <div class="body" :class="settings?.panel.pageNav ?? 'top'">
      <nav class="tabs" @contextmenu="tabsMenu">
        <button v-for="item in orderedPages" :key="item.id" class="tab" :class="{ active: item.id === page?.id, dragging: tabDrag?.id === item.id }" :data-page-id="item.id" @pointerdown="startTabDrag($event, item)" @click="onTabClick(item.id)" @contextmenu.stop="pageMenu($event, item)">
          <input v-if="ui.editing?.kind === 'page' && ui.editing.id === item.id" class="rename" v-model="ui.editing.name" @click.stop @keydown.stop @keyup.space.prevent.stop @keydown.enter.prevent.stop="commitEdit" @keydown.escape.prevent.stop="ui.editing = null" @blur="commitEdit" />
          <span v-else>{{ item.name }}</span>
        </button>
      </nav>
      <section class="content board" @contextmenu="blankMenu" @pointerdown="startMarquee" @wheel="onBoardWheel">
        <div
          v-if="marquee && selectionRect()"
          class="marquee"
          :style="{
            left: selectionRect()!.left + 'px',
            top: selectionRect()!.top + 'px',
            width: selectionRect()!.width + 'px',
            height: selectionRect()!.height + 'px',
          }"
        ></div>
        <div v-if="ui.mirror" class="mirror">
          <div class="crumb">
            <button class="ghost" @click="ui.mirror = null">{{ t("返回分类") }}</button>
            <button class="ghost" v-if="ui.mirror.path" @click="ui.mirror = { ...ui.mirror, path: ui.mirror.path.split('\\').slice(0, -1).join('\\') }; loadMirror()">{{ t("上一级") }}</button>
            <span>{{ ui.mirror.path || t("当前层") }}</span>
          </div>
          <div class="mirror-grid">
            <button class="mirror-row" v-for="row in mirrorRows" :key="row.relativePath" @dblclick="openMirrorRow(row)">
              <span>{{ row.isDir ? t("文件夹") : t("文件") }}</span> {{ row.name }}
            </button>
            <p v-if="!mirrorRows.length" class="mirror-empty">{{ t("这个文件夹是空的。面板里只能查看和打开，不会移动或删除磁盘文件。") }}</p>
          </div>
        </div>
        <template v-else>
          <p v-if="ui.query && !boardItems.length" class="none">{{ t("没有匹配的项目") }}</p>
          <template v-else-if="visibleCategories.length">
            <!-- 磁吸圆角矩形分类卡片区：支持在面板内任意拖动摆放，不重叠，悬浮时顶部向上展开标题 -->
            <div
              v-if="visibleCategories.some((c) => !c.hidden || c.items.length)"
              ref="boardFlowRef"
              class="cat-flow"
              :class="{ 'folder-board': folderBoard }"
              :style="{ minHeight: catCanvasHeight(visibleCategories) + 'px' }"
            >
              <div
                v-if="catSlot && catDrag"
                class="cat-slot"
                :style="{ left: catSlot.x + 'px', top: catSlot.y + 'px', width: catSlot.w + 'px', height: catSlot.h + 'px' }"
              ></div>
              <div
                v-if="dragTile && (dragTile.catId === '__loose__' || dragTile.catId === looseCat?.id)"
                class="grid-ghost"
                :style="{
                  left: dragTile.col * (gridMetrics.w + gridMetrics.gapX) + 'px',
                  top: dragTile.row * (gridMetrics.h + gridMetrics.gapY) + 'px',
                  width: gridMetrics.w + 'px',
                  height: gridMetrics.h + 'px',
                }"
              ></div>
              <!-- 文件夹面板：CSS 自动密铺换行；普通面板：自由坐标格子 -->
              <div v-if="looseCat && looseCat.items.length && folderBoard" class="folder-flow">
                <button
                  v-for="item in looseCat.items"
                  :key="item.id"
                  class="tile"
                  :class="{ selected: isSelected(item.id), broken: broken[item.id] }"
                  :style="{ width: gridMetrics.w + 'px' }"
                  :data-item-id="item.id"
                  :title="itemNameSingle ? undefined : item.name"
                  @mouseenter="onTileNameEnter(item.name)"
                  @mouseleave="onTileNameLeave"
                  @dragstart.prevent
                  @click="clickItem(item, $event)"
                  @contextmenu.stop="itemMenu($event, item)"
                >
                  <span class="glyph">
                    <img v-if="iconOf(item)" :src="iconOf(item)" :alt="item.name" draggable="false" />
                    <span v-else class="action-icon">{{ item.type === "system_action" ? "⌘" : item.type === "folder_mirror" ? "▣" : "◻" }}</span>
                    <i v-if="broken[item.id]" class="warn">!</i>
                  </span>
                  <input v-if="ui.editing?.kind === 'item' && ui.editing.id === item.id" class="rename" v-model="ui.editing.name" @keydown.stop @keyup.space.prevent.stop @keydown.enter.prevent.stop="commitEdit" @keydown.escape.prevent.stop="ui.editing = null" @click.stop @blur="commitEdit" />
                  <span v-else-if="settings?.appearance.showItemName !== false" class="tile-name">{{ item.name }}</span>
                </button>
              </div>
              <template v-else-if="looseCat && looseCat.items.length">
                <button
                  v-for="item in looseCat.items"
                  :key="item.id"
                  class="tile free-tile"
                  :class="{ selected: isSelected(item.id), broken: broken[item.id], dragging: dragTile?.itemId === item.id }"
                  :style="{
                    left: (layoutCategory(looseCat).coords.get(item.id)?.col ?? 0) * layoutCategory(looseCat).stepX + 'px',
                    top: (layoutCategory(looseCat).coords.get(item.id)?.row ?? 0) * layoutCategory(looseCat).stepY + 'px',
                    width: gridMetrics.w + 'px',
                  }"
                  :data-item-id="item.id"
                  :title="itemNameSingle ? undefined : item.name"
                  @mouseenter="onTileNameEnter(item.name)"
                  @mouseleave="onTileNameLeave"
                  @pointerdown.stop="startTileDrag($event, item, looseCat)"
                  @dragstart.prevent
                  @click="clickItem(item, $event)"
                  @contextmenu.stop="itemMenu($event, item)"
                >
                  <span class="glyph">
                    <img v-if="iconOf(item)" :src="iconOf(item)" :alt="item.name" draggable="false" />
                    <span v-else class="action-icon">{{ item.type === "system_action" ? "⌘" : item.type === "folder_mirror" ? "▣" : "◻" }}</span>
                    <i v-if="broken[item.id]" class="warn">!</i>
                  </span>
                  <input v-if="ui.editing?.kind === 'item' && ui.editing.id === item.id" class="rename" v-model="ui.editing.name" @keydown.stop @keyup.space.prevent.stop @keydown.enter.prevent.stop="commitEdit" @keydown.escape.prevent.stop="ui.editing = null" @click.stop @blur="commitEdit" />
                  <span v-else-if="settings?.appearance.showItemName !== false" class="tile-name">{{ item.name }}</span>
                </button>
              </template>
              <div
                v-for="(cat, idx) in visibleCategories.filter((c) => !c.hidden)"
                :key="cat.id"
                class="cat-card"
                :class="{
                  'cat-dragging': catDrag?.id === cat.id,
                  'cat-editing': ui.editing?.kind === 'category' && ui.editing.id === cat.id,
                  'cat-over': dragTile?.catId === cat.id,
                }"
                :style="{
                  left: catCardPos(cat, idx).x + 'px',
                  top: catCardPos(cat, idx).y + 'px',
                }"
                :data-category-id="cat.id"
                @pointerdown="startCatDrag($event, cat, idx)"
                @contextmenu.stop="categoryMenu($event, cat)"
              >
                <div class="cat-card-head">
                  <input
                    v-if="ui.editing?.kind === 'category' && ui.editing.id === cat.id"
                    class="rename"
                    v-model="ui.editing.name"
                    @click.stop
                    @keydown.stop
                    @keyup.space.prevent.stop
                    @keydown.enter.prevent.stop="commitEdit"
                    @keydown.escape.prevent.stop="ui.editing = null"
                    @blur="commitEdit"
                  />
                  <span v-else class="cat-title">{{ cat.name }}</span>
                  <span class="cat-underline"></span>
                </div>
                <div v-if="!cat.collapsed" class="cat-dropzone cat-card-body free-grid" :data-category-id="cat.id">
                  <button
                    v-for="item in cat.items"
                    :key="item.id"
                    class="tile"
                    :class="{ selected: isSelected(item.id), broken: broken[item.id], dragging: dragTile?.itemId === item.id }"
                    :style="{ width: gridMetrics.w + 'px' }"
                    :data-item-id="item.id"
                    :title="itemNameSingle ? undefined : item.name"
                    @mouseenter="onTileNameEnter(item.name)"
                    @mouseleave="onTileNameLeave"
                    @pointerdown.stop="startTileDrag($event, item, cat)"
                    @dragstart.prevent
                    @click="clickItem(item, $event)"
                    @contextmenu.stop="itemMenu($event, item)"
                  >
                    <span class="glyph">
                      <img v-if="iconOf(item)" :src="iconOf(item)" :alt="item.name" draggable="false" />
                      <span v-else class="action-icon">{{ item.type === "system_action" ? "⌘" : item.type === "folder_mirror" ? "▣" : "◻" }}</span>
                      <i v-if="broken[item.id]" class="warn">!</i>
                    </span>
                    <input v-if="ui.editing?.kind === 'item' && ui.editing.id === item.id" class="rename" v-model="ui.editing.name" @keydown.stop @keyup.space.prevent.stop @keydown.enter.prevent.stop="commitEdit" @keydown.escape.prevent.stop="ui.editing = null" @click.stop @blur="commitEdit" />
                    <span v-else-if="settings?.appearance.showItemName !== false" class="tile-name">{{ item.name }}</span>
                  </button>
                  <span v-if="!cat.items.length" class="cat-card-empty">{{ cat.name }}</span>
                </div>
              </div>
            </div>
          </template>
        </template>
      </section>
    </div>
    <div v-if="tabDrag" class="tab-ghost" :style="{ left: tabDrag.x + 'px', top: tabDrag.y + 'px' }">{{ tabDrag.name }}</div>
    <div v-if="catDrag" class="drag-float cat-drag-float" :style="{ left: catDrag.x + 'px', top: catDrag.y + 'px', width: catDrag.w + 'px' }">
      <div class="cat-ghost">
        <span class="cat-title">{{ catDrag.name }}</span>
        <div class="cat-ghost-icons">
          <img v-for="(src, i) in catDrag.icons" :key="i" :src="src" alt="" draggable="false" />
        </div>
      </div>
    </div>
    <div v-if="dragTile" class="drag-float" :style="{ left: dragTile.x + 'px', top: dragTile.y + 'px', width: gridMetrics.w + 'px' }">
      <span class="glyph">
        <img v-if="iconOf(dragTile.item)" :src="iconOf(dragTile.item)" :alt="dragTile.item.name" />
        <span v-else class="action-icon">{{ dragTile.item.type === "system_action" ? "⌘" : dragTile.item.type === "folder_mirror" ? "▣" : "◻" }}</span>
      </span>
      <span v-if="settings?.appearance.showItemName !== false" class="tile-name">{{ dragTile.item.name }}</span>
    </div>
    <div v-if="ui.menu" class="menu" :style="{ left: ui.menu.x + 'px', top: ui.menu.y + 'px' }" @click.stop>
      <template v-for="item in ui.menu.items" :key="item.id">
        <hr v-if="item.separator" />
        <button v-else-if="item.id === 'quit-app'" class="quit-power menu-power" :title="t('退出')" @click="runMenu(item.id)">
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" d="M8 2.2v5.2M4.8 4.2a5.2 5.2 0 1 0 6.4 0" />
          </svg>
        </button>
        <button v-else :class="{ danger: item.danger, checked: item.checked }" :disabled="item.disabled" @click="runMenu(item.id)">
          <span v-if="item.checked != null" class="menu-check" aria-hidden="true">{{ item.checked ? "✓" : "" }}</span>
          <span>{{ item.label }}</span>
        </button>
      </template>
    </div>
    <div v-if="ui.toasts.length" class="toast">{{ ui.toasts[0].text }}</div>
    <div v-if="ui.dialog && ui.dialog.type && ui.dialog.type !== 'page-menu'" class="dialog-mask" @click.self="closeDialog">
      <div class="dialog" :class="{ props: ui.dialog.type === 'props' }" role="dialog">
        <template v-if="ui.dialog.type === 'url'">
          <h3>{{ t("添加网址") }}</h3>
          <label class="field">{{ t("名称") }}<input v-model="ui.dialog.name" :placeholder="t('可留空，使用主机名')" /></label>
          <label class="field">URL<input v-model="ui.dialog.url" placeholder="example.com" /></label>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="primary" @click="saveUrl">{{ t("添加") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'remove'">
          <h3>{{ t("从面板移除") }}</h3>
          <p>{{ t("从面板移除「{name}」。不会删除磁盘上的文件。", { name: String(ui.dialog.name ?? "") }) }}</p>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="danger-btn" @click="confirmRemove">{{ t("移除") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'delete-page'">
          <h3>{{ t("删除页面") }}</h3>
          <p>{{ t("只从面板移除记录，不会删除磁盘上的文件。") }}</p>
          <label class="choice"><input type="radio" value="move" v-model="ui.dialog.strategy" />{{ t("将全部分类移动到") }}
            <select v-model="ui.dialog.target"><option v-for="item in data.pages.filter(p => p.id !== ui.dialog?.pageId)" :key="item.id" :value="item.id">{{ item.name }}</option></select>
          </label>
          <label class="choice"><input type="radio" value="remove" v-model="ui.dialog.strategy" />{{ t("从面板移除这些分类和项目（不删除磁盘上的文件）") }}</label>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="danger-btn" @click="confirmDeletePage">{{ t("删除") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'delete-category'">
          <h3>{{ t("删除分类") }}</h3>
          <p>{{ t("不会删除磁盘上的文件。") }}</p>
          <label class="choice"><input type="radio" value="move" v-model="ui.dialog.strategy" :disabled="!ui.dialog.canMove" />{{ t("项目移到") }}
            <select v-model="ui.dialog.target" :disabled="!ui.dialog.canMove"><option v-for="item in (page?.categories.filter(c => c.id !== ui.dialog?.categoryId && !c.hidden) ?? [])" :key="item.id" :value="item.id">{{ item.name }}</option></select>
          </label>
          <p v-if="!ui.dialog.canMove">{{ t("本页没有其他分类，可以先新建分类，或选择移除记录。") }}</p>
          <label class="choice"><input type="radio" value="remove" v-model="ui.dialog.strategy" />{{ t("从面板移除这些记录（不删除磁盘上的文件）") }}</label>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="danger-btn" @click="confirmDeleteCategory">{{ t("删除") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'move'">
          <h3>{{ t("移动到分类") }}</h3>
          <div class="move-list">
            <button v-for="target in moveTargets" :key="target.id" class="move-row" @click="moveItemTo(target.id)">
              <span class="move-page">{{ target.pageName }}</span>
              <span>{{ target.label }}</span>
            </button>
          </div>
          <p v-if="!moveTargets.length" class="none">{{ t("本页没有其他分类，可以先新建分类。") }}</p>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'explorer-add'">
          <h3>{{ t("添加到分类") }}</h3>
          <p class="explorer-add-files">
            {{ explorerAddSummary }}
          </p>
          <div class="move-list">
            <button v-for="target in explorerAddTargets" :key="target.id" class="move-row" @click="explorerAddTo(target.id)">
              <span class="move-page">{{ target.pageName }}</span>
              <span>{{ target.label }}</span>
            </button>
          </div>
          <p v-if="!explorerAddTargets.length" class="none">{{ t("先添加一个启动板，再把快捷方式拖进来") }}</p>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'new-category'">
          <h3>{{ t("新建分类") }}</h3>
          <label class="field">
            <span>{{ t("分类名称") }}</span>
            <input v-model="ui.dialog.name" :placeholder="t('请输入分类名称')" @keydown.enter="confirmNewCategory" />
          </label>
          <div class="actions">
            <button class="ghost" @click="closeDialog">{{ t("取消") }}</button>
            <button class="primary" @click="confirmNewCategory">{{ t("确定") }}</button>
          </div>
        </template>
        <template v-else-if="ui.dialog.type === 'missing'">
          <h3>{{ t("文件找不到") }}</h3>
          <p>{{ t("「{name}」的目标已经不在原来的位置。", { name: String(ui.dialog.name ?? "") }) }}</p>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="ghost" @click="api.removeItems([String(ui.dialog.itemId)]).then(applyData); closeDialog()">{{ t("移除") }}</button><button class="primary" @click="relocate">{{ t("重新定位") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'update'">
          <p>{{ t("发现新版本 {version}，是否更新到最新版？", { version: String(ui.dialog.version ?? "") }) }}</p>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="primary" @click="confirmUpdate">{{ t("更新") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'confirm-action'">
          <h3>{{ t("请确认") }}</h3>
          <p>{{ ui.dialog.message }}</p>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="danger-btn" @click="doLaunch(data.itemOf(String(ui.dialog.itemId))!.item, false, true).then(closeDialog)">{{ t("确定") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'props'">
          <h3>{{ t("编辑属性") }}</h3>
          <p>{{ t("只改面板里的这项记录，不会修改磁盘上的文件。") }}</p>
          <div class="prop-body">
            <div class="prop-icon">
              <img v-if="propIconSrc" :src="propIconSrc" alt="" />
              <span v-else class="prop-ph"></span>
              <label class="field">
                <span>{{ t("图标") }}</span>
                <span class="field-row">
                  <input v-model="ui.dialog.iconPath" spellcheck="false" :placeholder="t('留空则按目标自动提取图标')" @input="onPropIconInput" />
                  <button type="button" class="ghost" @click="browseProp('iconPath')">{{ t("浏览…") }}</button>
                  <button type="button" class="ghost" @click="resetPropIcon">{{ t("恢复默认") }}</button>
                </span>
              </label>
            </div>
            <label class="field">{{ t("名称") }}<input v-model="ui.dialog.name" /></label>
            <label v-if="propKind() !== 'system_action'" class="field">
              <span>{{ propPathLabel() }}</span>
              <span class="field-row">
                <input v-model="ui.dialog.path" spellcheck="false" />
                <button v-if="propKind() !== 'url' && propKind() !== 'store_app'" type="button" class="ghost" @click="browseProp('path')">{{ t("浏览…") }}</button>
              </span>
            </label>
            <label v-if="propKind() === 'app' || propKind() === 'shortcut' || propKind() === 'file'" class="field">
              <span>{{ propKind() === 'shortcut' ? t('快捷方式文件') : t('来源路径') }}</span>
              <span class="field-row">
                <input v-model="ui.dialog.sourcePath" spellcheck="false" />
                <button type="button" class="ghost" @click="browseProp('sourcePath')">{{ t("浏览…") }}</button>
              </span>
            </label>
            <label v-if="propKind() === 'app' || propKind() === 'shortcut' || propKind() === 'file'" class="field">
              {{ t("启动参数") }}<input v-model="ui.dialog.args" spellcheck="false" />
            </label>
            <label v-if="propKind() === 'app' || propKind() === 'shortcut' || propKind() === 'file'" class="field">
              <span>{{ t("工作目录") }}</span>
              <span class="field-row">
                <input v-model="ui.dialog.workingDir" spellcheck="false" />
                <button type="button" class="ghost" @click="browseProp('workingDir')">{{ t("浏览…") }}</button>
              </span>
            </label>
            <label v-if="propKind() === 'app' || propKind() === 'shortcut' || propKind() === 'file'" class="choice">
              <input type="checkbox" v-model="ui.dialog.runAsAdmin" />{{ t("以管理员身份运行") }}
            </label>
          </div>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="primary" @click="saveProperties">{{ t("保存") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'hotkey'">
          <h3>{{ t("设置快捷键") }}</h3>
          <p>{{ ui.dialog.name }}</p>
          <input class="search" :value="ui.dialog.hotkey" :placeholder="t('按下组合键')" @keydown="captureHotkey" @keyup="captureHotkeyUp" />
          <div class="actions"><button class="ghost" @click="ui.dialog.hotkey = ''">{{ t("清除绑定") }}</button><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="primary" @click="saveHotkey">{{ t("保存") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'actions'">
          <h3>{{ t("添加系统操作") }}</h3>
          <label v-for="(label, id) in ACTION_LABELS" :key="id" class="choice"><input type="checkbox" :checked="(ui.dialog.picked as string[])?.includes(id)" @change="toggleAction(id)" />{{ t(label) }}</label>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="primary" @click="saveActions">{{ t("添加") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'library'">
          <h3>{{ t("应用库") }}</h3>
          <input class="search" v-model="appQuery" :placeholder="t('搜索已安装的应用')" />
          <p v-if="appError" class="warn-text">{{ appError }} <button @click="openLibrary(String(ui.dialog.categoryId))">{{ t("重试") }}</button></p>
          <div v-else class="app-list">
            <label v-for="item in filteredApps()" :key="item.aumid || item.sourcePath || item.name">
              <input type="checkbox" :checked="appPicked.includes(item.aumid || item.sourcePath || item.name)" @change="togglePicked(item.aumid || item.sourcePath || item.name)" />
              <span>{{ item.name }}</span>
              <small>{{ item.kind === "store_app" ? t("商店") : t("开始菜单") }}</small>
            </label>
          </div>
          <div class="actions"><button class="ghost" @click="closeDialog">{{ t("取消") }}</button><button class="primary" @click="saveLibrary">{{ t("添加到当前分类") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'layout'">
          <h3>{{ t("页面、分类、项目") }}</h3>
          <p>{{ t("左侧是页面。页面里面是竖向分类，例如「数据库」「调试」。分类里面才是可以点击打开的项目。面板不会删除磁盘上的文件。") }}</p>
          <div class="actions"><button class="primary" @click="closeDialog">{{ t("知道了") }}</button></div>
        </template>
        <template v-else-if="ui.dialog.type === 'notices'">
          <h3>{{ t("数据提示") }}</h3>
          <p v-for="notice in ui.notices" :key="notice.message">{{ notice.message }}</p>
          <div class="actions">
            <button v-if="ui.notices.some(n => n.bakAvailable)" class="ghost" @click="resolveNotice(ui.notices[0].file, 'bak')">{{ t("从备份恢复") }}</button>
            <button v-if="ui.notices.some(n => n.code === 'rejected' || n.code === 'too_new')" class="danger-btn" @click="resolveNotice(ui.notices[0].file, 'default')">{{ t("使用默认数据") }}</button>
            <button class="primary" @click="closeDialog">{{ t("知道了") }}</button>
          </div>
        </template>
      </div>
    </div>
  </div>
  <aside
    v-if="appearanceDockOpen"
    class="appearance-dock"
    @click.stop
    @pointerdown.stop
  >
    <header class="appearance-dock-head">
      <strong>{{ t("nav.appearance") }}</strong>
      <button class="icon-btn" :title="t('关闭')" @click="closeAppearanceDock">✕</button>
    </header>
    <div class="appearance-dock-body">
      <AppearancePane />
    </div>
  </aside>
  </div>
</template>
