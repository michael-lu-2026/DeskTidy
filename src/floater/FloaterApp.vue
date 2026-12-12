<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { api } from "@/ipc/client";
import { bindSync, bootStores } from "@/boot";
import { useSkin } from "@/composables/useSkin";
import { useI18n } from "@/shared/i18n";
import catIdleSvg from "@/assets/cat-idle.svg?raw";

useSkin();
const { t } = useI18n();
const appearing = ref(false);
const dropOver = ref(false);
const menuOpen = ref(false);
const floaterOn = ref(true);
const panelVisible = ref(false);
const autostart = ref(false);
const restoreIcons = ref(false);
let busy = false;
let savedBallPos: { x: number; y: number } | null = null;

onMounted(async () => {
  await bootStores();
  await bindSync();
  // 把文件拖到猫身上：猫放大并发光，松手后走「添加到」流程
  await listen<{ over: boolean }>("floater:drag", (event) => {
    dropOver.value = !!event.payload.over;
  });
  await listen("floater:appear", () => {
    appearing.value = true;
    window.setTimeout(() => {
      appearing.value = false;
    }, 280);
  });
  document.addEventListener("keydown", onKey);
  await getCurrentWindow().onFocusChanged(({ payload: focused }) => {
    if (!focused && menuOpen.value) void closeMenu();
  });
});

onUnmounted(() => {
  document.removeEventListener("keydown", onKey);
});

function onKey(event: KeyboardEvent) {
  if (event.key === "Escape" && menuOpen.value) {
    event.preventDefault();
    void closeMenu();
  }
}

async function restoreBall() {
  if (savedBallPos) {
    const { x, y } = savedBallPos;
    savedBallPos = null;
    await api.restoreFloaterBall(x, y);
  }
}

async function openMenu(event: MouseEvent) {
  event.preventDefault();
  event.stopPropagation();
  if (busy || menuOpen.value) return;
  try {
    const state = await api.floaterMenuState();
    floaterOn.value = state.floaterOn;
    panelVisible.value = state.panelVisible;
    autostart.value = state.autostart;
    restoreIcons.value = state.restoreIcons;
  } catch {
    /* ignore */
  }
  const height = restoreIcons.value ? 268 : 236;
  // 先按工作区边缘夹紧再展开，避免贴边被裁切
  const [x, y] = await api.prepareFloaterMenu(208, height);
  savedBallPos = { x, y };
  menuOpen.value = true;
}

async function closeMenu() {
  if (!menuOpen.value) return;
  menuOpen.value = false;
  await restoreBall();
}

async function toggleFloater() {
  const next = !floaterOn.value;
  floaterOn.value = next;
  if (!next) {
    menuOpen.value = false;
    await restoreBall();
  }
  await api.setFloaterSession(next);
}

async function runShow() {
  await closeMenu();
  if (panelVisible.value) await api.hidePanel();
  else await api.showPanel();
}

async function runSettings() {
  await closeMenu();
  await api.openSettings();
}

async function runAutostart() {
  const next = !autostart.value;
  autostart.value = next;
  await api.setAutostart(next);
}

async function runRestore() {
  await closeMenu();
  await api.restoreDesktopIcons();
}

async function runQuit() {
  await closeMenu();
  await api.quitApp();
}

// 过场动画（src/fx）接手时要用到的外观：尾巴摆到哪了、面板的底色和圆角
function pounceLook() {
  const look: { tail: number | null; color: [number, number, number] | null; radius: number | null } = {
    tail: null,
    color: null,
    radius: null,
  };
  try {
    const tail = document.querySelector(".cat-idle-tail");
    const progress = tail?.getAnimations()[0]?.effect?.getComputedTiming().progress;
    if (typeof progress === "number") look.tail = progress * 2221;
    // 借一个看不见的元素把皮肤变量解析成具体的颜色和像素值
    const probe = document.createElement("i");
    probe.style.cssText =
      "position:absolute;visibility:hidden;background:var(--bg-panel);border-radius:var(--radius-panel, 12px)";
    document.body.appendChild(probe);
    const style = getComputedStyle(probe);
    const rgba = style.backgroundColor.match(/[\d.]+/g)?.map(Number) ?? [];
    const solid = rgba.length < 4 || rgba[3] > 0;
    if (rgba.length >= 3 && solid && rgba.every(Number.isFinite)) look.color = [rgba[0], rgba[1], rgba[2]];
    const radius = parseFloat(style.borderTopLeftRadius);
    if (Number.isFinite(radius)) look.radius = radius;
    probe.remove();
  } catch {
    /* 取不到就用过场动画的默认值 */
  }
  return look;
}

// 左键：按下后只有指针真正移动才进入原生拖动；
// 没有移动即视为点击：小猫跃向面板的位置，化成粒子变成面板（过场画在 fx 窗口里）。
// 右键：自定义菜单（顶部滑杆「悬浮球开关」）。
function press(event: PointerEvent) {
  if (event.button !== 0 || busy || menuOpen.value) return;
  const startX = event.screenX;
  const startY = event.screenY;
  let dragging = false;
  const cleanup = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
  };
  const move = async (next: PointerEvent) => {
    if (dragging || Math.hypot(next.screenX - startX, next.screenY - startY) <= 6) return;
    dragging = true;
    cleanup();
    await getCurrentWindow().startDragging();
    const pos = await getCurrentWindow().outerPosition();
    await api.moveFloater(pos.x, pos.y);
  };
  const up = async () => {
    cleanup();
    if (dragging || busy) return;
    busy = true;
    try {
      await api.pounceFloater(pounceLook());
    } finally {
      busy = false;
    }
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

</script>

<template>
  <div class="floater-root" :class="{ 'menu-open': menuOpen, 'drop-over': dropOver }" @contextmenu.prevent>
    <button
      v-show="!menuOpen"
      class="cat-floater"
      :title="t('点击呼出 DeskTidy，拖动可移动位置')"
      @pointerdown="press"
      @contextmenu="openMenu"
    >
      <!-- 待机小黑猫：由视频逐帧描出的 SVG，摇尾巴和眨眼的动画都在这个文件里 -->
      <span class="cat-svg cat-idle" :class="{ appearing }" aria-hidden="true" v-html="catIdleSvg"></span>
    </button>

    <div v-if="menuOpen" class="floater-ctx" @pointerdown.stop>
      <div class="floater-ctx-row">
        <span>{{ t("悬浮球开关") }}</span>
        <button class="switch" :class="{ on: floaterOn }" :title="t('悬浮球开关')" @click="toggleFloater"><i></i></button>
      </div>
      <button class="floater-ctx-item" @click="runShow">{{ panelVisible ? t("隐藏面板") : t("显示面板") }}</button>
      <button class="floater-ctx-item" @click="runSettings">{{ t("设置…") }}</button>
      <div class="floater-ctx-row">
        <span>{{ t("开机启动") }}</span>
        <button class="switch" :class="{ on: autostart }" :title="t('开机启动')" @click="runAutostart"><i></i></button>
      </div>
      <button v-if="restoreIcons" class="floater-ctx-item" @click="runRestore">{{ t("恢复桌面图标") }}</button>
      <hr class="menu-sep" />
      <button class="floater-ctx-item quit-power" :title="t('退出')" @click="runQuit">
        <span>{{ t("退出") }}</span>
        <svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true">
          <path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M8 2.2v5.2M4.8 4.2a5.2 5.2 0 1 0 6.4 0" />
        </svg>
      </button>
    </div>
  </div>
</template>
