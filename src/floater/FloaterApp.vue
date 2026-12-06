<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { api } from "@/ipc/client";
import { bindSync, bootStores } from "@/boot";
import { useSkin } from "@/composables/useSkin";
import { useI18n } from "@/shared/i18n";

useSkin();
const { t } = useI18n();
const phase = ref<"idle" | "turn" | "leap">("idle");
const flipX = ref(false);
const leapAngle = ref(0);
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
  await listen<{ flipX: boolean; angle: number }>("floater:pounce", (event) => {
    flipX.value = event.payload.flipX;
    leapAngle.value = event.payload.angle;
    phase.value = "turn";
    window.setTimeout(() => {
      if (phase.value === "turn") phase.value = "leap";
    }, 260);
  });
  // 把文件拖到猫身上：猫放大并发光，松手后走「添加到」流程
  await listen<{ over: boolean }>("floater:drag", (event) => {
    dropOver.value = !!event.payload.over;
  });
  await listen("floater:appear", () => {
    phase.value = "idle";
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

// 左键：按下后只有指针真正移动才进入原生拖动；
// 没有移动即视为点击：扑向窗口目标方向并渐隐 → 面板弹出。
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
      await api.pounceFloater();
    } finally {
      phase.value = "idle";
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
      <svg
        v-if="phase === 'leap'"
        class="cat-svg cat-leap"
        :style="{ '--leap-scale-x': flipX ? -1 : 1, '--leap-angle': leapAngle + 'deg' }"
        viewBox="0 0 100 100"
        width="66"
        height="66"
        aria-hidden="true"
      >
        <path d="M24 58 C14 55 8 48 6 42" fill="none" stroke="#07080b" stroke-width="4.5" stroke-linecap="round" />
        <path d="M28 60 L11 72" fill="none" stroke="#07080b" stroke-width="5.5" stroke-linecap="round" />
        <path d="M32 63 L18 77" fill="none" stroke="#07080b" stroke-width="4.8" stroke-linecap="round" />
        <ellipse cx="46" cy="54" rx="22" ry="11" transform="rotate(-10 46 54)" fill="#07080b" />
        <path d="M64 52 L88 46" fill="none" stroke="#07080b" stroke-width="5.2" stroke-linecap="round" />
        <path d="M63 57 L86 56" fill="none" stroke="#07080b" stroke-width="4.8" stroke-linecap="round" />
        <g transform="translate(18, -2) rotate(6 50 42)">
          <path d="M38 35 L33 20 L47 28 Z" fill="#07080b" />
          <path d="M56 32 L59 18 L66 30 Z" fill="#07080b" />
          <ellipse cx="52" cy="40" rx="16" ry="13" fill="#07080b" />
          <circle cx="59" cy="39" r="4.3" fill="#8ce84b" />
          <circle cx="60.2" cy="39" r="3" fill="#07080b" />
          <circle cx="61.2" cy="37.8" r="1.1" fill="#ffffff" />
        </g>
      </svg>
      <svg
        v-else
        class="cat-svg"
        :class="{ turning: phase === 'turn', appearing }"
        viewBox="0 0 100 100"
        width="66"
        height="66"
        aria-hidden="true"
      >
        <path
          class="cat-tail"
          d="M62 88 C75 88 81 80 79 71 C77 63 72 60 76 54 C79 50 85 50 86 53 C87 55 83 57 81 56 C78 58 81 63 83 70 C86 81 79 92 62 91 Z"
          fill="#07080b"
        />
        <path
          d="M46 56 C44 63 42 70 43 78 C43 85 45 90 48 91 L60 91 C67 91 71 84 68 76 C65 69 61 64 59 56 Z"
          fill="#07080b"
        />
        <path d="M47 73 C46.5 80 47.5 86 48.5 90" fill="none" stroke="#1e2029" stroke-width="1.4" stroke-linecap="round" />
        <path d="M55.5 73 C55 80 54.5 86 54 90" fill="none" stroke="#1e2029" stroke-width="1.4" stroke-linecap="round" />
        <g transform="rotate(-11 50 42)">
          <path d="M26 44 Q18 44 13 48" fill="none" stroke="#07080b" stroke-width="1.3" stroke-linecap="round" />
          <path d="M26 47 Q19 48 14 53" fill="none" stroke="#07080b" stroke-width="1.2" stroke-linecap="round" />
          <path d="M27 50 Q21 52 17 57" fill="none" stroke="#07080b" stroke-width="1.1" stroke-linecap="round" />
          <path d="M74 44 Q82 44 87 48" fill="none" stroke="#07080b" stroke-width="1.3" stroke-linecap="round" />
          <path d="M74 47 Q81 48 86 53" fill="none" stroke="#07080b" stroke-width="1.2" stroke-linecap="round" />
          <path d="M73 50 Q79 52 83 57" fill="none" stroke="#07080b" stroke-width="1.1" stroke-linecap="round" />
          <path d="M27 36 C24 25 25 14 29 12 C34 11 41 18 45 24 Z" fill="#07080b" />
          <path d="M73 36 C76 25 75 14 71 12 C66 11 59 18 55 24 Z" fill="#07080b" />
          <path d="M29 33 C27.5 25 28.5 18 31 16.5 C34.5 16 39 21 41.5 25 Z" fill="#1b1c22" />
          <path d="M71 33 C72.5 25 71.5 18 69 16.5 C65.5 16 61 21 58.5 25 Z" fill="#1b1c22" />
          <ellipse cx="50" cy="41" rx="25" ry="19.5" fill="#07080b" />
          <g class="floater-eye">
            <circle cx="39.5" cy="42.5" r="6.8" fill="#8ce84b" />
            <circle cx="40.6" cy="42.3" r="5.1" fill="#07080b" />
            <circle cx="42.3" cy="40.2" r="1.9" fill="#ffffff" />
            <circle cx="38.2" cy="44.8" r="0.9" fill="#ffffff" opacity="0.85" />
          </g>
          <g class="floater-eye">
            <circle cx="60.5" cy="42.5" r="6.8" fill="#8ce84b" />
            <circle cx="59.4" cy="42.3" r="5.1" fill="#07080b" />
            <circle cx="61.2" cy="40.2" r="1.9" fill="#ffffff" />
            <circle cx="57.2" cy="44.8" r="0.9" fill="#ffffff" opacity="0.85" />
          </g>
        </g>
      </svg>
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
