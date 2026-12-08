<script setup lang="ts">
import { computed, ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "@/ipc/client";
import { useSettingsStore, useUiStore } from "@/stores";
import {
  BG_SWATCHES,
  currentTokens,
  FONT_OPTIONS,
  ICON_GAP_DEFAULT,
  ICON_GAP_MAX,
  ICON_GAP_MIN,
  ICON_PX_DEFAULT,
  ICON_PX_MAX,
  ICON_PX_MIN,
  isAdjusted,
  LIQUID_TINT_SWATCHES,
  PRESETS,
  bootstrapAppearanceForTexture,
  resolveIconGap,
  resolveIconPx,
  SWATCHES,
  type Preset,
} from "@/styles/skins";
import { TEXTURE_RECIPES, isGlassTexture, resolveTextureId } from "@/styles/textures";
import { useI18n } from "@/shared/i18n";
import type { CustomSkin, Settings } from "@/shared/types";

const { t } = useI18n();
const store = useSettingsStore();
const ui = useUiStore();
const skinName = ref(t("我的皮肤"));
const tab = ref<"skin" | "accent" | "type">("skin");
const settings = computed(() => store.settings);
const glassMode = computed(() => isGlassTexture(settings.value?.appearance.texture));
const liquidMode = computed(() => resolveTextureId(settings.value?.appearance.texture) === "liquid");
const glassTint = computed(() => (settings.value?.appearance.glassTint ?? "").trim());
const glassTintHex = computed(() => {
  const raw = glassTint.value;
  if (!raw || !/^#?[0-9a-fA-F]{6}$/.test(raw)) return "#E23B3B";
  return raw.startsWith("#") ? raw : `#${raw}`;
});
const glassTintIsCustom = computed(() => {
  const hex = glassTintHex.value.toLowerCase();
  if (!glassTint.value) return false;
  return !LIQUID_TINT_SWATCHES.some((item) => item.color.toLowerCase() === hex);
});

const bgColor = computed(() => (settings.value?.appearance.bgColor ?? "").trim());
const bgColorHex = computed(() => {
  const raw = bgColor.value;
  if (!raw || !/^#?[0-9a-fA-F]{6}$/.test(raw)) return "#1E1E24";
  return raw.startsWith("#") ? raw : `#${raw}`;
});
const bgColorIsCustom = computed(() => {
  const hex = bgColorHex.value.toLowerCase();
  if (!bgColor.value) return false;
  return !BG_SWATCHES.some((item) => item.color.toLowerCase() === hex);
});

function setGlassTint(color: string | null) {
  void change((draft) => {
    draft.appearance.glassTint = color;
  });
}

function onGlassTintHexChange(event: Event) {
  const raw = (event.target as HTMLInputElement).value.trim();
  const m = /^#?([0-9a-fA-F]{6})$/.exec(raw);
  if (!m) return;
  setGlassTint(`#${m[1]}`);
}

function setBgColor(color: string | null) {
  void change((draft) => {
    draft.appearance.bgMode = "solid";
    draft.appearance.bgColor = color;
  });
}

function onBgColorHexChange(event: Event) {
  const raw = (event.target as HTMLInputElement).value.trim();
  const m = /^#?([0-9a-fA-F]{6})$/.exec(raw);
  if (!m) return;
  setBgColor(`#${m[1]}`);
}

function presetPreviewBg(preset: Preset) {
  const raw = preset.overrides?.["--bg-panel"];
  if (typeof raw === "string") {
    const m = raw.match(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i);
    if (m) return `rgb(${m[1]}, ${m[2]}, ${m[3]})`;
  }
  return preset.theme === "light" ? "#f4f4f4" : "#2a2a2a";
}

async function change(recipe: (draft: Settings) => void) {
  try {
    await store.patch(recipe);
  } catch (error) {
    ui.toast(String(error));
  }
}

function applyPreset(id: string) {
  const preset = PRESETS.find((item) => item.id === id);
  if (!preset) return;
  const mist = PRESETS.find((item) => item.id === "mist-blue");
  const midnight = PRESETS.find((item) => item.id === "midnight");
  void change((draft) => {
    draft.appearance.skinId = preset.id;
    draft.appearance.customSkinId = null;
    draft.appearance.theme = preset.theme;
    draft.appearance.accentColor = preset.accent;
    draft.appearance.material = preset.material;
    draft.appearance.opacity = preset.opacity;
    draft.appearance.bgColor = null;
    // 天青：浅/深各用雾蓝、午夜强调色，随系统切换
    if (preset.id === "system-auto") {
      draft.appearance.accentColorLight = mist?.accent ?? "#3A7A9C";
      draft.appearance.accentColorDark = midnight?.accent ?? "#6E7CFF";
      draft.appearance.accentColor = resolvedDark("system")
        ? draft.appearance.accentColorDark
        : draft.appearance.accentColorLight;
    } else if (preset.theme === "light") {
      draft.appearance.accentColorLight = preset.accent;
    } else if (preset.theme === "dark") {
      draft.appearance.accentColorDark = preset.accent;
    }
  });
}

function applyCustom(skin: CustomSkin) {
  void change((draft) => {
    draft.appearance.skinId = "custom";
    draft.appearance.customSkinId = skin.id;
    const tokens = skin.tokens;
    if (tokens.theme === "light" || tokens.theme === "dark" || tokens.theme === "system") draft.appearance.theme = tokens.theme;
    if (typeof tokens.accentColor === "string") draft.appearance.accentColor = tokens.accentColor;
    if (tokens.material === "none" || tokens.material === "mica" || tokens.material === "acrylic") draft.appearance.material = tokens.material;
    draft.appearance.bgColor = null;
  });
}

function resolvedDark(theme: "light" | "dark" | "system" = settings.value?.appearance.theme ?? "system") {
  if (theme === "dark") return true;
  if (theme === "light") return false;
  return store.system?.dark ?? window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function activeAccent() {
  const a = settings.value?.appearance;
  if (!a) return "#4C8DFF";
  return (
    (resolvedDark() ? a.accentColorDark || a.accentColor : a.accentColorLight || a.accentColor) || "#4C8DFF"
  );
}

function setTheme(theme: "light" | "dark" | "system") {
  void change((draft) => {
    draft.appearance.theme = theme;
    // 切模式时退出纯色覆盖，让浅/深色面板配色生效
    draft.appearance.bgColor = null;
    const dark = theme === "dark" || (theme === "system" && (store.system?.dark ?? false));
    const accent = dark
      ? draft.appearance.accentColorDark || draft.appearance.accentColor
      : draft.appearance.accentColorLight || draft.appearance.accentColor;
    if (accent) draft.appearance.accentColor = accent;
  });
}

function setAccent(color: string) {
  void change((draft) => {
    draft.appearance.accentColor = color;
    if (resolvedDark(draft.appearance.theme)) draft.appearance.accentColorDark = color;
    else draft.appearance.accentColorLight = color;
  });
}

async function setTexture(id: "default" | "liquid" | "clear" | "frosted" | "video" | "lens") {
  const next = resolveTextureId(id);
  const prev = resolveTextureId(settings.value?.appearance.texture);
  await change((draft) => {
    // 切到新材质时整份初始化，避免透明度 / 系统材质 / 着色从上一种材质带过来
    if (prev !== next) {
      bootstrapAppearanceForTexture(draft.appearance, next);
    } else {
      draft.appearance.texture = next;
    }
  });
}

async function pickBgImage() {
  const picked = await api.withNativeDialog(() =>
    open({ filters: [{ name: t("背景图片"), extensions: ["png", "jpg", "jpeg", "webp"] }] }),
  );
  if (typeof picked !== "string") return;
  try {
    store.settings = await api.setBgImage(picked);
    ui.toast(t("已应用背景图片"));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function clearBgImage() {
  try {
    store.settings = await api.setBgImage(null);
    ui.toast(t("已清除背景图片"));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function importSkin() {
  const picked = await api.withNativeDialog(() =>
    open({ filters: [{ name: t("皮肤包"), extensions: ["zip", "json"] }] }),
  );
  if (typeof picked !== "string") return;
  try {
    store.settings = await api.importSkin(picked, true);
    ui.toast(t("已导入皮肤"));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function exportSkin() {
  if (!store.settings) return;
  const dest = await api.withNativeDialog(() =>
    save({ defaultPath: `${skinName.value || t("我的皮肤")}.zip`, filters: [{ name: t("皮肤包"), extensions: ["zip"] }] }),
  );
  if (!dest) return;
  const tokens = {
    ...currentTokens(store.settings),
    theme: store.settings.appearance.theme,
    accentColor: store.settings.appearance.accentColor,
    material: store.settings.appearance.material,
    opacity: String(store.settings.appearance.opacity),
  };
  try {
    await api.exportSkin(dest, skinName.value || t("我的皮肤"), tokens);
    ui.toast(t("已导出皮肤包"));
  } catch (error) {
    ui.toast(String(error));
  }
}

async function deleteSkin(id: string) {
  if (!confirm(t("删除这个自定义皮肤？正在使用时会回到「天青」。"))) return;
  try {
    store.settings = await api.deleteSkin(id);
  } catch (error) {
    ui.toast(String(error));
  }
}
</script>

<template>
  <div v-if="settings" class="appearance-pane">
    <div class="appearance-tabs segment">
      <button :class="{ on: tab === 'skin' }" @click="tab = 'skin'">{{ t("皮肤") }}</button>
      <button :class="{ on: tab === 'accent' }" @click="tab = 'accent'">{{ t("强调色") }}</button>
      <button :class="{ on: tab === 'type' }" @click="tab = 'type'">{{ t("文字与图标") }}</button>
    </div>

    <template v-if="tab === 'skin'">
      <div class="block">
        <h2>{{ t("面板质感") }}</h2>
        <p class="hint">{{ t("默认用预设或纯色；选玻璃质感后改为纯玻璃样式，不再使用预设与纯色。") }}</p>
        <div class="segment">
          <button
            v-for="recipe in TEXTURE_RECIPES"
            :key="recipe.id"
            :class="{ on: resolveTextureId(settings.appearance.texture) === recipe.id }"
            :title="t(recipe.description)"
            @click="setTexture(recipe.id)"
          >{{ t(recipe.label) }}</button>
        </div>
      </div>

      <template v-if="!glassMode">
        <div class="block">
          <h2>{{ t("预设皮肤") }}</h2>
          <p class="hint">{{ t("与下方纯色二选一，后选的生效；再叠透明度。") }}<span v-if="isAdjusted(settings)">{{ t("已在该预设上调整。") }}</span></p>
          <div class="cards">
            <button v-for="preset in PRESETS" :key="preset.id" class="skin-card" :class="{ current: settings.appearance.skinId === preset.id }" @click="applyPreset(preset.id)">
              <div class="preview" :style="{ background: presetPreviewBg(preset) }">
                <i class="dot" :style="{ background: preset.accent }"></i>
                <i class="dot" :style="{ background: preset.accent, opacity: 0.55 }"></i>
              </div>
              <span>{{ t(preset.name) }}</span>
            </button>
            <button
              v-for="skin in settings.customSkins"
              :key="skin.id"
              class="skin-card"
              :class="{ current: settings.appearance.skinId === 'custom' && settings.appearance.customSkinId === skin.id }"
              @click="applyCustom(skin)"
            >
              <div class="preview"><i class="dot" :style="{ background: String(skin.tokens.accentColor || skin.tokens['--accent'] || '#4C8DFF') }"></i></div>
              <span>{{ t("{name} · 自定义", { name: skin.name }) }}</span>
            </button>
          </div>
        </div>
        <div class="block">
          <h2>{{ t("面板背景与透明度") }}</h2>
          <div class="segment">
            <button :class="{ on: (settings.appearance.bgMode ?? 'solid') === 'solid' }" @click="change(s => { s.appearance.bgMode = 'solid' })">{{ t("纯色") }}</button>
            <button :class="{ on: settings.appearance.bgMode === 'image' }" @click="change(s => { s.appearance.bgMode = 'image' })">{{ t("图片背景") }}</button>
          </div>
          <div v-if="(settings.appearance.bgMode ?? 'solid') === 'solid'" class="swatches">
            <button
              v-for="item in BG_SWATCHES"
              :key="item.color"
              class="swatch"
              :title="t(item.name)"
              :class="{ on: bgColor.toLowerCase() === item.color.toLowerCase() }"
              :style="{ background: item.color }"
              @click="setBgColor(item.color)"
            ></button>
          </div>
          <div v-if="(settings.appearance.bgMode ?? 'solid') === 'solid'" class="tint-custom-row">
            <label class="swatch-picker tint-custom-well" :class="{ on: bgColorIsCustom }" :title="t('自定义颜色')">
              <input type="color" :value="bgColorHex" @input="setBgColor(($event.target as HTMLInputElement).value)" />
            </label>
            <span class="tint-custom-label">{{ t("自定义颜色") }}</span>
            <input
              class="tint-hex"
              type="text"
              maxlength="7"
              spellcheck="false"
              :value="bgColor ? bgColorHex : ''"
              :placeholder="'#1E1E24'"
              @change="onBgColorHexChange"
            />
            <button class="ghost" @click="setBgColor(null)">{{ t("跟随预设") }}</button>
          </div>
          <div v-else class="row">
            <button class="primary" @click="pickBgImage">{{ t("选择图片") }}</button>
            <button class="ghost" v-if="settings.appearance.bgImage" @click="clearBgImage">{{ t("清除图片") }}</button>
            <span class="hint">{{ settings.appearance.bgImage ? t("已设置背景图片") : t("支持 PNG / JPG / WebP") }}</span>
          </div>
          <div class="control">
            <span>{{ settings.appearance.bgMode === 'image' ? t('遮罩透明度') : t('面板透明度') }} {{ Math.round(settings.appearance.opacity * 100) }}%</span>
            <input class="slider" type="range" min="0.2" max="1" step="0.02" :value="settings.appearance.opacity" @input="change(s => { s.appearance.opacity = Number(($event.target as HTMLInputElement).value) })" />
          </div>
        </div>
      </template>

    <div v-else class="block">
      <h2>{{ t("透明度") }}</h2>
      <p class="hint">{{ liquidMode ? t("可调浓淡，叠一层纯色改色调，也可垫一张图片背景。") : t("当前为纯玻璃质感，预设与纯色已停用；可调浓淡，也可垫一张图片背景。") }}</p>
      <div class="control">
        <span>{{ t("透明度") }} {{ Math.round(settings.appearance.opacity * 100) }}%</span>
        <input class="slider" type="range" min="0.2" max="1" step="0.02" :value="settings.appearance.opacity" @input="change(s => { s.appearance.opacity = Number(($event.target as HTMLInputElement).value) })" />
      </div>
      <template v-if="liquidMode">
        <h2 style="margin-top: 16px">{{ t("液态着色") }}</h2>
        <p class="hint">{{ t("先垫一层浅色雾面，再叠半透明色调；也可点自定义选任意颜色（如红色）。选「无着色」恢复原样。") }}</p>
        <div class="swatches">
          <button
            v-for="item in LIQUID_TINT_SWATCHES"
            :key="item.color"
            class="swatch"
            :title="t(item.name)"
            :class="{ on: glassTint.toLowerCase() === item.color.toLowerCase() }"
            :style="{ background: item.color }"
            @click="setGlassTint(item.color)"
          ></button>
        </div>
        <div class="tint-custom-row">
          <label class="swatch-picker tint-custom-well" :class="{ on: glassTintIsCustom }" :title="t('自定义颜色')">
            <input type="color" :value="glassTintHex" @input="change(s => { s.appearance.glassTint = ($event.target as HTMLInputElement).value })" />
          </label>
          <span class="tint-custom-label">{{ t("自定义颜色") }}</span>
          <input
            class="tint-hex"
            type="text"
            maxlength="7"
            spellcheck="false"
            :value="glassTint ? glassTintHex : ''"
            :placeholder="'#E23B3B'"
            @change="onGlassTintHexChange"
          />
          <button class="ghost" @click="setGlassTint(null)">{{ t("无着色") }}</button>
        </div>
      </template>
      <div class="row" style="margin-top: 14px">
        <button class="primary" @click="change(s => { s.appearance.bgMode = 'image' }); pickBgImage()">{{ t("垫图片背景") }}</button>
        <button class="ghost" v-if="settings.appearance.bgImage" @click="clearBgImage">{{ t("清除图片") }}</button>
        <span class="hint">{{ settings.appearance.bgImage ? t("已设置背景图片") : t("支持 PNG / JPG / WebP") }}</span>
      </div>
    </div>

      <div class="block">
        <h2>{{ t("自定义皮肤") }}</h2>
        <p class="hint">{{ t("皮肤只保存在这台电脑，不经过任何市场。") }}</p>
        <div class="list" v-for="skin in settings.customSkins" :key="skin.id">
          <span>{{ skin.name }}</span>
          <button class="ghost" @click="applyCustom(skin)">{{ t("使用") }}</button>
          <button class="ghost" @click="skinName = skin.name; exportSkin()">{{ t("导出") }}</button>
          <button class="text-btn" @click="deleteSkin(skin.id)">{{ t("删除") }}</button>
        </div>
        <div class="row">
          <button class="ghost" @click="importSkin">{{ t("导入皮肤包") }}</button>
          <input v-model="skinName" :placeholder="t('我的皮肤')" />
          <button class="primary" @click="exportSkin">{{ t("导出当前外观为皮肤包") }}</button>
        </div>
      </div>
    </template>

    <template v-else-if="tab === 'accent'">
      <div class="block">
        <h2>{{ t("强调色") }}</h2>
        <p class="hint">{{ t("先选颜色模式，再为当前模式设置强调色；浅色与深色各记一套。") }}</p>
        <div class="segment">
          <button :class="{ on: settings.appearance.theme === 'light' }" @click="setTheme('light')">{{ t("浅色") }}</button>
          <button :class="{ on: settings.appearance.theme === 'dark' }" @click="setTheme('dark')">{{ t("深色") }}</button>
          <button :class="{ on: settings.appearance.theme === 'system' }" @click="setTheme('system')">{{ t("跟随系统") }}</button>
        </div>
        <p class="hint accent-mode-label">{{ resolvedDark() ? t("深色模式强调色") : t("浅色模式强调色") }}</p>
        <div class="swatches swatches-accent">
          <button
            v-for="color in SWATCHES"
            :key="color"
            class="swatch"
            :class="{ on: activeAccent().toLowerCase() === color.toLowerCase() }"
            :style="{ background: color }"
            @click="setAccent(color)"
          ></button>
          <label class="swatch-picker" :title="t('自定义颜色')">
            <input type="color" :value="activeAccent()" @input="setAccent(($event.target as HTMLInputElement).value)" />
          </label>
        </div>
      </div>
    </template>

    <template v-else>
      <div class="block">
        <h2>{{ t("风格") }}</h2>
        <p class="hint">{{ t("圆角：柔和圆角与浮影。磁贴：选中四边描边、图标更密。扁平：直角、无投影的平面块。") }}</p>
        <div class="segment">
          <button
            :class="{ on: (settings.appearance.uiStyle ?? 'rounded') === 'rounded' }"
            @click="change(s => { s.appearance.uiStyle = 'rounded' })"
          >{{ t("圆角") }}</button>
          <button
            :class="{ on: settings.appearance.uiStyle === 'tile' }"
            @click="change(s => { s.appearance.uiStyle = 'tile' })"
          >{{ t("磁贴") }}</button>
          <button
            :class="{ on: settings.appearance.uiStyle === 'flat' }"
            @click="change(s => { s.appearance.uiStyle = 'flat' })"
          >{{ t("扁平") }}</button>
        </div>
      </div>
      <div class="block">
        <h2>{{ t("字体、文字与图标") }}</h2>
        <div class="control">
          <strong>{{ t("界面字体") }}</strong>
          <div class="segment">
            <button
              v-for="f in FONT_OPTIONS"
              :key="f.id"
              :class="{ on: (settings.appearance.fontFamily ?? 'system') === f.id }"
              @click="change(s => { s.appearance.fontFamily = f.id })"
            >
              {{ t(f.label) }}
            </button>
          </div>
        </div>
        <div class="control">
          <span>{{ t("文字大小 {size}px", { size: settings.appearance.fontSize ?? 12 }) }}</span>
          <input
            class="slider"
            type="range"
            min="10"
            max="20"
            step="1"
            :value="settings.appearance.fontSize ?? 12"
            @input="change(s => { s.appearance.fontSize = Number(($event.target as HTMLInputElement).value) })"
          />
        </div>
        <div class="control">
          <div class="copy"><strong>{{ t("图标大小") }}</strong><span class="glyph" :style="{ width: 'var(--icon-px)', height: 'var(--icon-px)', background: 'var(--accent)' }"></span></div>
          <div class="segment">
            <button :class="{ on: settings.appearance.iconSize === 'small' }" @click="change(s => { s.appearance.iconSize = 'small' })">{{ t("小") }}</button>
            <button :class="{ on: settings.appearance.iconSize === 'medium' }" @click="change(s => { s.appearance.iconSize = 'medium' })">{{ t("中") }}</button>
            <button :class="{ on: settings.appearance.iconSize === 'large' }" @click="change(s => { s.appearance.iconSize = 'large' })">{{ t("大") }}</button>
            <button
              :class="{ on: settings.appearance.iconSize === 'custom' }"
              @click="change(s => { s.appearance.iconSize = 'custom'; s.appearance.iconPx = resolveIconPx({ iconSize: 'custom', iconPx: s.appearance.iconPx ?? ICON_PX_DEFAULT }) })"
            >{{ t("自定义") }}</button>
          </div>
        </div>
        <div v-if="settings.appearance.iconSize === 'custom'" class="control">
          <span>{{ t("图标像素 {size}px", { size: resolveIconPx(settings.appearance) }) }}</span>
          <input
            class="slider"
            type="range"
            :min="ICON_PX_MIN"
            :max="ICON_PX_MAX"
            step="1"
            :value="resolveIconPx(settings.appearance)"
            @input="change(s => { s.appearance.iconSize = 'custom'; s.appearance.iconPx = Math.min(ICON_PX_MAX, Math.max(ICON_PX_MIN, Number(($event.target as HTMLInputElement).value))) })"
          />
        </div>
        <div class="control">
          <strong>{{ t("图标间距") }}</strong>
          <div class="segment">
            <button :class="{ on: (settings.appearance.iconGap ?? 'medium') === 'compact' }" @click="change(s => { s.appearance.iconGap = 'compact' })">{{ t("紧凑") }}</button>
            <button :class="{ on: (settings.appearance.iconGap ?? 'medium') === 'medium' }" @click="change(s => { s.appearance.iconGap = 'medium' })">{{ t("适中") }}</button>
            <button :class="{ on: settings.appearance.iconGap === 'relaxed' }" @click="change(s => { s.appearance.iconGap = 'relaxed' })">{{ t("宽松") }}</button>
            <button
              :class="{ on: settings.appearance.iconGap === 'custom' }"
              @click="change(s => { s.appearance.iconGap = 'custom'; s.appearance.iconGapPx = resolveIconGap({ iconGap: 'custom', iconGapPx: s.appearance.iconGapPx ?? ICON_GAP_DEFAULT }).gapPx })"
            >{{ t("自定义") }}</button>
          </div>
        </div>
        <div v-if="settings.appearance.iconGap === 'custom'" class="control">
          <span>{{ t("间距 {size}px", { size: resolveIconGap(settings.appearance).gapPx }) }}</span>
          <input
            class="slider"
            type="range"
            :min="ICON_GAP_MIN"
            :max="ICON_GAP_MAX"
            step="1"
            :value="resolveIconGap(settings.appearance).gapPx"
            @input="change(s => { s.appearance.iconGap = 'custom'; s.appearance.iconGapPx = Math.min(ICON_GAP_MAX, Math.max(ICON_GAP_MIN, Number(($event.target as HTMLInputElement).value))) })"
          />
        </div>
        <div class="control">
          <strong>{{ t("显示项目名称") }}</strong>
          <button class="switch" :class="{ on: settings.appearance.showItemName }" @click="change(s => { s.appearance.showItemName = !s.appearance.showItemName })"><i></i></button>
        </div>
        <div v-if="settings.appearance.showItemName" class="block" style="margin: 0 0 8px">
          <h2>{{ t("图标名称") }}</h2>
          <p class="hint">{{ t("单行时名称截断显示，鼠标移到图标上会在标题栏显示全名；多行与现在一样最多两行。") }}</p>
          <div class="segment">
            <button
              :class="{ on: (settings.appearance.itemNameLines ?? 'multi') === 'single' }"
              @click="change(s => { s.appearance.itemNameLines = 'single' })"
            >{{ t("单行") }}</button>
            <button
              :class="{ on: (settings.appearance.itemNameLines ?? 'multi') === 'multi' }"
              @click="change(s => { s.appearance.itemNameLines = 'multi' })"
            >{{ t("多行") }}</button>
          </div>
        </div>
        <div class="control">
          <div class="copy">
            <strong>{{ t("界面动画") }}</strong>
            <span class="hint" v-if="store.system && !store.system.animations">{{ t("系统已关闭动画，此项无效。") }}</span>
          </div>
          <button class="switch" :class="{ on: settings.appearance.animations }" @click="change(s => { s.appearance.animations = !s.appearance.animations })"><i></i></button>
        </div>
      </div>
    </template>
  </div>
</template>

<style scoped>
.appearance-pane {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.appearance-tabs {
  margin-bottom: 14px;
  position: sticky;
  top: 0;
  z-index: 2;
  background: var(--bg-chrome, var(--bg-panel));
}
.appearance-pane :deep(.block) {
  margin-bottom: 28px;
}
.appearance-pane :deep(.block h2) {
  margin: 0 0 14px;
}
.appearance-pane :deep(.block > .hint) {
  margin: 0 0 14px;
}
.appearance-pane :deep(.cards) {
  grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
  gap: 14px;
  margin: 14px 0 0;
}
.appearance-pane :deep(.control) {
  flex-wrap: wrap;
  padding: 16px 0;
  gap: 14px 18px;
}
.appearance-pane :deep(.control + .control) {
  margin-top: 2px;
}
.appearance-pane :deep(.segment) {
  margin-top: 4px;
}
.appearance-pane :deep(.accent-mode-label) {
  margin: 16px 0 10px;
  font-size: 12px;
  color: var(--text-secondary);
}
.appearance-pane :deep(.swatches) {
  margin: 14px 0 4px;
  gap: 10px;
  justify-content: flex-start;
}
/* 强调色：固定 6 列两行，左对齐 */
.appearance-pane :deep(.swatches-accent) {
  display: grid;
  grid-template-columns: repeat(6, 28px);
  justify-content: start;
  justify-items: center;
  gap: 12px 10px;
  width: max-content;
  max-width: 100%;
}
.appearance-pane :deep(.swatch-picker) {
  width: 28px;
  height: 28px;
  border-radius: 50%;
  overflow: hidden;
  border: 1px solid var(--border);
  display: grid;
  place-items: center;
  cursor: pointer;
  background: var(--bg-surface);
}
.appearance-pane :deep(.swatch-picker input[type="color"]) {
  width: 22px;
  height: 22px;
  padding: 0;
  border: none;
  background: transparent;
  cursor: pointer;
}
.appearance-pane :deep(.tint-custom-row) {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  margin: 12px 0 4px;
}
.appearance-pane :deep(.tint-custom-well) {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  flex: none;
}
.appearance-pane :deep(.tint-custom-well.on) {
  outline: 2px solid var(--text-primary);
  outline-offset: 1px;
}
.appearance-pane :deep(.tint-custom-label) {
  font-size: 13px;
  color: var(--text-secondary);
  flex: none;
}
.appearance-pane :deep(.tint-hex) {
  width: 96px;
  height: 28px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--bg-surface);
  padding: 0 8px;
  font-size: 12px;
  font-family: ui-monospace, Consolas, monospace;
}
.appearance-pane :deep(.row) {
  margin-top: 14px;
  gap: 10px;
}
.appearance-pane :deep(.slider) {
  width: min(180px, 100%);
}
.appearance-pane :deep(.list) {
  margin: 10px 0;
  padding: 10px 0;
}
</style>
