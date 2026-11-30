// The left bar, arranged your way: sections you can rename, fold, reorder,
// hide or create, and anything (folders or files) pinned into any of them.

import { BIN, FORYOU, GALLERY, HOME, RECENT, saveSettings, settings } from "./store.svelte";

/** "page:<virtual path>", "place:<id>", "path:<full path>" */
export type SideItem = { ref: string; label?: string; dir?: boolean };
export type SideSection = { id: string; title: string; collapsed?: boolean; drives?: boolean; items: SideItem[] };

export const PROJECTS = "quill:projects";
const PAGES = [HOME, RECENT, FORYOU, GALLERY, PROJECTS];
const PLACES = [
  "home", "desktop", "downloads", "documents", "pictures", "music", "videos",
  "onedrive", "onedrive2", "onedrive3", "icloud", "icloudphotos",
];
const DEFAULT_REFS = [...PAGES.map((p) => `page:${p}`), ...PLACES.map((p) => `place:${p}`), `page:${BIN}`];

function defaults(): SideSection[] {
  return [
    { id: "pages", title: "", items: PAGES.map((p) => ({ ref: `page:${p}` })) },
    { id: "places", title: "", items: [...PLACES.map((p) => ({ ref: `place:${p}` })), { ref: `page:${BIN}` }] },
    {
      id: "pinned",
      title: "Pinned",
      items: (settings.pinned ?? []).map((p) => ({ ref: `path:${p}`, dir: true })),
    },
    { id: "drives", title: "This PC", drives: true, items: [] },
  ];
}

type Saved = { sections: SideSection[]; hidden: string[]; known?: string[] };

function load(): Saved {
  try {
    const s = JSON.parse(localStorage.getItem("quill.sidebar") ?? "null");
    if (s?.sections?.length) return upgrade({ sections: s.sections, hidden: s.hidden ?? [], known: s.known ?? [] });
  } catch {
    /* ignore */
  }
  return { sections: defaults(), hidden: [], known: DEFAULT_REFS };
}

/** Entries added in a newer Quill (Gallery, OneDrive, Recycle Bin…) appear in
 *  your own arrangement once, unless you've hidden them. */
function upgrade(s: Saved): Saved {
  const known = new Set(s.known ?? []);
  const present = new Set(s.sections.flatMap((x) => x.items.map((i) => i.ref)));
  for (const ref of DEFAULT_REFS) {
    if (known.has(ref) || present.has(ref) || s.hidden.includes(ref)) continue;
    const home = ref.startsWith("page:") && ref !== `page:${BIN}` ? "pages" : "places";
    const sec = s.sections.find((x) => x.id === home) ?? s.sections.find((x) => !x.drives);
    if (sec) sec.items.push({ ref });
  }
  s.known = DEFAULT_REFS;
  return s;
}

export const side: Saved = $state(load());

export function saveSide() {
  try {
    localStorage.setItem("quill.sidebar", JSON.stringify($state.snapshot(side)));
  } catch {
    /* ignore */
  }
  // Keep the old flat list in step for anything still reading it (the palette).
  settings.pinned = pinnedPaths().filter((p) => p.dir).map((p) => p.path);
  saveSettings();
}

const norm = (p: string) => p.toLowerCase().replace(/[\\/]+$/, "");
const pathRef = (p: string) => `path:${p}`;

export function pinnedPaths(): { path: string; dir: boolean }[] {
  return side.sections.flatMap((s) =>
    s.items.filter((i) => i.ref.startsWith("path:")).map((i) => ({ path: i.ref.slice(5), dir: i.dir !== false })),
  );
}

export function isPinned(path: string) {
  const n = norm(path);
  return side.sections.some((s) => s.items.some((i) => i.ref.startsWith("path:") && norm(i.ref.slice(5)) === n));
}

/** Sections you can pin into (everything except the drives list). */
export function pinTargets() {
  return side.sections.filter((s) => !s.drives);
}

export function pin(paths: { path: string; dir: boolean }[], sectionId?: string) {
  let sec = side.sections.find((s) => s.id === sectionId) ?? side.sections.find((s) => s.id === "pinned");
  if (!sec) {
    sec = { id: "pinned", title: "Pinned", items: [] };
    const drives = side.sections.findIndex((s) => s.drives);
    side.sections.splice(drives < 0 ? side.sections.length : drives, 0, sec);
  }
  for (const p of paths) {
    if (isPinned(p.path)) unpin(p.path);
    sec.items.push({ ref: pathRef(p.path), dir: p.dir });
  }
  saveSide();
}

export function unpin(path: string) {
  const n = norm(path);
  for (const s of side.sections) s.items = s.items.filter((i) => !(i.ref.startsWith("path:") && norm(i.ref.slice(5)) === n));
  saveSide();
}

export function togglePinned(path: string, dir = true) {
  if (isPinned(path)) unpin(path);
  else pin([{ path, dir }]);
}

/** Hide a built-in entry (Home, Downloads…) or remove a pin. */
export function removeItem(sectionId: string, ref: string) {
  const s = side.sections.find((x) => x.id === sectionId);
  if (!s) return;
  s.items = s.items.filter((i) => i.ref !== ref);
  if (!ref.startsWith("path:") && !side.hidden.includes(ref)) side.hidden.push(ref);
  saveSide();
}

export function restore(ref: string) {
  side.hidden = side.hidden.filter((h) => h !== ref);
  if (ref === "drives") {
    side.sections.push({ id: "drives", title: "This PC", drives: true, items: [] });
  } else {
    const home = ref.startsWith("page:") ? "pages" : "places";
    const s = side.sections.find((x) => x.id === home) ?? pinTargets()[0];
    if (s) s.items.push({ ref });
    else side.sections.unshift({ id: home, title: "", items: [{ ref }] });
  }
  saveSide();
}

export function moveItem(from: { sec: string; idx: number }, to: { sec: string; idx: number }) {
  const a = side.sections.find((s) => s.id === from.sec);
  const b = side.sections.find((s) => s.id === to.sec);
  if (!a || !b || b.drives) return;
  const [it] = a.items.splice(from.idx, 1);
  if (!it) return;
  b.items.splice(Math.max(0, Math.min(b.items.length, to.idx)), 0, it);
}

export function moveSection(from: number, to: number) {
  const [s] = side.sections.splice(from, 1);
  side.sections.splice(Math.max(0, Math.min(side.sections.length, to)), 0, s);
}

export function addSection(title: string, at?: number): string {
  const id = `g${Date.now().toString(36)}`;
  const sec = { id, title: title.trim() || "New group", items: [] };
  if (at === undefined) {
    const drives = side.sections.findIndex((s) => s.drives);
    side.sections.splice(drives < 0 ? side.sections.length : drives, 0, sec);
  } else side.sections.splice(at, 0, sec);
  saveSide();
  return id;
}

export function renameSection(id: string, title: string) {
  const s = side.sections.find((x) => x.id === id);
  if (s) s.title = title.trim();
  saveSide();
}

export function deleteSection(id: string) {
  const s = side.sections.find((x) => x.id === id);
  if (!s) return;
  for (const i of s.items) if (!i.ref.startsWith("path:") && !side.hidden.includes(i.ref)) side.hidden.push(i.ref);
  if (s.drives && !side.hidden.includes("drives")) side.hidden.push("drives");
  side.sections = side.sections.filter((x) => x.id !== id);
  saveSide();
}

export function toggleSection(id: string) {
  const s = side.sections.find((x) => x.id === id);
  if (s) s.collapsed = !s.collapsed;
  saveSide();
}

export function renameItem(sectionId: string, ref: string, label: string) {
  const it = side.sections.find((s) => s.id === sectionId)?.items.find((i) => i.ref === ref);
  if (it) it.label = label.trim() || undefined;
  saveSide();
}

export function resetSide() {
  const pins = pinnedPaths();
  const fresh = defaults();
  fresh[2].items = pins.map((p) => ({ ref: pathRef(p.path), dir: p.dir }));
  side.sections = fresh;
  side.hidden = [];
  saveSide();
}
