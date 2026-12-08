/**
 * 面板质感：
 * - default：走预设 / 纯色 + 透明度（无玻璃层）
 * - liquid / clear / frosted：纯质感样式，不用预设色与纯色底
 *
 * 参考：shuding/liquid-glass、rdev/liquid-glass-react、Moonvy 周刊 169
 */
import type { DisplacementMap } from "@/lib/liquid-glass/displacement";

export type TextureId = "default" | "liquid" | "clear" | "frosted";

export interface TextureContext {
  width: number;
  height: number;
  radius: number;
  accent: string;
  /** 0.2–1：默认模式=面板 alpha；玻璃模式=玻璃浓淡 */
  opacity: number;
  dark: boolean;
  animations: boolean;
  /** 液态玻璃叠加纯色（#RRGGBB），叠在折射层上改色调 */
  glassTint?: string | null;
}

function hexToRgb(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function hexToRgba(hex: string, alpha: number): string | null {
  const rgb = hexToRgb(hex);
  if (!rgb) return null;
  const [r, g, b] = rgb;
  return `rgba(${r},${g},${b},${alpha.toFixed(3)})`;
}

/** 0–1，用来决定着色该不该加重（深色要更不透明才看得见） */
function hexLuma(hex: string): number {
  const rgb = hexToRgb(hex);
  if (!rgb) return 0.5;
  const [r, g, b] = rgb;
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
}

export interface TextureStyle {
  id: TextureId;
  label: string;
  vars: Record<string, string>;
  className: string;
  displacement: DisplacementMap | null;
  aberration: boolean;
  elasticity: number;
}

export interface TextureRecipe {
  id: TextureId;
  label: string;
  description: string;
  /** 是否纯玻璃模式（隐藏预设/纯色） */
  glass: boolean;
  build: (ctx: TextureContext) => TextureStyle;
}

function clamp(n: number, min: number, max: number) {
  return Math.min(max, Math.max(min, n));
}

function baseVars(partial: Record<string, string>): Record<string, string> {
  return {
    "--glass-blur": "0px",
    "--glass-saturate": "100%",
    "--glass-contrast": "1",
    "--glass-brightness": "1",
    "--glass-fill": "transparent",
    "--glass-tint": "transparent",
    "--glass-border": "none",
    "--glass-inset-a": "none",
    "--glass-inset-b": "none",
    "--glass-shadow": "none",
    "--glass-filter-url": "none",
    "--glass-shell-alpha": "0",
    "--glass-color-alpha": "0",
    "--glass-disp-scale": "0",
    ...partial,
  };
}

/** 默认：无玻璃层，外观完全由预设/纯色决定 */
export function buildDefaultTexture(_ctx: TextureContext): TextureStyle {
  return {
    id: "default",
    label: "默认",
    className: "texture-default",
    aberration: false,
    elasticity: 0,
    displacement: null,
    vars: baseVars({}),
  };
}

/**
 * 液态玻璃 — 对齐 Figma「iOS 27 Liquid Glass Material」Glass 组件：
 * fill #F8F8F8 @ 6% + 多层 INNER_SHADOW 明暗 + 外侧细描边；
 * 折射仍由过程化 SVG 滤镜近似 Figma 的 GLASS effect。
 */
export function buildLiquidTexture(ctx: TextureContext): TextureStyle {
  const o = clamp(ctx.opacity, 0.2, 1);
  const tintHex = (ctx.glassTint ?? "").trim();
  const hasTint = !!tintHex && !!hexToRgb(tintHex);
  // 无着色：Figma 浅雾；有着色：先垫一层更明显的浅色雾，再叠色调，肉眼能看出变化
  const fillA = hasTint
    ? clamp(0.14 + (1 - o) * 0.1, 0.12, 0.26)
    : clamp(0.06 + (1 - o) * 0.04, 0.04, 0.12);
  const liquidOpacity = clamp(0.5 + (1 - o) * 0.3, 0.45, 0.85);
  // 深色色票 alpha 加高，浅色中等；再随浓淡滑杆略调
  const luma = hasTint ? hexLuma(tintHex) : 0.5;
  const tintBase = luma < 0.28 ? 0.42 : luma < 0.55 ? 0.34 : 0.28;
  const tintA = clamp(tintBase + (1 - o) * 0.2, 0.26, 0.58);
  const tint = hasTint ? hexToRgba(tintHex, tintA) : null;
  return {
    id: "liquid",
    label: "液态玻璃",
    className: "texture-liquid",
    aberration: true,
    elasticity: 0,
    displacement: null,
    vars: baseVars({
      "--glass-shell-alpha": "0",
      "--glass-color-alpha": "0",
      "--glass-blur": "0.4px",
      "--glass-contrast": "1.05",
      "--glass-brightness": "1.08",
      "--glass-saturate": "160%",
      "--glass-fill": `rgba(248,248,248,${fillA.toFixed(3)})`,
      "--glass-tint": tint ?? "transparent",
      "--glass-liquid-opacity": liquidOpacity.toFixed(3),
      // 直接搬 Figma Glass 的 INNER_SHADOW 栈（上下硬高光 + 左右暗角 + 大范围柔光）
      "--glass-inset-a": [
        "inset 0 -2px 0 rgba(255,255,255,0.35)",
        "inset 0 2px 0 rgba(255,255,255,0.35)",
        "inset 4px 0 14px rgba(0,0,0,0.08)",
        "inset -4px 0 14px rgba(0,0,0,0.08)",
      ].join(", "),
      "--glass-inset-b": [
        "inset 0 -14px 34px rgba(255,255,255,0.04)",
        "inset 0 6px 10px rgba(255,255,255,0.02)",
        "inset 0 4px 4px rgba(255,255,255,0.45)",
        "inset 0 -4px 4px rgba(255,255,255,0.45)",
      ].join(", "),
      "--glass-shadow": ctx.dark
        ? "0 2px 14px rgba(0,0,0,0.45)"
        : "0 2px 10px rgba(0,0,0,0.10)",
      "--glass-stroke": ctx.dark ? "rgba(255,255,255,0.28)" : "rgba(0,0,0,0.40)",
      "--glass-border": "none",
    }),
  };
}

/**
 * 透明玻璃 — 轻折射 + 轻度雾面（仍比磨砂透）
 */
export function buildClearTexture(ctx: TextureContext): TextureStyle {
  const o = clamp(ctx.opacity, 0.2, 1);
  const wash = ctx.dark
    ? `rgba(255,255,255,${(0.05 + (1 - o) * 0.06).toFixed(3)})`
    : `rgba(255,255,255,${(0.1 + (1 - o) * 0.08).toFixed(3)})`;
  return {
    id: "clear",
    label: "透明玻璃",
    className: "texture-clear",
    aberration: false,
    elasticity: 0,
    displacement: null,
    vars: baseVars({
      "--glass-shell-alpha": "0",
      "--glass-color-alpha": "0",
      "--glass-blur": `${clamp(3 + (1 - o) * 5, 2.5, 9).toFixed(1)}px`,
      "--glass-saturate": "150%",
      "--glass-contrast": "1.05",
      "--glass-brightness": "1.05",
      "--glass-fill": wash,
      "--glass-tint": "transparent",
      "--glass-inset-a": "inset 1px 1px 1px rgba(255,255,255,0.55)",
      "--glass-inset-b": "inset -1px -1px 1px rgba(255,255,255,0.12)",
      "--glass-shadow": "0 12px 32px rgba(0,0,0,0.22)",
      "--glass-border": "none",
    }),
  };
}

/**
 * 磨砂玻璃 — 大模糊雾面（这才是「毛玻璃」）
 */
export function buildFrostedTexture(ctx: TextureContext): TextureStyle {
  const o = clamp(ctx.opacity, 0.2, 1);
  const overLight = !ctx.dark;
  const fill = overLight ? 0.22 + (1 - o) * 0.12 : 0.14 + (1 - o) * 0.1;
  return {
    id: "frosted",
    label: "磨砂玻璃",
    className: "texture-frosted",
    aberration: false,
    elasticity: ctx.animations ? 0.12 : 0,
    displacement: null,
    vars: baseVars({
      "--glass-shell-alpha": "0.04",
      "--glass-color-alpha": "0",
      "--glass-blur": `${clamp((overLight ? 18 : 14) + (1 - o) * 10, 14, 32).toFixed(1)}px`,
      "--glass-saturate": "140%",
      "--glass-contrast": "1.05",
      "--glass-fill": overLight
        ? `rgba(255,255,255,${fill.toFixed(3)})`
        : `rgba(20,20,28,${fill.toFixed(3)})`,
      "--glass-tint": overLight ? "rgba(0,0,0,0.06)" : "rgba(255,255,255,0.04)",
      "--glass-inset-a": "inset 0 0 0 0.5px rgba(255,255,255,0.45)",
      "--glass-inset-b": "inset 0 1px 3px rgba(255,255,255,0.2), inset 0 1px 6px rgba(0,0,0,0.28)",
      "--glass-shadow": overLight
        ? "0 14px 40px rgba(0,0,0,0.22)"
        : "0 16px 44px rgba(0,0,0,0.4)",
      "--glass-border": "none",
    }),
  };
}

export const TEXTURE_RECIPES: TextureRecipe[] = [
  {
    id: "default",
    label: "默认",
    description: "使用预设或纯色，再叠透明度。",
    glass: false,
    build: buildDefaultTexture,
  },
  {
    id: "liquid",
    label: "液态玻璃",
    description: "清晰折射透镜（几乎不模糊），对标 Apple / shuding 液态玻璃。",
    glass: true,
    build: buildLiquidTexture,
  },
  {
    id: "clear",
    label: "透明玻璃",
    description: "高透 + 轻度雾面，细描边高光。",
    glass: true,
    build: buildClearTexture,
  },
  {
    id: "frosted",
    label: "磨砂玻璃",
    description: "大模糊雾面毛玻璃。",
    glass: true,
    build: buildFrostedTexture,
  },
];

/** 兼容旧配置 video/lens → liquid/clear */
export function resolveTextureId(raw?: string | null): TextureId {
  if (raw === "liquid" || raw === "video") return "liquid";
  if (raw === "clear" || raw === "lens") return "clear";
  if (raw === "frosted") return "frosted";
  if (raw === "default" || raw === "none" || !raw) return "default";
  return "default";
}

export function isGlassTexture(raw?: string | null): boolean {
  return resolveTextureId(raw) !== "default";
}

export function getTextureRecipe(id?: string | null): TextureRecipe {
  const resolved = resolveTextureId(id);
  return TEXTURE_RECIPES.find((item) => item.id === resolved) ?? TEXTURE_RECIPES[0];
}

export function buildTextureStyle(id: string | null | undefined, ctx: TextureContext): TextureStyle {
  return getTextureRecipe(id).build(ctx);
}
