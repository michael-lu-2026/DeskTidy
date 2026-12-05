import { pinyin } from "pinyin-pro";

const cache = new Map<string, { full: string; first: string }>();

function forms(name: string) {
  const hit = cache.get(name);
  if (hit) return hit;
  const full = pinyin(name, { toneType: "none", type: "array" }).join("").toLowerCase();
  const first = pinyin(name, { pattern: "first", toneType: "none", type: "array" }).join("").toLowerCase();
  const value = { full, first };
  cache.set(name, value);
  return value;
}

export function matchesName(name: string, query: string, pinyinOn: boolean) {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  if (name.toLowerCase().includes(q)) return true;
  if (!pinyinOn) return false;
  const parsed = forms(name);
  return parsed.full.includes(q) || parsed.first.includes(q.replace(/\s+/g, ""));
}
