import type { CustomSkin, Settings } from "@/shared/types";
import { isGlassTexture, resolveTextureId, type TextureId } from "@/styles/textures";

/**
 * 切换材质时整份初始化，避免液态/默认之间透明度、系统材质、着色叠在一起。
 */
export function bootstrapAppearanceForTexture(
  appearance: Settings["appearance"],
  next: TextureId | string,
) {
  const id = resolveTextureId(next);
  appearance.texture = id;
  appearance.glassTint = null;
  if (id === "default") {
    const preset = presetById(appearance.skinId);
    appearance.opacity = preset?.opacity ?? 0.9;
    appearance.material = preset?.material ?? "acrylic";
    return;
  }
  if (id === "liquid") {
    appearance.opacity = 0.72;
    appearance.material = "none";
    return;
  }
  if (id === "clear") {
    appearance.opacity = 0.68;
    appearance.material = "none";
    return;
  }
  // frosted
  appearance.opacity = 0.78;
  appearance.material = "acrylic";
}

export interface Preset {
  id: string;
  name: string;
  theme: "system" | "light" | "dark";
  accent: string;
  material: "none" | "mica" | "acrylic";
  opacity: number;
  overrides?: Record<string, string>;
}

export const PRESETS: Preset[] = [
  /**
   * 天青：跟随系统。浅色等同雾蓝、深色等同午夜（首次安装默认）。
   * overrides 按当前明暗在 computeTokens 里切换，这里只放浅色预览色。
   */
  {
    id: "system-auto",
    name: "天青",
    theme: "system",
    accent: "#3A7A9C",
    material: "acrylic",
    opacity: 0.9,
    overrides: {
      "--bg-panel": "rgba(232, 240, 244, var(--overlay))",
      "--text-primary": "#1C2A32",
      "--text-secondary": "#4E6570",
    },
  },
  { id: "light", name: "素白", theme: "light", accent: "#4C8DFF", material: "none", opacity: 1 },
  { id: "dark", name: "石墨", theme: "dark", accent: "#5C9AFF", material: "mica", opacity: 0.94 },
  {
    id: "mist-blue",
    name: "雾蓝",
    theme: "light",
    accent: "#3A7A9C",
    material: "acrylic",
    opacity: 0.9,
    overrides: {
      "--bg-panel": "rgba(232, 240, 244, var(--overlay))",
      "--text-primary": "#1C2A32",
      "--text-secondary": "#4E6570",
    },
  },
  {
    id: "midnight",
    name: "午夜",
    theme: "dark",
    accent: "#6E7CFF",
    material: "mica",
    opacity: 0.9,
    overrides: {
      "--bg-panel": "rgba(16, 18, 32, var(--overlay))",
      "--bg-surface": "rgba(110, 124, 255, 0.08)",
      "--text-primary": "#E8E9FF",
    },
  },
  {
    id: "amber",
    name: "琥珀",
    theme: "dark",
    accent: "#E0A15A",
    material: "none",
    opacity: 1,
    overrides: {
      "--bg-panel": "rgba(42, 32, 24, var(--overlay))",
      "--bg-surface": "rgba(224, 161, 90, 0.08)",
      "--text-primary": "#F6EDE3",
      "--text-secondary": "#CDB8A2",
    },
  },
  {
    id: "agate",
    name: "玛瑙",
    theme: "dark",
    accent: "#D4725E",
    material: "none",
    opacity: 1,
    overrides: {
      "--bg-panel": "rgba(48, 28, 26, var(--overlay))",
      "--bg-surface": "rgba(212, 114, 94, 0.10)",
      "--bg-hover": "rgba(212, 114, 94, 0.16)",
      "--text-primary": "#F7E8E4",
      "--text-secondary": "#D2A89E",
      "--border": "rgba(212, 114, 94, 0.18)",
    },
  },
  {
    id: "jade",
    name: "翡翠",
    theme: "dark",
    accent: "#4DB892",
    material: "none",
    opacity: 1,
    overrides: {
      "--bg-panel": "rgba(22, 40, 34, var(--overlay))",
      "--bg-surface": "rgba(77, 184, 146, 0.10)",
      "--bg-hover": "rgba(77, 184, 146, 0.16)",
      "--text-primary": "#E4F5EE",
      "--text-secondary": "#9BC9B6",
      "--border": "rgba(77, 184, 146, 0.18)",
    },
  },
];

export const FONT_OPTIONS = [
  { id: "system", label: "系统默认", stack: '"Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI", sans-serif' },
  { id: "yahei", label: "微软雅黑", stack: '"Microsoft YaHei UI", "Microsoft YaHei", sans-serif' },
  { id: "pingfang", label: "苹方 / 思源", stack: '"PingFang SC", "Noto Sans SC", "Microsoft YaHei UI", sans-serif' },
  { id: "mono", label: "等宽字体", stack: '"Cascadia Mono", "Consolas", "Microsoft YaHei UI", monospace' },
] as const;

export const SWATCHES = ["#4C8DFF", "#5C9AFF", "#3A7A9C", "#6E7CFF", "#E0A15A", "#2F9E7A", "#D13438", "#7A5AF8", "#0E7C86", "#C45C26", "#222222", "#F4F4F4"];

export const BG_SWATCHES = [
  { name: "深空灰", color: "#1E1E24" },
  { name: "曜石黑", color: "#121216" },
  { name: "午夜蓝", color: "#182438" },
  { name: "墨松绿", color: "#162B24" },
  { name: "暮夜紫", color: "#261C38" },
  { name: "暖咖棕", color: "#2E231C" },
  { name: "象牙白", color: "#F5F5F7" },
  { name: "雾霾蓝", color: "#DCE6F2" },
  { name: "樱花粉", color: "#F5E1E8" },
];

/** 液态玻璃着色色票：含鲜明色，红色等可直接点；也可用自定义取色 */
export const LIQUID_TINT_SWATCHES = [
  { name: "朱红", color: "#E23B3B" },
  { name: "珊瑚橙", color: "#E87A3A" },
  { name: "琥珀黄", color: "#E0A15A" },
  { name: "松绿", color: "#2F9E7A" },
  { name: "雾蓝", color: "#3A7A9C" },
  { name: "天蓝", color: "#4C8DFF" },
  { name: "暮紫", color: "#7A5AF8" },
  { name: "樱花粉", color: "#F5E1E8" },
  { name: "象牙白", color: "#F5F5F7" },
  { name: "深空灰", color: "#1E1E24" },
];

/** 自定义图标像素的上下限，避免过小难点或过大挤爆布局 */
export const ICON_PX_MIN = 24;
export const ICON_PX_MAX = 96;
export const ICON_PX_DEFAULT = 48;

/** 自定义图标间距上下限（水平方向 px） */
export const ICON_GAP_MIN = 2;
export const ICON_GAP_MAX = 40;
export const ICON_GAP_DEFAULT = 14;

export function resolveIconPx(appearance: { iconSize?: string; iconPx?: number | null }) {
  const size = appearance.iconSize ?? "medium";
  if (size === "small") return 32;
  if (size === "large") return 64;
  if (size === "custom") {
    const raw = Number(appearance.iconPx ?? ICON_PX_DEFAULT);
    if (!Number.isFinite(raw)) return ICON_PX_DEFAULT;
    return Math.min(ICON_PX_MAX, Math.max(ICON_PX_MIN, Math.round(raw)));
  }
  return 48;
}

export function resolveIconGap(appearance: { iconGap?: string; iconGapPx?: number | null }) {
  const mode = appearance.iconGap ?? "medium";
  if (mode === "compact") return { gapX: 6, gapY: 4, gapPx: 6 };
  if (mode === "relaxed") return { gapX: 24, gapY: 20, gapPx: 24 };
  if (mode === "custom") {
    const raw = Number(appearance.iconGapPx ?? ICON_GAP_DEFAULT);
    const gapX = Number.isFinite(raw)
      ? Math.min(ICON_GAP_MAX, Math.max(ICON_GAP_MIN, Math.round(raw)))
      : ICON_GAP_DEFAULT;
    const gapY = Math.max(ICON_GAP_MIN, Math.round(gapX * 0.85));
    return { gapX, gapY, gapPx: gapX };
  }
  return { gapX: 14, gapY: 12, gapPx: 14 };
}

export function iconLayoutMetrics(
  iconPx: number,
  gap: { gapX: number; gapY: number } = { gapX: 14, gapY: 12 },
) {
  const px = Math.min(ICON_PX_MAX, Math.max(ICON_PX_MIN, Math.round(iconPx)));
  return {
    icon: px,
    cell: px + 44,
    tileH: px + 50,
    gapX: gap.gapX,
    gapY: gap.gapY,
  };
}

export function presetById(id: string) {
  return PRESETS.find((preset) => preset.id === id);
}

function hexToRgb(hex: string): [number, number, number] {
  const raw = hex.replace("#", "");
  const full = raw.length === 3 ? raw.split("").map((c) => c + c).join("") : raw;
  const num = Number.parseInt(full.slice(0, 6), 16);
  if (Number.isNaN(num)) return [76, 141, 255];
  return [(num >> 16) & 255, (num >> 8) & 255, num & 255];
}

function mix(hex: string, amount: number, dark: boolean) {
  const [r, g, b] = hexToRgb(hex);
  const target = dark ? 255 : 0;
  const channel = (value: number) => Math.round(value + (target - value) * amount);
  return `#${[channel(r), channel(g), channel(b)].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

export function overlayFor(opacity: number, _material: string) {
  const value = Math.min(1, Math.max(0.2, opacity));
  return value.toFixed(3);
}

/** 从 rgba()/rgb() 抽出通道，供质感层用 --panel-rgb 染色 */
function parseRgba(value: string): { r: number; g: number; b: number; a: number } | null {
  const m = value.match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)\s*(?:,\s*([\d.]+)\s*)?\)/i);
  if (!m) return null;
  return { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]), a: m[4] !== undefined ? Number(m[4]) : 1 };
}

export function isAdjusted(settings: Settings) {
  const preset = presetById(settings.appearance.skinId);
  if (!preset || settings.appearance.skinId === "custom") return false;
  const appearance = settings.appearance;
  // 透明度 / 质感是叠加项，不算「偏离预设」
  return (
    appearance.theme !== preset.theme ||
    appearance.accentColor.toLowerCase() !== preset.accent.toLowerCase() ||
    appearance.material !== preset.material
  );
}

/** 按表面明暗切换字色（液态玻璃跟桌面亮度走，不跟主题死绑） */
export function applyReadableText(tokens: Record<string, string>, darkSurface: boolean) {
  if (darkSurface) {
    tokens["--text-primary"] = "#FFFFFF";
    tokens["--text-secondary"] = "rgba(255,255,255,0.82)";
    tokens["--text-tertiary"] = "rgba(255,255,255,0.58)";
    tokens["--border"] = "rgba(255,255,255,0.22)";
    tokens["--bg-surface"] = "rgba(255,255,255,0.12)";
    tokens["--bg-hover"] = "rgba(255,255,255,0.16)";
    tokens["--bg-placeholder"] = "rgba(255,255,255,0.07)";
    tokens["--text-shadow-glass"] = "0 1px 2px rgba(0,0,0,0.65), 0 0 12px rgba(0,0,0,0.35)";
  } else {
    tokens["--text-primary"] = "#141414";
    tokens["--text-secondary"] = "#3D3D3D";
    tokens["--text-tertiary"] = "#5C5C5C";
    tokens["--border"] = "rgba(0,0,0,0.14)";
    tokens["--bg-surface"] = "rgba(255,255,255,0.5)";
    tokens["--bg-hover"] = "rgba(0,0,0,0.07)";
    tokens["--bg-placeholder"] = "rgba(0,0,0,0.04)";
    tokens["--text-shadow-glass"] = "0 1px 1px rgba(255,255,255,0.75), 0 0 8px rgba(255,255,255,0.35)";
  }
}

export function computeTokens(
  settings: Settings,
  systemDark: boolean,
  background?: string | null,
  /** 液态玻璃：桌面/垫图偏暗时 true，用于字色；null 则回退主题 */
  glassBackdropDark?: boolean | null,
) {
  const appearance = settings.appearance;
  const preset = presetById(appearance.skinId);
  const custom = settings.customSkins.find((skin) => skin.id === appearance.customSkinId);
  const theme = appearance.theme === "system" ? (systemDark ? "dark" : "light") : appearance.theme;
  const dark = theme === "dark";
  const accent =
    (dark
      ? appearance.accentColorDark || appearance.accentColor
      : appearance.accentColorLight || appearance.accentColor) || "#4C8DFF";
  const [ar, ag, ab] = hexToRgb(accent);
  const overlay = overlayFor(appearance.opacity, appearance.material);
  const panelRgb = dark ? "28, 28, 32" : "250, 250, 252";
  const base: Record<string, string> = dark
    ? {
        "--bg-panel": `rgba(${panelRgb}, ${overlay})`,
        "--bg-surface": "rgba(255,255,255,0.04)",
        "--bg-hover": "rgba(255,255,255,0.08)",
        "--bg-placeholder": "rgba(255,255,255,0.04)",
        "--text-primary": "#F2F2F2",
        "--text-secondary": "#B3B3B3",
        "--text-tertiary": "#8C8C8C",
        "--border": "rgba(255,255,255,0.08)",
        "--danger": "#FF6B6B",
        "--shadow": "0 12px 40px rgba(0,0,0,0.45)",
      }
    : {
        "--bg-panel": `rgba(${panelRgb}, ${overlay})`,
        "--bg-surface": "rgba(255,255,255,0.55)",
        "--bg-hover": "rgba(0,0,0,0.05)",
        "--bg-placeholder": "rgba(0,0,0,0.03)",
        "--text-primary": "#1A1A1A",
        "--text-secondary": "#5C5C5C",
        "--text-tertiary": "#8A8A8A",
        "--border": "rgba(0,0,0,0.08)",
        "--danger": "#D13438",
        "--shadow": "0 12px 40px rgba(0,0,0,0.12)",
      };
  const fontOption = FONT_OPTIONS.find((f) => f.id === (appearance.fontFamily ?? "system")) ?? FONT_OPTIONS[0];
  const fontSize = Math.min(20, Math.max(10, appearance.fontSize ?? 12));
  const uiStyle = appearance.uiStyle === "tile" || appearance.uiStyle === "flat" ? appearance.uiStyle : "rounded";
  const iconPx = resolveIconPx(appearance);
  const gap = resolveIconGap(appearance);
  // 磁贴：图标间距更紧
  const gapX = uiStyle === "tile" ? Math.max(2, Math.round(gap.gapX * 0.5)) : gap.gapX;
  const gapY = uiStyle === "tile" ? Math.max(2, Math.round(gap.gapY * 0.5)) : gap.gapY;
  const radii =
    uiStyle === "flat"
      ? { panel: "0px", item: "0px", button: "0px", card: "0px" }
      : uiStyle === "tile"
        ? { panel: "8px", item: "2px", button: "2px", card: "4px" }
        : { panel: "12px", item: "8px", button: "6px", card: "14px" };
  const tokens: Record<string, string> = {
    ...base,
    "--overlay": overlay,
    "--accent": accent,
    "--accent-hover": mix(accent, 0.12, !dark),
    "--bg-selected": `rgba(${ar}, ${ag}, ${ab}, ${dark ? 0.24 : 0.16})`,
    "--radius-panel": radii.panel,
    "--radius-item": radii.item,
    "--radius-button": radii.button,
    "--radius-card": radii.card,
    // 圆角：柔和底色选中；磁贴：四边 2px 描边；扁平：纯色块选中、无投影
    "--tile-selected-bg":
      uiStyle === "tile"
        ? "transparent"
        : `rgba(${ar}, ${ag}, ${ab}, ${uiStyle === "flat" ? (dark ? 0.4 : 0.28) : dark ? 0.24 : 0.16})`,
    "--tile-selected-shadow": uiStyle === "tile" ? "0 0 0 2px var(--accent)" : "none",
    "--shell-shadow":
      uiStyle === "flat"
        ? "none"
        : "var(--shadow), inset 0 1px 0 rgba(255, 255, 255, 0.1)",
    "--font-size": `${fontSize}px`,
    "--title-size": `${fontSize + 2}px`,
    "--title-weight": "600",
    "--gap-title-grid": "8px",
    "--gap-section": "24px",
    "--font": fontOption.stack,
    "--icon-px": `${iconPx}px`,
    "--cell": `${iconLayoutMetrics(iconPx, { gapX, gapY }).cell}px`,
    "--grid-col-gap": `${gapX}px`,
    "--grid-row-gap": `${gapY}px`,
  };
  const glass = isGlassTexture(appearance.texture);

  if (!glass) {
    // 默认模式：预设 ↔ 纯色二选一（后选覆盖），再叠透明度
    // 天青跟随系统：昼=雾蓝、夜=午夜
    if (appearance.skinId === "system-auto") {
      const mist = presetById("mist-blue");
      const midnight = presetById("midnight");
      const dual = dark ? midnight : mist;
      if (dual?.overrides) Object.assign(tokens, dual.overrides);
    } else if (preset?.overrides && appearance.skinId !== "custom") {
      Object.assign(tokens, preset.overrides);
    }
    if (appearance.skinId === "custom" && custom) applyCustom(tokens, custom);
    const panelToken = tokens["--bg-panel"];
    if (panelToken && panelToken.includes("var(--overlay)")) {
      tokens["--bg-panel"] = panelToken.replace(/var\(--overlay\)/g, overlay);
    }
    const solidColor =
      (appearance.bgMode ?? "solid") === "solid" && appearance.bgColor ? appearance.bgColor : null;
    if (solidColor) {
      const [r, g, b] = hexToRgb(solidColor);
      tokens["--bg-panel"] = `rgba(${r}, ${g}, ${b}, ${overlay})`;
      const luma = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
      if (luma >= 0.58) {
        tokens["--text-primary"] = "#1A1A1A";
        tokens["--text-secondary"] = "#5C5C5C";
        tokens["--text-tertiary"] = "#8A8A8A";
        tokens["--border"] = "rgba(0,0,0,0.10)";
        tokens["--bg-surface"] = "rgba(255,255,255,0.55)";
        tokens["--bg-hover"] = "rgba(0,0,0,0.06)";
        tokens["--bg-placeholder"] = "rgba(0,0,0,0.04)";
        tokens["--shadow"] = "0 12px 40px rgba(0,0,0,0.12)";
      } else {
        tokens["--text-primary"] = "#F2F2F2";
        tokens["--text-secondary"] = "#B3B3B3";
        tokens["--text-tertiary"] = "#8C8C8C";
        tokens["--border"] = "rgba(255,255,255,0.10)";
        tokens["--bg-surface"] = "rgba(255,255,255,0.06)";
        tokens["--bg-hover"] = "rgba(255,255,255,0.10)";
        tokens["--bg-placeholder"] = "rgba(255,255,255,0.04)";
        tokens["--shadow"] = "0 12px 40px rgba(0,0,0,0.45)";
      }
    }
  } else {
    // 玻璃：菜单/外观窗跟颜色模式；透出区字色跟壁纸（无探针时跟主题）
    const chromeDark = dark;
    tokens["--bg-panel"] = chromeDark ? "rgba(28, 28, 34, 0.92)" : "rgba(252, 252, 254, 0.94)";
    tokens["--shadow"] = chromeDark ? "0 16px 40px rgba(0,0,0,0.4)" : "0 14px 36px rgba(0,0,0,0.16)";
    tokens["--panel-rgb"] = chromeDark ? "28, 28, 34" : "252, 252, 254";
    applyReadableText(tokens, chromeDark);
    const glassDark = glassBackdropDark ?? chromeDark;
    if (glassDark) {
      tokens["--text-glass-primary"] = "#FFFFFF";
      tokens["--text-glass-secondary"] = "rgba(255,255,255,0.82)";
      tokens["--text-glass-tertiary"] = "rgba(255,255,255,0.58)";
      tokens["--text-shadow-glass"] = "0 1px 2px rgba(0,0,0,0.65), 0 0 12px rgba(0,0,0,0.35)";
    } else {
      tokens["--text-glass-primary"] = "#141414";
      tokens["--text-glass-secondary"] = "#3D3D3D";
      tokens["--text-glass-tertiary"] = "#5C5C5C";
      tokens["--text-shadow-glass"] = "0 1px 1px rgba(255,255,255,0.75), 0 0 8px rgba(255,255,255,0.35)";
    }
  }

  // 图片背景仍可垫在玻璃后（与预设/纯色无关）
  if (background) tokens["--skin-bg"] = `url("${background}")`;
  const panel = parseRgba(tokens["--bg-panel"] ?? "");
  if (panel) {
    tokens["--panel-rgb"] = `${Math.round(panel.r)}, ${Math.round(panel.g)}, ${Math.round(panel.b)}`;
  } else {
    tokens["--panel-rgb"] = dark ? "28, 28, 32" : "250, 250, 252";
  }
  // 菜单 / 设置 / 皮肤坞：始终用不透明底，不跟面板透明度一起变「看不清」
  if (panel) {
    tokens["--bg-chrome"] = `rgba(${Math.round(panel.r)}, ${Math.round(panel.g)}, ${Math.round(panel.b)}, 0.96)`;
  } else {
    tokens["--bg-chrome"] = dark ? "rgba(28, 28, 32, 0.96)" : "rgba(250, 250, 252, 0.97)";
  }
  if (glass) {
    tokens["--bg-chrome"] = tokens["--bg-panel"];
  }
  if (uiStyle === "flat") {
    // 扁平：去掉浮起阴影，直角硬边
    tokens["--shadow"] = "none";
    tokens["--shell-shadow"] = "none";
    tokens["--radius-panel"] = "0px";
    tokens["--radius-item"] = "0px";
    tokens["--radius-button"] = "0px";
    tokens["--radius-card"] = "0px";
    tokens["--tile-selected-shadow"] = "none";
  }
  tokens["--duration-show"] = "140ms";
  tokens["--duration-hide"] = "100ms";
  return { tokens, dark };
}

function applyCustom(tokens: Record<string, string>, skin: CustomSkin) {
  for (const [key, value] of Object.entries(skin.tokens)) {
    if (typeof value === "string" || typeof value === "number") {
      const name = key.startsWith("--") ? key : `--${key}`;
      tokens[name] = String(value);
    }
  }
}

export function currentTokens(settings: Settings) {
  const { tokens } = computeTokens(settings, settings.appearance.theme === "dark", null);
  return tokens;
}
