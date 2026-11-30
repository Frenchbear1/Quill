// Custom looks for files and folders: a colour and an emoji badge per item.

type Look = { color?: string; emoji?: string };

function load(): Record<string, Look> {
  try {
    return JSON.parse(localStorage.getItem("quill.looks") ?? "{}");
  } catch {
    return {};
  }
}

export const looks: Record<string, Look> = $state(load());

const key = (p: string) => p.toLowerCase().replace(/[\\/]+$/, "");

export function lookFor(path: string): Look | undefined {
  return path ? looks[key(path)] : undefined;
}

export function setLook(paths: string[], patch: Look | null) {
  for (const p of paths) {
    const k = key(p);
    const next = patch ? { ...looks[k], ...patch } : {};
    if (!next.color) delete next.color;
    if (!next.emoji) delete next.emoji;
    if (Object.keys(next).length) looks[k] = next;
    else delete looks[k];
  }
  save();
}

/** Keep looks attached when an item is renamed or moved inside Quill. */
export function moveLook(from: string, to: string) {
  const k = key(from);
  if (!looks[k]) return;
  looks[key(to)] = looks[k];
  delete looks[k];
  save();
}

function save() {
  try {
    localStorage.setItem("quill.looks", JSON.stringify($state.snapshot(looks)));
  } catch {
    /* ignore */
  }
}

export const SWATCHES = ["#e5484d", "#f76b15", "#f5b800", "#30a46c", "#12a594", "#0090ff", "#6e56cf", "#d6409f", "#8d8d86"];
export const EMOJIS = ["⭐", "🔥", "✅", "📌", "💼", "🎵", "📷", "🔒", "❤️", "🚀", "📚", "✈️", "💡", "🧾", "🎮", "🗂️"];
