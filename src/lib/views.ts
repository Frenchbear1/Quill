// Views and grouping, matching File Explorer.

import type { Entry } from "./api";
import { kindOf, typeName } from "./filetypes";

export type ViewMode = "xl" | "large" | "medium" | "small" | "list" | "details" | "tiles" | "content";
export type GroupBy = "none" | "name" | "type" | "kind" | "size" | "modified" | "created";

/** In Explorer's order (Ctrl+Shift+1 … 8). */
export const VIEWS: { id: ViewMode; label: string }[] = [
  { id: "xl", label: "Extra large icons" },
  { id: "large", label: "Large icons" },
  { id: "medium", label: "Medium icons" },
  { id: "small", label: "Small icons" },
  { id: "list", label: "List" },
  { id: "details", label: "Details" },
  { id: "tiles", label: "Tiles" },
  { id: "content", label: "Content" },
];

export const GROUPS: { id: GroupBy; label: string }[] = [
  { id: "none", label: "None" },
  { id: "name", label: "Name" },
  { id: "modified", label: "Date modified" },
  { id: "created", label: "Date created" },
  { id: "type", label: "Type" },
  { id: "kind", label: "Kind" },
  { id: "size", label: "Size" },
];

/** Geometry for each view. `cols: 0` means "as many as fit". */
export type Layout = {
  itemW: number; // 0 = full width
  itemH: number;
  icon: number;
  /** items flow down columns (List view) instead of across rows */
  columnMajor?: boolean;
  shape: "tile" | "row" | "tileWide";
};

export function layoutFor(view: ViewMode, compact: boolean): Layout {
  switch (view) {
    case "xl":
      return { itemW: 236, itemH: 268, icon: 196, shape: "tile" };
    case "large":
      return { itemW: 142, itemH: 168, icon: 100, shape: "tile" };
    case "medium":
      return { itemW: 104, itemH: 112, icon: 52, shape: "tile" };
    case "small":
      return { itemW: 210, itemH: compact ? 24 : 28, icon: 16, shape: "row" };
    case "list":
      return { itemW: 250, itemH: compact ? 24 : 28, icon: 16, shape: "row", columnMajor: true };
    case "tiles":
      return { itemW: 264, itemH: 70, icon: 44, shape: "tileWide" };
    case "content":
      return { itemW: 0, itemH: 66, icon: 40, shape: "row" };
    default:
      return { itemW: 0, itemH: compact ? 26 : 32, icon: compact ? 16 : 18, shape: "row" };
  }
}

const DAY = 86_400_000;

function startOfDay(d: Date) {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** "Today", "Yesterday", "Earlier this week"… with a rank for ordering (lower = newer). */
function dateGroup(ms: number, now = new Date()): [string, number] {
  if (!ms) return ["Unknown date", 99];
  const today = startOfDay(now);
  if (ms >= today + DAY) return ["In the future", 0];
  if (ms >= today) return ["Today", 1];
  if (ms >= today - DAY) return ["Yesterday", 2];
  const weekStart = today - ((now.getDay() + 6) % 7) * DAY; // Monday
  if (ms >= weekStart) return ["Earlier this week", 3];
  if (ms >= weekStart - 7 * DAY) return ["Last week", 4];
  const monthStart = new Date(now.getFullYear(), now.getMonth(), 1).getTime();
  if (ms >= monthStart) return ["Earlier this month", 5];
  const lastMonthStart = new Date(now.getFullYear(), now.getMonth() - 1, 1).getTime();
  if (ms >= lastMonthStart) return ["Last month", 6];
  const yearStart = new Date(now.getFullYear(), 0, 1).getTime();
  if (ms >= yearStart) return ["Earlier this year", 7];
  return ["A long time ago", 8];
}

const KB = 1024;
const MB = KB * 1024;
const GB = MB * 1024;

/** Explorer's size bands. */
function sizeGroup(e: Entry): [string, number] {
  if (e.d) return ["Folders", 0];
  const s = e.s;
  if (s === 0) return ["Empty (0 KB)", 1];
  if (s < 16 * KB) return ["Tiny (0 – 16 KB)", 2];
  if (s < MB) return ["Small (16 KB – 1 MB)", 3];
  if (s < 128 * MB) return ["Medium (1 – 128 MB)", 4];
  if (s < GB) return ["Large (128 MB – 1 GB)", 5];
  if (s < 4 * GB) return ["Huge (1 – 4 GB)", 6];
  return ["Gigantic (> 4 GB)", 7];
}

const kindNames: Record<string, [string, number]> = {
  folder: ["Folders", 0],
  doc: ["Documents", 1],
  pdf: ["Documents", 1],
  text: ["Documents", 1],
  sheet: ["Documents", 1],
  slides: ["Documents", 1],
  book: ["Documents", 1],
  image: ["Pictures", 2],
  design: ["Pictures", 2],
  audio: ["Music", 3],
  video: ["Videos", 4],
  archive: ["Compressed", 5],
  disk: ["Compressed", 5],
  app: ["Programs", 6],
  shortcut: ["Shortcuts", 7],
  code: ["Code", 8],
  data: ["Data", 9],
  font: ["Fonts", 10],
  file: ["Other", 11],
};

function nameGroup(n: string): [string, number] {
  const c = n.trim().charAt(0).toUpperCase();
  if (/[A-Z]/.test(c)) return [c, c.charCodeAt(0)];
  if (/[0-9]/.test(c)) return ["0 – 9", 1];
  if (/\p{L}/u.test(c)) return [c, 5000 + c.charCodeAt(0)];
  return ["#", 0];
}

export type Group = { key: string; label: string; items: Entry[] };

/** Split an already-sorted list into groups (item order inside a group is kept). */
export function groupEntries(items: Entry[], by: GroupBy, descending: boolean): Group[] {
  if (by === "none") return [{ key: "", label: "", items }];
  const now = new Date();
  const map = new Map<string, { label: string; rank: number; items: Entry[] }>();
  for (const e of items) {
    let g: [string, number];
    switch (by) {
      case "name":
        g = nameGroup(e.n);
        break;
      case "modified":
        g = dateGroup(e.t ?? e.m, now);
        break;
      case "created":
        g = dateGroup(e.c, now);
        break;
      case "size":
        g = sizeGroup(e);
        break;
      case "kind":
        g = kindNames[kindOf(e)] ?? ["Other", 11];
        break;
      default: {
        const t = e.d ? "File folder" : typeName(e);
        g = [t, e.d ? -1 : 0];
      }
    }
    let bucket = map.get(g[0]);
    if (!bucket) {
      bucket = { label: g[0], rank: g[1], items: [] };
      map.set(g[0], bucket);
    }
    bucket.items.push(e);
  }
  const groups = [...map.values()];
  groups.sort((a, b) => {
    const r = a.rank - b.rank || a.label.localeCompare(b.label, undefined, { numeric: true, sensitivity: "base" });
    // Dates read newest-first; flip everything else with the sort direction.
    const flip = by === "modified" || by === "created" ? false : descending;
    return flip ? -r : r;
  });
  return groups.map((g) => ({ key: g.label, label: g.label, items: g.items }));
}
