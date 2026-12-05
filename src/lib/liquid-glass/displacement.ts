/**
 * 液态玻璃位移图 — 对齐 shuding/liquid-glass 的 SDF + feDisplacementMap 算法。
 * 液态档几乎不 blur，全靠折射；磨砂档才叠大模糊。
 */

export interface DisplacementMap {
  dataUrl: string;
  /** feDisplacementMap 的 scale（逻辑像素） */
  scale: number;
  /** 位移图像素尺寸 */
  width: number;
  height: number;
  /** 滤镜用的逻辑宽高（与壳一致） */
  filterWidth: number;
  filterHeight: number;
}

type Uv = { x: number; y: number };
type FragmentFn = (uv: Uv) => Uv;

const cache = new Map<string, DisplacementMap>();

function smoothStep(a: number, b: number, t: number) {
  const x = Math.min(1, Math.max(0, (t - a) / (b - a)));
  return x * x * (3 - 2 * x);
}

function length(x: number, y: number) {
  return Math.sqrt(x * x + y * y);
}

/** 与 shuding 一致的圆角矩形 SDF（uv 中心坐标系） */
function roundedRectSdf(x: number, y: number, width: number, height: number, radius: number) {
  const qx = Math.abs(x) - width + radius;
  const qy = Math.abs(y) - height + radius;
  return Math.min(Math.max(qx, qy), 0) + length(Math.max(qx, 0), Math.max(qy, 0)) - radius;
}

/** 液态：shuding 原版凸透镜 fragment */
export function liquidFragment(uv: Uv): Uv {
  const ix = uv.x - 0.5;
  const iy = uv.y - 0.5;
  const distanceToEdge = roundedRectSdf(ix, iy, 0.3, 0.2, 0.6);
  const displacement = smoothStep(0.8, 0, distanceToEdge - 0.15);
  const scaled = smoothStep(0, 1, displacement);
  return { x: ix * scaled + 0.5, y: iy * scaled + 0.5 };
}

/** 透明：更轻的透镜 */
export function clearFragment(uv: Uv): Uv {
  const ix = uv.x - 0.5;
  const iy = uv.y - 0.5;
  const d = roundedRectSdf(ix, iy, 0.32, 0.26, 0.55);
  const displacement = smoothStep(0.65, 0, d - 0.08);
  const scaled = 1 - displacement * 0.22;
  return { x: ix * scaled + 0.5, y: iy * scaled + 0.5 };
}

/** 磨砂：边缘轻折射即可，主要靠 blur */
export function frostedFragment(uv: Uv): Uv {
  const ix = uv.x - 0.5;
  const iy = uv.y - 0.5;
  const d = roundedRectSdf(ix, iy, 0.34, 0.3, 0.62);
  const edge = smoothStep(0.5, 0, d + 0.05);
  const scaled = 1 - edge * 0.18;
  return { x: ix * scaled + 0.5, y: iy * scaled + 0.5 };
}

/** @deprecated */
export const videoFragment = (ix: number, iy: number) => liquidFragment({ x: ix * 0.5 + 0.5, y: iy * 0.5 + 0.5 });
/** @deprecated */
export const lensFragment = (ix: number, iy: number) => clearFragment({ x: ix * 0.5 + 0.5, y: iy * 0.5 + 0.5 });

/**
 * 按 shuding 方式：先算像素位移，再归一化进 RG，scale = maxDisp/2。
 */
function buildMap(
  filterWidth: number,
  filterHeight: number,
  fragment: FragmentFn,
  dpr: number,
): DisplacementMap {
  const fw = Math.max(8, Math.round(filterWidth));
  const fh = Math.max(8, Math.round(filterHeight));
  const w = Math.max(8, Math.round(fw * dpr));
  const h = Math.max(8, Math.round(fh * dpr));
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) {
    return { dataUrl: "", scale: 0, width: w, height: h, filterWidth: fw, filterHeight: fh };
  }

  const raw: number[] = [];
  let maxScale = 0;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const pos = fragment({ x: x / w, y: y / h });
      const dx = pos.x * w - x;
      const dy = pos.y * h - y;
      maxScale = Math.max(maxScale, Math.abs(dx), Math.abs(dy));
      raw.push(dx, dy);
    }
  }
  maxScale = Math.max(1e-6, maxScale * 0.5);

  const image = ctx.createImageData(w, h);
  const data = image.data;
  let index = 0;
  for (let i = 0; i < data.length; i += 4) {
    data[i] = Math.min(255, Math.max(0, Math.round((raw[index++] / maxScale + 0.5) * 255)));
    data[i + 1] = Math.min(255, Math.max(0, Math.round((raw[index++] / maxScale + 0.5) * 255)));
    data[i + 2] = 0;
    data[i + 3] = 255;
  }
  ctx.putImageData(image, 0, 0);

  return {
    dataUrl: canvas.toDataURL("image/png"),
    // 逻辑像素 scale（除以 dpr），与 shuding 一致
    scale: maxScale / dpr,
    width: w,
    height: h,
    filterWidth: fw,
    filterHeight: fh,
  };
}

export type DisplacementKind = "liquid" | "clear" | "frosted" | "video" | "lens";

function normalizeKind(kind: DisplacementKind): "liquid" | "clear" | "frosted" {
  if (kind === "lens" || kind === "clear") return "clear";
  if (kind === "frosted") return "frosted";
  return "liquid";
}

export function getDisplacementMap(
  kind: DisplacementKind,
  width: number,
  height: number,
  dpr = Math.min(2, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1),
): DisplacementMap {
  const resolved = normalizeKind(kind);
  const key = `${resolved}:${Math.round(width)}x${Math.round(height)}@${dpr.toFixed(2)}`;
  const hit = cache.get(key);
  if (hit) return hit;
  const fragment =
    resolved === "clear" ? clearFragment : resolved === "frosted" ? frostedFragment : liquidFragment;
  const map = buildMap(width, height, fragment, dpr);
  cache.set(key, map);
  if (cache.size > 24) {
    const first = cache.keys().next().value;
    if (first) cache.delete(first);
  }
  return map;
}

export function clearDisplacementCache() {
  cache.clear();
}
