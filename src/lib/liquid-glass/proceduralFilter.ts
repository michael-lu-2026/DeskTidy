/**
 * 液态玻璃过程化 SVG 滤镜（无 feImage）。
 *
 * Chromium 的 backdrop-filter 路径会丢掉 feImage PNG，导致只有 blur、看起来像毛玻璃。
 * 对齐 vantezzen / Aave：用 feFlood + blur + Sobel 卷积在滤镜内生成边缘折射图。
 */

export interface ProceduralGlassParams {
  width: number;
  height: number;
  /** 边缘折射强度（位移 scale） */
  scale: number;
  /** 折射边缘宽度（高斯） */
  edge: number;
  /** 轻微 backdrop blur；液态应接近 0 */
  blur: number;
  /** 饱和度 */
  saturate: number;
  dpr: number;
}

export function liquidGlassParams(width: number, height: number): ProceduralGlassParams {
  const w = Math.max(80, Math.round(width));
  const h = Math.max(80, Math.round(height));
  const dpr = Math.min(2, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1);
  // 边缘折射：尺度跟短边走，避免大面板边缘太弱
  const scale = Math.round(Math.min(w, h) * 0.12);
  return {
    width: w,
    height: h,
    scale: Math.max(28, Math.min(72, scale)),
    edge: Math.max(3, Math.min(8, Math.min(w, h) * 0.012)),
    blur: 0.4,
    saturate: 1.55,
    dpr,
  };
}

export function clearGlassParams(width: number, height: number): ProceduralGlassParams {
  const base = liquidGlassParams(width, height);
  return {
    ...base,
    scale: Math.round(base.scale * 0.45),
    edge: base.edge * 1.2,
    blur: 3.5,
    saturate: 1.35,
  };
}

export function frostedGlassParams(width: number, height: number): ProceduralGlassParams {
  const base = liquidGlassParams(width, height);
  return {
    ...base,
    scale: Math.round(base.scale * 0.25),
    edge: base.edge * 1.4,
    blur: 16,
    saturate: 1.25,
  };
}

/** Sobel divisor 随 DPR 补偿，否则 2× 屏折射变弱 */
export function convolveDivisor(edge: number, dpr: number) {
  return Math.max(0.08, 0.22 / (edge * dpr * 0.35));
}
