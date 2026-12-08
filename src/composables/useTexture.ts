import { computed, onMounted, onUnmounted, ref, watch, type Ref } from "vue";
import { storeToRefs } from "pinia";
import {
  buildTextureStyle,
  isGlassTexture,
  resolveTextureId,
  type TextureStyle,
} from "@/styles/textures";
import {
  clearGlassParams,
  convolveDivisor,
  frostedGlassParams,
  liquidGlassParams,
  type ProceduralGlassParams,
} from "@/lib/liquid-glass/proceduralFilter";
import { useSettingsStore } from "@/stores";

/**
 * 默认：清掉玻璃变量。
 * 玻璃：过程化 SVG 折射（不用 feImage，WebView2/Chromium backdrop 才生效）。
 */
export function useTexture(target: Ref<HTMLElement | null>) {
  const settingsStore = useSettingsStore();
  const { settings, system } = storeToRefs(settingsStore);
  const style = ref<TextureStyle | null>(null);
  const procedural = ref<ProceduralGlassParams | null>(null);
  const filterSeq = ref(0);
  const filterId = computed(() => `desktidy-glass-${filterSeq.value}`);

  const textureId = computed(() => resolveTextureId(settings.value?.appearance.texture));
  const glass = computed(() => isGlassTexture(settings.value?.appearance.texture));

  const GLASS_KEYS = [
    "--glass-blur",
    "--glass-saturate",
    "--glass-contrast",
    "--glass-brightness",
    "--glass-fill",
    "--glass-tint",
    "--glass-border",
    "--glass-inset-a",
    "--glass-inset-b",
    "--glass-shadow",
    "--glass-filter-url",
    "--glass-shell-alpha",
    "--glass-color-alpha",
    "--glass-disp-scale",
    "--glass-filter",
    "--glass-liquid-opacity",
    "--glass-stroke",
  ];

  function clearGlass(el: HTMLElement) {
    for (const key of GLASS_KEYS) el.style.removeProperty(key);
    delete el.dataset.texture;
    delete el.dataset.glassTint;
    procedural.value = null;
  }

  function paramsFor(id: string, w: number, h: number): ProceduralGlassParams {
    if (id === "clear") return clearGlassParams(w, h);
    if (id === "frosted") return frostedGlassParams(w, h);
    return liquidGlassParams(w, h);
  }

  function apply() {
    const el = target.value;
    const appearance = settings.value?.appearance;
    if (!el || !appearance) return;
    // 填充/阴影跟颜色模式；描边可读性仍跟壁纸明暗
    const themeDark =
      appearance.theme === "dark" ||
      (appearance.theme === "system" && (system.value?.dark ?? false));
    const backdrop = document.documentElement.dataset.glassBackdrop;
    const backdropDark =
      backdrop === "dark" ? true : backdrop === "light" ? false : null;
    const accent =
      (themeDark
        ? appearance.accentColorDark || appearance.accentColor
        : appearance.accentColorLight || appearance.accentColor) || "#4C8DFF";
    const w = el.clientWidth || 720;
    const h = el.clientHeight || 520;
    const next = buildTextureStyle(appearance.texture, {
      width: w,
      height: h,
      radius: 12,
      accent,
      opacity: appearance.opacity ?? 0.92,
      dark: themeDark,
      animations: (appearance.animations ?? true) && (system.value?.animations ?? true),
      glassTint: appearance.glassTint,
    });
    style.value = next;

    if (next.id === "default") {
      clearGlass(el);
      return;
    }

    // 换 ID，避免 Chromium 缓存旧 filter 定义
    filterSeq.value += 1;
    const params = paramsFor(next.id, w, h);
    procedural.value = params;

    for (const [key, value] of Object.entries(next.vars)) {
      el.style.setProperty(key, value);
    }
    if (isGlassTexture(appearance.texture) && backdropDark !== null) {
      el.style.setProperty(
        "--glass-stroke",
        backdropDark ? "rgba(255,255,255,0.28)" : "rgba(0,0,0,0.40)",
      );
    }
    el.dataset.texture = next.id;
    if (next.id === "liquid" && (appearance.glassTint ?? "").trim()) {
      el.dataset.glassTint = "on";
    } else {
      delete el.dataset.glassTint;
    }
    // 等 DOM 挂上新 filter 后再绑 backdrop-filter
    requestAnimationFrame(() => {
      const id = filterId.value;
      el.style.setProperty("--glass-filter", `url(#${id})`);
      el.style.setProperty("--glass-disp-scale", String(params.scale));
      el.style.setProperty("--glass-blur", `${params.blur}px`);
      el.style.setProperty("--glass-saturate", `${Math.round(params.saturate * 100)}%`);
    });
  }

  const divisor = computed(() => {
    const p = procedural.value;
    if (!p) return 0.3;
    return convolveDivisor(p.edge, p.dpr);
  });

  let ro: ResizeObserver | null = null;
  onMounted(() => {
    apply();
    ro = new ResizeObserver(() => apply());
    if (target.value) ro.observe(target.value);
    watch(target, (el, _, onCleanup) => {
      if (!el || !ro) return;
      ro.observe(el);
      apply();
      onCleanup(() => ro?.unobserve(el));
    });
  });
  onUnmounted(() => {
    ro?.disconnect();
    ro = null;
  });
  watch(textureId, () => apply());
  watch([settings, system], apply, { deep: true });

  return { style, textureId, glass, filterId, procedural, divisor, refresh: apply };
}
