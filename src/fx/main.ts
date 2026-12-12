// 悬浮窗小猫点击后的过场：蓄力 → 跃起 → 中途四脚落地 → 再跃到面板位置蹲下 → 化成粒子变成窗口。
// 这个页面铺在一个透明、鼠标穿透的置顶窗口里，由后端在点击时显示，播完后隐藏。
import catIdleSvg from "@/assets/cat-idle.svg?raw";
import { AIR, CROUCH, LAND, LAUNCH, PITCH_PIVOT_U, REACH, createRig, mixPose, type Pose, type V } from "./catRig";

/** 后端发来的一次过场：坐标都是屏幕物理像素 */
interface PouncePayload {
  run: number;
  win: { x: number; y: number };
  cat: { x: number; y: number };
  panel: { x: number; y: number; w: number; h: number };
  look: Look | null;
}

/** 悬浮窗页面顺手带过来的外观信息 */
interface Look {
  /** 尾巴动画当时播到的毫秒数，用来让接手的那一帧尾巴位置一致 */
  tail: number | null;
  /** 面板底色和圆角，粒子最后凝成的窗口形状用它 */
  color: [number, number, number] | null;
  radius: number | null;
}

interface Rect { x: number; y: number; w: number; h: number }

const K = 66 / 1110; // cat-idle.svg 的一个单位在屏幕上的大小
const BOX = 66;
// 坐着的猫脚下的那一点（相对 66px 方框左上角），跳跃时以它为落点
const FOOT: V = [(505 - 13) * K, (936 + 57) * K];

const ANTIC = 160;
const LANDING = 110;
const SETTLE = 180;
const VEIL_FROM = 70;
const VEIL_FORM = 200;
const REVEAL_AT = 230;
const VEIL_FADE = 320;
const DISSOLVE_MIN = 620;

const clamp01 = (v: number) => Math.max(0, Math.min(1, v));
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const smooth = (t: number) => { const c = clamp01(t); return c * c * (3 - 2 * c); };
const easeOut = (t: number) => 1 - Math.pow(1 - clamp01(t), 3);
const easeIn = (t: number) => Math.pow(clamp01(t), 2);

const tauri = "__TAURI_INTERNALS__" in window;

const style = document.createElement("style");
style.textContent = `
html,body{margin:0;height:100%;background:transparent;overflow:hidden}
#fx-cat{position:absolute;left:0;top:0;width:0;height:0;filter:drop-shadow(0 2px 5px rgba(0,0,0,.45));will-change:transform}
#fx-rig{position:absolute;left:0;top:0;width:1px;height:1px;overflow:visible}
#fx-art{position:absolute;left:0;top:0;width:${BOX}px;height:${BOX}px;transform-origin:${FOOT[0]}px ${FOOT[1]}px}
#fx-art svg{display:block;width:100%;height:100%;overflow:visible}
#fx-canvas{position:absolute;left:0;top:0}
`;
document.head.appendChild(style);

const stage = document.createElement("div");
stage.style.cssText = "position:fixed;inset:0;pointer-events:none;visibility:hidden";
stage.innerHTML = `<canvas id="fx-canvas"></canvas><div id="fx-cat"><svg id="fx-rig"></svg><span id="fx-art">${catIdleSvg}</span></div>`;
document.body.appendChild(stage);
const canvas = stage.querySelector<HTMLCanvasElement>("#fx-canvas")!;
const ctx = canvas.getContext("2d")!;
const art = stage.querySelector<HTMLElement>("#fx-art")!;
const rig = createRig(stage.querySelector("#fx-rig")!);

function setTailTime(ms: number) {
  for (const anim of art.getAnimations({ subtree: true })) {
    anim.pause();
    anim.currentTime = ms;
  }
}

interface Particle { ox: number; oy: number; tx: number; ty: number; delay: number; life: number; size: number; green: boolean; wob: number }

interface Plan {
  run: number;
  start: V;
  mid: V;
  end: V;
  dir: 1 | -1;
  h1: number;
  h2: number;
  tHop1: number;
  tLand: number;
  tHop2: number;
  tSettle: number;
  tDissolve: number;
  panel: Rect;
  color: [number, number, number];
  radius: number;
  canvas: Rect;
  particles: Particle[];
  tailStart: number;
}

function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// 在猫的轮廓里均匀取点，作为粒子的出发位置
function sampleCat(): { x: number; y: number; green: boolean }[] {
  const svg = art.querySelector("svg")!;
  const paths = [...svg.querySelectorAll("path")] as SVGPathElement[];
  const solid = paths.filter((p) => (p.getAttribute("fill") || "") === "#07080b");
  const iris = svg.querySelector<SVGPathElement>(".cat-idle-iris");
  const out: { x: number; y: number; green: boolean }[] = [];
  const step = 2.3;
  const pt = svg.createSVGPoint();
  for (let y = step / 2; y < BOX; y += step) {
    for (let x = step / 2; x < BOX; x += step) {
      pt.x = 13 + x / K;
      pt.y = -57 + y / K;
      if (iris && iris.isPointInFill(pt)) out.push({ x, y, green: true });
      else if (solid.some((p) => p.isPointInFill(pt))) out.push({ x, y, green: false });
    }
  }
  return out;
}

function makePlan(job: PouncePayload): Plan {
  const dpr = window.devicePixelRatio || 1;
  const css = (v: number, origin: number) => (v - origin) / dpr;
  const box: V = [css(job.cat.x, job.win.x) + 1, css(job.cat.y, job.win.y) + 1];
  const panel: Rect = { x: css(job.panel.x, job.win.x), y: css(job.panel.y, job.win.y), w: job.panel.w / dpr, h: job.panel.h / dpr };
  const start: V = [box[0] + FOOT[0], box[1] + FOOT[1]];
  const end: V = [panel.x + panel.w / 2 - BOX / 2 + FOOT[0], panel.y + panel.h / 2 - BOX / 2 + FOOT[1]];
  const mid: V = [lerp(start[0], end[0], 0.48), lerp(start[1], end[1], 0.48)];
  const dist = (a: V, b: V) => Math.hypot(b[0] - a[0], b[1] - a[1]);
  const height = (d: number) => Math.max(30, Math.min(110, d * 0.3));
  const hopMs = (d: number) => Math.max(240, Math.min(360, 220 + d * 0.16));
  const d1 = dist(start, mid);
  const d2 = dist(mid, end);
  const tHop1 = ANTIC;
  const tLand = tHop1 + hopMs(d1);
  const tHop2 = tLand + LANDING;
  const tSettle = tHop2 + hopMs(d2);
  const tDissolve = tSettle + SETTLE;

  const pad = 48;
  const x0 = Math.min(panel.x, end[0] - BOX) - pad;
  const y0 = Math.min(panel.y, end[1] - BOX) - pad;
  const x1 = Math.max(panel.x + panel.w, end[0] + BOX) + pad;
  const y1 = Math.max(panel.y + panel.h, end[1] + BOX) + pad;

  const rand = rng(job.run * 7919 + 17);
  const endBox: V = [end[0] - FOOT[0], end[1] - FOOT[1]];
  const particles: Particle[] = [];
  for (const s of sampleCat()) {
    // 每个采样点放出两颗：一颗飞向窗口边框一带，一颗落在窗口里面
    for (let i = 0; i < 2; i++) {
      let tx: number;
      let ty: number;
      if (i === 0) {
        const along = rand() * 2 * (panel.w + panel.h);
        const inset = rand() * 14;
        if (along < panel.w) { tx = panel.x + along; ty = panel.y + inset; }
        else if (along < panel.w + panel.h) { tx = panel.x + panel.w - inset; ty = panel.y + along - panel.w; }
        else if (along < 2 * panel.w + panel.h) { tx = panel.x + along - panel.w - panel.h; ty = panel.y + panel.h - inset; }
        else { tx = panel.x + inset; ty = panel.y + along - 2 * panel.w - panel.h; }
      } else {
        tx = panel.x + rand() * panel.w;
        ty = panel.y + rand() * panel.h;
      }
      particles.push({
        ox: endBox[0] + s.x + (rand() - 0.5) * 1.6,
        oy: endBox[1] + s.y + (rand() - 0.5) * 1.6,
        tx,
        ty,
        delay: rand() * 130,
        life: 400 + rand() * 300,
        size: 1.2 + rand() * 1.9,
        green: s.green || rand() < 0.2,
        wob: (rand() - 0.5) * 52,
      });
    }
  }

  return {
    run: job.run,
    start, mid, end,
    dir: end[0] - start[0] > 0 ? -1 : 1,
    h1: height(d1), h2: height(d2),
    tHop1, tLand, tHop2, tSettle, tDissolve,
    panel,
    color: job.look?.color ?? [30, 30, 34],
    radius: job.look?.radius ?? 12,
    canvas: { x: Math.floor(x0), y: Math.floor(y0), w: Math.ceil(x1 - x0), h: Math.ceil(y1 - y0) },
    particles,
    tailStart: job.look?.tail ?? 0,
  };
}

function hopPose(s: number): Pose {
  if (s < 0.16) return mixPose(CROUCH, LAUNCH, easeOut(s / 0.16));
  if (s < 0.5) return mixPose(LAUNCH, AIR, smooth((s - 0.16) / 0.34));
  if (s < 0.86) return mixPose(AIR, REACH, smooth((s - 0.5) / 0.36));
  return REACH;
}

// 一次跃起：水平匀速、竖直抛物线；身体跟着速度方向俯仰
function hop(a: V, b: V, h: number, s: number): { pos: V; pitch: number } {
  const pos: [number, number] = [lerp(a[0], b[0], s), lerp(a[1], b[1], s) - h * 4 * s * (1 - s)];
  const vx = b[0] - a[0];
  const vy = b[1] - a[1] - h * 4 * (1 - 2 * s);
  // 猫总是面朝前进方向，所以只看水平速度的大小；抬头为正
  const raw = (Math.atan2(-vy, Math.max(Math.abs(vx), 1)) * 180) / Math.PI;
  const pitch = Math.max(-30, Math.min(46, raw * 0.75)) * smooth(s / 0.12);
  // 快落地时身体前倾，把整只猫托高一点，让前爪正好踩在落点上
  pos[1] -= lift(hopPose(s), pitch) * smooth((s - 0.6) / 0.4);
  return { pos, pitch };
}

// 身体俯仰后最低的那只脚掌会低于地面多少（屏幕像素）
function lift(pose: Pose, pitch: number): number {
  const rad = (pitch * Math.PI) / 180;
  let low = Infinity;
  for (const paw of [pose.fl, pose.fl2, pose.hl, pose.hl2]) {
    low = Math.min(low, PITCH_PIVOT_U + paw[0] * Math.sin(rad) + (paw[1] - PITCH_PIVOT_U) * Math.cos(rad));
  }
  return Math.max(0, 38 - low) * K;
}

// 正面坐姿的头和侧身骨架的头差多远：换图时让两张脸叠在一起，避免出现重影
const headShift = (dir: number): V => [3.3 - 14.1 * dir, 4];
const shifted = (p: V, d: V, k: number): V => [p[0] + d[0] * k, p[1] + d[1] * k];

// 身体俯仰时头往回带一些，视线大致保持水平
const level = (pose: Pose, pitch: number): Pose => ({ ...pose, headRot: pose.headRot - pitch * 0.6 });

function placeRig(pos: V, pitch: number, dir: number, opacity: number) {
  rig.root.setAttribute(
    "transform",
    `translate(${pos[0].toFixed(2)} ${pos[1].toFixed(2)}) scale(${(K * dir).toFixed(5)} ${K.toFixed(5)}) rotate(${pitch.toFixed(2)} 0 ${-PITCH_PIVOT_U})`,
  );
  rig.root.style.opacity = opacity.toFixed(3);
}

function placeArt(foot: V, scaleX: number, scaleY: number, opacity: number) {
  art.style.transform = `translate(${(foot[0] - FOOT[0]).toFixed(2)}px, ${(foot[1] - FOOT[1]).toFixed(2)}px) scale(${scaleX.toFixed(3)}, ${scaleY.toFixed(3)})`;
  art.style.opacity = opacity.toFixed(3);
}

let artTail = -1;
function useTail(ms: number) {
  if (artTail !== ms) {
    artTail = ms;
    setTailTime(ms);
  }
}

function drawCat(plan: Plan, t: number) {
  const { start, mid, end, dir } = plan;
  if (t < plan.tHop1) {
    // 蓄力：坐着的猫往下一沉，换成侧身的蹲伏姿势
    const a = t / ANTIC;
    const e = easeOut(a);
    useTail(plan.tailStart);
    const c = smooth((a - 0.3) / 0.45);
    const d = headShift(dir);
    // 点击时鼠标正悬在猫身上，悬浮窗里的猫是放大到 1.06 倍的，从这个大小接手
    const hover = 0.06 * (1 - smooth(a / 0.35));
    const from: V = [start[0] + hover * (FOOT[0] - BOX / 2), start[1] + hover * (FOOT[1] - BOX / 2)];
    placeArt(shifted(from, d, c), (1 + 0.07 * e) * (1 + hover), (1 - 0.2 * e) * (1 + hover), 1 - smooth((c - 0.45) / 0.55));
    rig.set(CROUCH);
    placeRig(shifted(start, d, c - 1), 0, dir, smooth(c / 0.6));
    return;
  }
  placeArt(end, 1, 1, 0);
  if (t < plan.tLand) {
    const s = (t - plan.tHop1) / (plan.tLand - plan.tHop1);
    const m = hop(start, mid, plan.h1, s);
    rig.set(level(hopPose(s), m.pitch));
    placeRig(m.pos, m.pitch, dir, 1);
    return;
  }
  if (t < plan.tHop2) {
    // 中途四脚落地：先被冲力压低，再重新蓄力
    const l = (t - plan.tLand) / LANDING;
    const last = hop(start, mid, plan.h1, 1).pitch;
    const pitch = lerp(last, 0, easeOut(l / 0.45));
    const pose = l < 0.4 ? mixPose(REACH, LAND, easeOut(l / 0.4)) : mixPose(LAND, CROUCH, smooth((l - 0.4) / 0.6));
    rig.set(level(pose, pitch));
    placeRig([mid[0], mid[1] - lift(pose, pitch)], pitch, dir, 1);
    return;
  }
  if (t < plan.tSettle) {
    const s = (t - plan.tHop2) / (plan.tSettle - plan.tHop2);
    const m = hop(mid, end, plan.h2, s);
    rig.set(level(hopPose(s), m.pitch));
    placeRig(m.pos, m.pitch, dir, 1);
    return;
  }
  // 落到面板位置：四脚着地后坐下，换回正面坐着的猫
  const q = clamp01((t - plan.tSettle) / SETTLE);
  const last = hop(mid, end, plan.h2, 1).pitch;
  const pitch = lerp(last, 0, easeOut(q / 0.35));
  const pose = mixPose(REACH, LAND, easeOut(q / 0.35));
  const c = smooth((q - 0.38) / 0.34);
  const d = headShift(dir);
  rig.set(level(pose, pitch));
  placeRig(shifted([end[0], end[1] - lift(pose, pitch)], d, -c), pitch, dir, 1 - smooth((c - 0.45) / 0.55));
  useTail(0);
  const bounce = q < 0.72 ? lerp(0.8, 1.05, c) : lerp(1.05, 1, smooth((q - 0.72) / 0.28));
  const gone = t >= plan.tDissolve ? 1 - smooth((t - plan.tDissolve) / 110) : 1;
  placeArt(shifted(end, d, 1 - c), Math.min(1.12, 2 - bounce), bounce, smooth(c / 0.6) * gone);
}

function roundRect(x: number, y: number, w: number, h: number, r: number) {
  const rr = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
}

/** 画粒子和「墨团」；返回这一帧是否还有东西要画 */
function drawDissolve(plan: Plan, t: number, revealedAt: number | null): boolean {
  const td = t - plan.tDissolve;
  ctx.clearRect(0, 0, plan.canvas.w, plan.canvas.h);
  if (td < 0) return true;
  let alive = false;
  const ox = plan.canvas.x;
  const oy = plan.canvas.y;

  // 粒子散开后凝成窗口的形状，盖住真正的窗口出现的那一下，然后淡掉
  const form = smooth((td - VEIL_FROM) / VEIL_FORM);
  const fade = revealedAt === null ? 1 : 1 - easeIn((t - revealedAt) / VEIL_FADE);
  const veil = form * 0.94 * fade;
  const p = plan.panel;
  if (veil > 0.004) {
    alive = true;
    const k = lerp(0.9, 1, easeOut((td - VEIL_FROM) / (VEIL_FORM + 40)));
    const w = p.w * k;
    const h = p.h * k;
    const mix = smooth((td - VEIL_FROM - 20) / VEIL_FORM);
    const c = [lerp(7, plan.color[0], mix), lerp(8, plan.color[1], mix), lerp(11, plan.color[2], mix)].map(Math.round);
    ctx.fillStyle = `rgba(${c[0]},${c[1]},${c[2]},${veil.toFixed(3)})`;
    roundRect(p.x + (p.w - w) / 2 - ox, p.y + (p.h - h) / 2 - oy, w, h, plan.radius);
    ctx.fill();
  } else if (revealedAt === null) {
    alive = true;
  }
  const bright = plan.color[0] * 0.3 + plan.color[1] * 0.59 + plan.color[2] * 0.11 < 128;

  for (const part of plan.particles) {
    const life = (td - part.delay) / part.life;
    if (life <= 0) { alive = true; continue; }
    if (life >= 1) continue;
    alive = true;
    const e = easeOut(life);
    const dx = part.tx - part.ox;
    const dy = part.ty - part.oy;
    const len = Math.hypot(dx, dy) || 1;
    const wob = Math.sin(life * Math.PI) * part.wob;
    const x = part.ox + dx * e + (-dy / len) * wob;
    const y = part.oy + dy * e + (dx / len) * wob;
    const alpha = life < 0.12 ? life / 0.12 : 1 - Math.pow((life - 0.12) / 0.88, 2);
    const g = clamp01(life * (part.green ? 3.2 : 1.7));
    const tint = part.green ? [155, 235, 89] : bright ? [214, 222, 232] : [52, 58, 70];
    ctx.fillStyle = `rgba(${Math.round(lerp(7, tint[0], g))},${Math.round(lerp(8, tint[1], g))},${Math.round(lerp(11, tint[2], g))},${alpha.toFixed(3)})`;
    ctx.beginPath();
    ctx.arc(x - ox, y - oy, part.size * (1 - 0.45 * life), 0, Math.PI * 2);
    ctx.fill();
  }
  return alive;
}

function sizeCanvas(plan: Plan) {
  const dpr = window.devicePixelRatio || 1;
  canvas.style.left = `${plan.canvas.x}px`;
  canvas.style.top = `${plan.canvas.y}px`;
  canvas.style.width = `${plan.canvas.w}px`;
  canvas.style.height = `${plan.canvas.h}px`;
  canvas.width = Math.round(plan.canvas.w * dpr);
  canvas.height = Math.round(plan.canvas.h * dpr);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}

function clearStage() {
  stage.style.visibility = "hidden";
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
}

async function report(run: number, stageName: "loaded" | "ready" | "reveal" | "done") {
  if (!tauri) return;
  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("fx_report", { run, stage: stageName }).catch(() => undefined);
}

let current = 0;
let revealedRun = -1;

function play(job: PouncePayload) {
  const plan = makePlan(job);
  const token = ++current;
  sizeCanvas(plan);
  stage.style.visibility = "visible";
  let t0 = 0;
  let frames = 0;
  let asked = false;
  let revealedAt: number | null = null;
  const frame = (now: number) => {
    if (token !== current) return;
    if (!t0) t0 = now;
    // 前两帧只把猫按原样画出来，等画面确实显示了再让后端收起悬浮窗
    const t = frames < 2 ? 0 : now - t0;
    if (frames === 2) {
      t0 = now;
      void report(plan.run, "ready");
    }
    frames++;
    drawCat(plan, t);
    const td = t - plan.tDissolve;
    if (!asked && td >= REVEAL_AT) {
      asked = true;
      void report(plan.run, "reveal");
      if (!tauri) revealedAt = t + 50;
    }
    if (revealedAt === null && (revealedRun === plan.run || td > REVEAL_AT + 600)) revealedAt = t;
    const alive = drawDissolve(plan, t, revealedAt);
    if (td > DISSOLVE_MIN && !alive) {
      clearStage();
      // 清空后再等一帧，保证下次显示这个窗口时不会闪出上一次的残影
      requestAnimationFrame(() => requestAnimationFrame(() => void report(plan.run, "done")));
      return;
    }
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}

if (tauri) {
  void (async () => {
    const { listen } = await import("@tauri-apps/api/event");
    await listen<PouncePayload>("fx:pounce", (event) => play(event.payload));
    await listen<{ run: number }>("fx:revealed", (event) => { revealedRun = event.payload.run; });
    await listen("fx:cancel", () => {
      current++;
      clearStage();
    });
    await report(0, "loaded");
  })();
} else {
  // 在普通浏览器里打开 fx.html 时用来预览：__fxPlay 播放，__fxSeek 停在某一毫秒
  const w = window as unknown as Record<string, unknown>;
  w.__fxPlay = play;
  w.__fxSeek = (job: PouncePayload, t: number, revealedAt: number | null = null) => {
    current++;
    const plan = makePlan(job);
    sizeCanvas(plan);
    stage.style.visibility = "visible";
    drawCat(plan, t);
    drawDissolve(plan, t, revealedAt);
    return { tHop1: plan.tHop1, tLand: plan.tLand, tHop2: plan.tHop2, tSettle: plan.tSettle, tDissolve: plan.tDissolve, particles: plan.particles.length };
  };
}
