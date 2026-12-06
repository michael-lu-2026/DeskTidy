import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api } from "@/ipc/client";
import type { AppData, Category, Item, MenuItemModel, Notice, Page, Settings, SystemInfo } from "@/shared/types";
import { resolveIconPx } from "@/styles/skins";

export const useDataStore = defineStore("data", () => {
  const pages = ref<Page[]>([]);
  const ready = ref(false);
  function replace(data: AppData | null) {
    pages.value = data?.pages ?? [];
    ready.value = !!data;
  }
  function pageOf(id: string) {
    return pages.value.find((page) => page.id === id);
  }
  function categoryOf(id: string): { page: Page; category: Category } | null {
    for (const page of pages.value) {
      const category = page.categories.find((item) => item.id === id);
      if (category) return { page, category };
    }
    return null;
  }
  function itemOf(id: string): { page: Page; category: Category; item: Item } | null {
    for (const page of pages.value) {
      for (const category of page.categories) {
        const item = category.items.find((entry) => entry.id === id);
        if (item) return { page, category, item };
      }
    }
    return null;
  }
  return { pages, ready, replace, pageOf, categoryOf, itemOf };
});

export const useSettingsStore = defineStore("settings", () => {
  const settings = ref<Settings | null>(null);
  const system = ref<SystemInfo | null>(null);
  const warnings = ref<string[]>([]);
  const locked = ref(false);
  const iconPaths = ref<Record<string, string>>({});
  function setIcon(itemId: string, path: string) {
    iconPaths.value = { ...iconPaths.value, [itemId]: path };
  }
  function clearIcon(itemId: string) {
    if (!(itemId in iconPaths.value)) return;
    const next = { ...iconPaths.value };
    delete next[itemId];
    iconPaths.value = next;
  }
  async function save(next: Settings) {
    settings.value = await api.saveSettings(next);
  }
  async function patch(recipe: (draft: Settings) => void) {
    if (!settings.value) return;
    const next = JSON.parse(JSON.stringify(settings.value)) as Settings;
    recipe(next);
    await save(next);
  }
  const iconPx = computed(() => (settings.value ? resolveIconPx(settings.value.appearance) : 48));
  return { settings, system, warnings, locked, iconPaths, setIcon, clearIcon, save, patch, iconPx };
});

export const useUiStore = defineStore("ui", () => {
  const currentPageId = ref("");
  const query = ref("");
  const selectedId = ref("");
  const mirror = ref<{ itemId: string; path: string } | null>(null);
  const menu = ref<{ x: number; y: number; items: MenuItemModel[] } | null>(null);
  const dialog = ref<Record<string, unknown> | null>(null);
  const notices = ref<Notice[]>([]);
  const toasts = ref<{ id: number; text: string }[]>([]);
  const editing = ref<{ kind: "page" | "category" | "item"; id: string; name: string } | null>(null);
  let toastSeq = 1;
  function toast(text: string) {
    const id = toastSeq++;
    toasts.value.push({ id, text });
    setTimeout(() => {
      toasts.value = toasts.value.filter((item) => item.id !== id);
    }, 3000);
  }
  function closeMenu() {
    menu.value = null;
  }
  return { currentPageId, query, selectedId, mirror, menu, dialog, notices, toasts, editing, toast, closeMenu };
});
