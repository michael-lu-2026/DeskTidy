import { listen } from "@tauri-apps/api/event";
import { api } from "@/ipc/client";
import { useDataStore, useSettingsStore, useUiStore } from "@/stores";
import { useI18n } from "@/shared/i18n";
import type { AppData, Settings } from "@/shared/types";

export async function bootStores() {
  const payload = await api.startup();
  const data = useDataStore();
  const settings = useSettingsStore();
  const ui = useUiStore();
  data.replace(payload.data);
  settings.settings = payload.settings;
  settings.system = payload.system;
  settings.warnings = payload.hotkeyWarnings;
  settings.locked = payload.dataLocked;
  for (const icon of payload.icons ?? []) settings.setIcon(icon.itemId, icon.path);
  ui.notices = payload.notices ?? [];
  if (!ui.currentPageId) ui.currentPageId = payload.data?.pages[0]?.id ?? "";
  if (payload.notices?.length) ui.dialog = { type: "notices" };
  return payload;
}

export async function bindSync() {
  const data = useDataStore();
  const settings = useSettingsStore();
  const ui = useUiStore();
  await listen("data:changed", async () => {
    data.replace(await api.load().catch(() => null));
  });
  await listen<Settings>("settings:changed", (event) => {
    settings.settings = event.payload;
  });
  await listen<Settings>("appearance:changed", (event) => {
    settings.settings = event.payload;
  });
  await listen<{ itemId: string; path: string }>("icon:ready", (event) => {
    settings.setIcon(event.payload.itemId, event.payload.path);
  });
  await listen<string>("theme:changed", async (event) => {
    if (settings.system) settings.system = { ...settings.system, dark: event.payload === "dark" };
  });
  await listen<{ message: string }>("toast", (event) => {
    const { t } = useI18n();
    ui.toast(t(event.payload.message));
  });
  await listen("panel:shown", () => {
    ui.query = "";
  });
  await listen("panel:hide-anim", () => document.querySelector(".shell")?.classList.add("leaving"));
  await listen("panel:hidden", () => document.querySelector(".shell")?.classList.remove("leaving"));
}

export function applyData(next: AppData) {
  useDataStore().replace(next);
}
