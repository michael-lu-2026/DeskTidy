import { onMounted, onUnmounted, ref, watch } from "vue";
import { storeToRefs } from "pinia";
import { api, assetUrl } from "@/ipc/client";
import { computeTokens } from "@/styles/skins";
import { isGlassTexture } from "@/styles/textures";
import { useSettingsStore } from "@/stores";

async function lumaFromImageUrl(url: string): Promise<boolean | null> {
  try {
    const img = new Image();
    img.crossOrigin = "anonymous";
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error("image load failed"));
      img.src = url;
    });
    const canvas = document.createElement("canvas");
    const size = 32;
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, size, size);
    const data = ctx.getImageData(0, 0, size, size).data;
    let sum = 0;
    let n = 0;
    for (let i = 0; i < data.length; i += 16) {
      sum += 0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2];
      n += 1;
    }
    if (!n) return null;
    return sum / n < 140;
  } catch {
    return null;
  }
}

export function useSkin(options?: { probeGlassBackdrop?: boolean }) {
  const settingsStore = useSettingsStore();
  const { settings, system } = storeToRefs(settingsStore);
  const hasBg = ref(false);
  /** 液态玻璃下：背后偏暗则为 true */
  const glassBackdropDark = ref<boolean | null>(null);
  let probeTimer: ReturnType<typeof setTimeout> | null = null;
  let probing = false;

  function apply() {
    if (!settings.value) return;
    const systemDark = system.value?.dark ?? window.matchMedia("(prefers-color-scheme: dark)").matches;
    const appearance = settings.value.appearance;
    // 路径变更已换文件；再带 cache-bust，防止 convertFileSrc 同路径缓存
    const background =
      appearance.bgMode === "image" && appearance.bgImage
        ? `${assetUrl(appearance.bgImage)}?v=${encodeURIComponent(appearance.bgImage)}`
        : null;
    hasBg.value = !!background;
    const glass = isGlassTexture(appearance.texture);
    const { tokens, dark } = computeTokens(
      settings.value,
      systemDark,
      background,
      glass ? glassBackdropDark.value : null,
    );
    const root = document.documentElement;
    for (const [key, value] of Object.entries(tokens)) root.style.setProperty(key, value);
    if (!background) root.style.removeProperty("--skin-bg");
    if (!glass) {
      root.style.removeProperty("--text-shadow-glass");
      root.style.removeProperty("--text-glass-primary");
      root.style.removeProperty("--text-glass-secondary");
      root.style.removeProperty("--text-glass-tertiary");
    }
    root.dataset.theme = dark ? "dark" : "light";
    const uiStyle = appearance.uiStyle === "tile" || appearance.uiStyle === "flat" ? appearance.uiStyle : "rounded";
    root.dataset.uiStyle = uiStyle;
    if (glass && glassBackdropDark.value !== null) {
      root.dataset.glassBackdrop = glassBackdropDark.value ? "dark" : "light";
    } else {
      delete root.dataset.glassBackdrop;
    }
    const animations = appearance.animations && (system.value?.animations ?? true);
    root.dataset.animations = animations ? "on" : "off";
    if (!animations) {
      root.style.setProperty("--duration-show", "0ms");
      root.style.setProperty("--duration-hide", "0ms");
    }
  }

  async function probeBackdrop() {
    if (!options?.probeGlassBackdrop || !settings.value || probing) return;
    if (!isGlassTexture(settings.value.appearance.texture)) {
      if (glassBackdropDark.value !== null) {
        glassBackdropDark.value = null;
        apply();
      }
      return;
    }
    probing = true;
    try {
      const appearance = settings.value.appearance;
      let dark: boolean | null = null;
      if (appearance.bgMode === "image" && appearance.bgImage) {
        dark = await lumaFromImageUrl(
          `${assetUrl(appearance.bgImage)}?v=${encodeURIComponent(appearance.bgImage)}`,
        );
      }
      if (dark === null) {
        const sample = await api.panelBackdropLuma().catch(() => null);
        if (sample) dark = sample.dark;
      }
      if (dark !== null && dark !== glassBackdropDark.value) {
        glassBackdropDark.value = dark;
        apply();
      }
    } finally {
      probing = false;
    }
  }

  function scheduleProbe(delay = 120) {
    if (!options?.probeGlassBackdrop) return;
    if (probeTimer) clearTimeout(probeTimer);
    probeTimer = setTimeout(() => {
      void probeBackdrop();
    }, delay);
  }

  watch([settings, system], () => {
    apply();
    scheduleProbe(80);
  }, { deep: true, immediate: true });

  const onVis = () => scheduleProbe(100);
  onMounted(() => {
    scheduleProbe(200);
    document.addEventListener("visibilitychange", onVis);
    window.addEventListener("focus", onVis);
  });
  onUnmounted(() => {
    document.removeEventListener("visibilitychange", onVis);
    window.removeEventListener("focus", onVis);
    if (probeTimer) clearTimeout(probeTimer);
  });

  return { apply, assetUrl, hasBg, glassBackdropDark, probeBackdrop, scheduleProbe };
}
