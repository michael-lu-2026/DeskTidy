/**
 * 前端快捷键捕捉：用 event.code 识别物理键，支持最多 4 个修饰键 + 1 个主键。
 * 说明：笔记本 Fn 是硬件层按键，Windows / WebView 收不到，无法录入全局快捷键。
 */

const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "ShiftLeft",
  "ShiftRight",
  "AltLeft",
  "AltRight",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
]);

const CODE_TO_KEY: Record<string, string> = {
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Escape: "Escape",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backquote: "`",
};

export type HotkeyCaptureResult =
  | { ok: true; accelerator: string }
  | { ok: false; reason: string };

function keyFromCode(code: string, key: string): string | null {
  if (CODE_TO_KEY[code]) return CODE_TO_KEY[code];
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^Numpad[0-9]$/.test(code)) return code.slice(6);
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  if (code === "NumpadAdd") return "NumpadAdd";
  if (code === "NumpadSubtract") return "NumpadSubtract";
  if (code === "NumpadMultiply") return "NumpadMultiply";
  if (code === "NumpadDivide") return "NumpadDivide";
  if (code === "NumpadDecimal") return "NumpadDecimal";
  // 兜底：单字符可打印键
  if (key.length === 1 && /[a-zA-Z0-9]/.test(key)) return key.toUpperCase();
  return null;
}

/** 正在按住修饰键时的预览文案（尚未松开成完整组合） */
export function previewModifiers(event: KeyboardEvent): string {
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Win");
  return parts.join("+");
}

/** 每个输入框的纯修饰键暂存状态：按下多个修饰键未按主键时，松开时录入 */
const pendingMods = new WeakMap<EventTarget, { parts: string[]; dirty: boolean }>();

export function captureHotkeyEvent(event: KeyboardEvent): HotkeyCaptureResult {
  event.preventDefault();
  event.stopPropagation();

  const code = event.code || "";
  const key = event.key || "";
  const target = event.target;

  // Fn 在绝大多数笔记本上不会作为独立按键上报
  if (code === "Fn" || code === "FnLock" || key === "Fn" || key.toLowerCase() === "fn") {
    return {
      ok: false,
      reason: "笔记本 Fn 是硬件层按键，系统和应用都捕捉不到，请改用 Ctrl / Alt / Shift / Win 组合。",
    };
  }

  const modParts: string[] = [];
  if (event.ctrlKey) modParts.push("Ctrl");
  if (event.altKey) modParts.push("Alt");
  if (event.shiftKey) modParts.push("Shift");
  if (event.metaKey) modParts.push("Win");

  if (MODIFIER_CODES.has(code) || ["Control", "Shift", "Alt", "Meta"].includes(key)) {
    if (target) {
      const prev = pendingMods.get(target);
      if (!prev || !prev.dirty) {
        const union = new Set<string>([...(prev?.parts ?? []), ...modParts]);
        const ordered = ["Ctrl", "Alt", "Shift", "Win"].filter((m) => union.has(m));
        pendingMods.set(target, { parts: ordered, dirty: false });
      }
    }
    return { ok: false, reason: "" }; // 仅修饰键，松开时若 >=2 个修饰键则录入
  }

  if (target) {
    pendingMods.set(target, { parts: [], dirty: true });
  }

  const main = keyFromCode(code, key);
  if (!main) {
    return { ok: false, reason: `不支持的按键：${code || key}` };
  }
  if (main === "Escape") {
    return { ok: false, reason: "不能把 Esc 设为全局快捷键" };
  }

  const parts = [...modParts, main];

  const hasMod = modParts.length > 0;
  const isFunction = /^F([1-9]|1[0-9]|2[0-4])$/.test(main);
  if (!hasMod && !isFunction) {
    return { ok: false, reason: "请至少包含 Ctrl、Alt、Shift 或 Win（功能键 F1–F24 可单独使用）" };
  }

  return { ok: true, accelerator: parts.join("+") };
}

/** 松开修饰键时：若期间按住过 >=2 个修饰键且未按其他主键，则录入纯修饰键组合（如 Ctrl+Alt） */
export function captureHotkeyKeyup(event: KeyboardEvent): HotkeyCaptureResult | null {
  const target = event.target;
  if (!target) return null;
  const state = pendingMods.get(target);
  if (!state) return null;
  const stillHeld = event.ctrlKey || event.altKey || event.shiftKey || event.metaKey;
  if (!state.dirty && state.parts.length >= 2) {
    const accel = state.parts.join("+");
    pendingMods.set(target, { parts: [], dirty: true });
    if (!stillHeld) pendingMods.delete(target);
    return { ok: true, accelerator: accel };
  }
  if (!stillHeld) {
    pendingMods.delete(target);
  }
  return null;
}

/** 判断按键事件是否命中已保存的加速键（如 Ctrl+F 或 Ctrl+Alt） */
export function eventMatchesHotkey(event: KeyboardEvent, accelerator?: string | null): boolean {
  const raw = (accelerator ?? "").trim();
  if (!raw) return false;
  const parts = raw.split("+").map((p) => p.trim()).filter(Boolean);
  if (!parts.length) return false;
  const wantCtrl = parts.some((p) => /^Ctrl$/i.test(p));
  const wantAlt = parts.some((p) => /^Alt$/i.test(p));
  const wantShift = parts.some((p) => /^Shift$/i.test(p));
  const wantWin = parts.some((p) => /^(Win|Meta|Super|Cmd)$/i.test(p));
  const main = parts.find(
    (p) => !/^(Ctrl|Alt|Shift|Win|Meta|Super|Cmd)$/i.test(p),
  );
  if (!!event.ctrlKey !== wantCtrl) return false;
  if (!!event.altKey !== wantAlt) return false;
  if (!!event.shiftKey !== wantShift) return false;
  if (!!event.metaKey !== wantWin) return false;
  if (!main) {
    return MODIFIER_CODES.has(event.code || "");
  }
  const fromCode = keyFromCode(event.code || "", event.key || "");
  const key = (fromCode || event.key || "").toUpperCase();
  return key === main.toUpperCase() || event.key.toUpperCase() === main.toUpperCase();
}
