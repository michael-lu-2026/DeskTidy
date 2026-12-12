// 侧身小黑猫骨架：躯干、四条腿、尾巴由几个关节点算出，头部直接用视频描出的那张脸。
// 坐标单位与 cat-idle.svg 相同（视频像素）；f 朝前、u 朝上，原点在身体正下方的地面。
import { CAT_HEAD } from "./catHead";

export type V = readonly [number, number];

export interface Pose {
  hip: V;
  chest: V;
  /** 脊背拱起的程度，正数向上拱 */
  bend: number;
  neck: V;
  headRot: number;
  /** 四只脚掌的位置：前近、前远、后近、后远 */
  fl: V;
  fl2: V;
  hl: V;
  hl2: V;
  /** 尾巴：两个控制点和尾尖 */
  tail: readonly [V, V, V];
}

const P = (hip: V, chest: V, bend: number, neck: V, headRot: number, fl: V, fl2: V, hl: V, hl2: V, tail: readonly [V, V, V]): Pose => ({
  hip, chest, bend, neck, headRot, fl, fl2, hl, hl2, tail,
});

/** 蓄力：压低身子，后腿收紧 */
export const CROUCH = P([-120, 170], [135, 150], 30, [205, 185], -7, [200, 38], [160, 38], [-85, 38], [-45, 38], [[-300, 190], [-430, 230], [-500, 350]]);
/** 起跳：身体拉直，前腿前伸、后腿蹬直 */
export const LAUNCH = P([-195, 215], [195, 240], -8, [265, 290], 5, [440, 250], [410, 205], [-440, 150], [-405, 120], [[-390, 260], [-540, 230], [-660, 270]]);
/** 腾空最高点：弓背收腿 */
export const AIR = P([-150, 225], [150, 240], 44, [222, 292], 0, [265, 95], [228, 78], [-55, 78], [-98, 66], [[-330, 330], [-440, 420], [-540, 500]]);
/** 下落：前腿探向落点，尾巴扬起保持平衡 */
export const REACH = P([-165, 255], [150, 215], 26, [222, 272], 8, [300, 42], [258, 22], [-40, 112], [-86, 96], [[-300, 400], [-365, 545], [-300, 665]]);
/** 四脚着地：身体被冲力压低 */
export const LAND = P([-128, 188], [140, 148], 36, [212, 186], -8, [190, 38], [146, 38], [-152, 38], [-104, 38], [[-290, 380], [-335, 560], [-245, 680]]);

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const lerpV = (a: V, b: V, t: number): V => [lerp(a[0], b[0], t), lerp(a[1], b[1], t)];

export function mixPose(a: Pose, b: Pose, t: number): Pose {
  return {
    hip: lerpV(a.hip, b.hip, t),
    chest: lerpV(a.chest, b.chest, t),
    bend: lerp(a.bend, b.bend, t),
    neck: lerpV(a.neck, b.neck, t),
    headRot: lerp(a.headRot, b.headRot, t),
    fl: lerpV(a.fl, b.fl, t),
    fl2: lerpV(a.fl2, b.fl2, t),
    hl: lerpV(a.hl, b.hl, t),
    hl2: lerpV(a.hl2, b.hl2, t),
    tail: [lerpV(a.tail[0], b.tail[0], t), lerpV(a.tail[1], b.tail[1], t), lerpV(a.tail[2], b.tail[2], t)],
  };
}

const BODY = "#07080b";
const TORSO_W = 212;
const LEG_W = 66;
const PAW_R = 40;
const TAIL_W = 80;
const TAIL_TIP_R = 43;
const HEAD_SCALE = 0.9;
/** 整只猫俯仰时绕这一点转（身体中心） */
export const PITCH_PIVOT_U = 230;

// 两段腿的反解：给定关节和脚掌位置，算出膝/肘的位置。bend=1 向前弯，-1 向后弯
function knee(j: V, p: V, a: number, b: number, bend: number): { k: V; p: V } {
  let dx = p[0] - j[0];
  let dy = p[1] - j[1];
  let d = Math.hypot(dx, dy) || 1;
  const reach = a + b - 2;
  if (d > reach) {
    dx *= reach / d;
    dy *= reach / d;
    d = reach;
  }
  const min = Math.abs(a - b) + 2;
  if (d < min) d = min;
  const cos = Math.max(-1, Math.min(1, (a * a + d * d - b * b) / (2 * a * d)));
  const ang = Math.atan2(dy, dx) + bend * Math.acos(cos);
  return { k: [j[0] + Math.cos(ang) * a, j[1] + Math.sin(ang) * a], p: [j[0] + dx, j[1] + dy] };
}

// 骨架用 f/u，画到 SVG 里时朝左、y 向下
const sx = (v: V) => (-v[0]).toFixed(1);
const sy = (v: V) => (-v[1]).toFixed(1);
const pt = (v: V) => `${sx(v)} ${sy(v)}`;

const NS = "http://www.w3.org/2000/svg";
function el<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>, parent: Element): SVGElementTagNameMap[K] {
  const node = document.createElementNS(NS, tag);
  for (const key in attrs) node.setAttribute(key, String(attrs[key]));
  parent.appendChild(node);
  return node;
}

export interface Rig {
  root: SVGGElement;
  set(pose: Pose): void;
}

export function createRig(parent: Element): Rig {
  const root = el("g", {}, parent);
  const stroke = (width: number) => ({ fill: "none", stroke: BODY, "stroke-width": width, "stroke-linecap": "round", "stroke-linejoin": "round" });
  const tail = el("path", stroke(TAIL_W), root);
  const tailTip = el("circle", { r: TAIL_TIP_R, fill: BODY }, root);
  const farLegs = el("path", stroke(LEG_W), root);
  const torso = el("path", stroke(TORSO_W), root);
  const nearLegs = el("path", stroke(LEG_W), root);
  const paws = [0, 1, 2, 3].map(() => el("circle", { r: PAW_R, fill: BODY }, root));
  const head = el("g", {}, root);
  el("path", { d: CAT_HEAD.silhouette, fill: BODY }, head);
  el("path", { d: CAT_HEAD.ears, fill: "#17151c" }, head);
  el("path", { d: CAT_HEAD.lines, fill: "#2d2b32" }, head);
  el("path", { d: CAT_HEAD.whiskers, fill: "none", stroke: BODY, "stroke-width": 6, "stroke-linecap": "round" }, head);
  el("path", { d: CAT_HEAD.iris, fill: "#9beb59", "fill-rule": "evenodd" }, head);
  el("path", { d: CAT_HEAD.glint, fill: "#fff" }, head);

  const leg = (j: V, p: V, a: number, b: number, bend: number) => {
    const r = knee(j, p, a, b, bend);
    return { d: `M${pt(j)}L${pt(r.k)}L${pt(r.p)}`, paw: r.p };
  };

  return {
    root,
    set(pose) {
      const { hip, chest } = pose;
      // 脊背：胯到胸的一条弧线
      const mx = (hip[0] + chest[0]) / 2;
      const my = (hip[1] + chest[1]) / 2;
      const len = Math.hypot(chest[0] - hip[0], chest[1] - hip[1]) || 1;
      const nx = -(chest[1] - hip[1]) / len;
      const ny = (chest[0] - hip[0]) / len;
      const ctrl: V = [mx + nx * pose.bend * 2, my + ny * pose.bend * 2];
      torso.setAttribute("d", `M${pt(hip)}Q${pt(ctrl)} ${pt(chest)}`);

      const shoulder: V = [chest[0] + 12, chest[1] - 42];
      const haunch: V = [hip[0] - 12, hip[1] - 42];
      const f1 = leg(shoulder, pose.fl, 108, 108, -1);
      const f2 = leg([shoulder[0] - 26, shoulder[1] + 8], pose.fl2, 108, 108, -1);
      const h1 = leg(haunch, pose.hl, 124, 118, 1);
      const h2 = leg([haunch[0] + 26, haunch[1] + 8], pose.hl2, 124, 118, 1);
      nearLegs.setAttribute("d", f1.d + h1.d);
      farLegs.setAttribute("d", f2.d + h2.d);
      [f1.paw, f2.paw, h1.paw, h2.paw].forEach((p, i) => {
        paws[i].setAttribute("cx", sx(p));
        paws[i].setAttribute("cy", sy(p));
      });

      const base: V = [hip[0] - 62, hip[1] + 22];
      tail.setAttribute("d", `M${pt(base)}C${pt(pose.tail[0])} ${pt(pose.tail[1])} ${pt(pose.tail[2])}`);
      tailTip.setAttribute("cx", sx(pose.tail[2]));
      tailTip.setAttribute("cy", sy(pose.tail[2]));

      const [px, py] = CAT_HEAD.pivot;
      head.setAttribute(
        "transform",
        `translate(${pt(pose.neck)}) rotate(${pose.headRot.toFixed(2)}) scale(${HEAD_SCALE}) translate(${-px} ${-py})`,
      );
    },
  };
}
