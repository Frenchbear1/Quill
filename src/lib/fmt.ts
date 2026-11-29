import { sys } from "./store.svelte";

export function sep(): string {
  return sys.sep || "\\";
}

export function join(dir: string, name: string): string {
  const s = sep();
  return dir.endsWith(s) || dir.endsWith("/") ? dir + name : dir + s + name;
}

export function basename(path: string): string {
  if (!path) return "";
  const trimmed = path.length > 3 ? path.replace(/[\\/]+$/, "") : path;
  if (/^[A-Za-z]:\\?$/.test(trimmed)) return trimmed.slice(0, 2);
  if (trimmed === "/") return "/";
  const i = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  return i >= 0 ? trimmed.slice(i + 1) : trimmed;
}

export function dirname(path: string): string | null {
  if (!path) return null;
  if (/^[A-Za-z]:\\?$/.test(path) || path === "/") return null;
  if (/^\\\\[^\\]+\\[^\\]+\\?$/.test(path)) return null; // \\server\share
  const trimmed = path.replace(/[\\/]+$/, "");
  const i = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  if (i < 0) return null;
  const parent = trimmed.slice(0, i);
  if (/^[A-Za-z]:$/.test(parent)) return parent + "\\";
  if (parent === "") return "/";
  return parent;
}

/** Split a path into breadcrumb segments with their full paths. */
export function segments(path: string): { name: string; path: string }[] {
  const out: { name: string; path: string }[] = [];
  let p: string | null = path;
  while (p) {
    out.unshift({ name: basename(p), path: p });
    p = dirname(p);
  }
  return out;
}

export function driveOf(path: string): string {
  const m = /^([A-Za-z]):/.exec(path);
  if (m) return m[1].toUpperCase();
  const unc = /^\\\\[^\\]+\\[^\\]+/.exec(path);
  return unc ? unc[0].toLowerCase() : "/";
}

const units = ["B", "KB", "MB", "GB", "TB", "PB"];
export function size(bytes: number): string {
  if (!bytes) return "0 B";
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

const dayFmt = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const dateFmt = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", year: "numeric" });
const fullFmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function date(ms: number): string {
  if (!ms) return "";
  const d = new Date(ms);
  const now = new Date();
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  if (ms >= startToday) return `Today, ${dayFmt.format(d)}`;
  if (ms >= startToday - 86_400_000) return `Yesterday, ${dayFmt.format(d)}`;
  return dateFmt.format(d);
}

export function fullDate(ms: number): string {
  return ms ? fullFmt.format(new Date(ms)) : "Unknown";
}

export function count(n: number, word: string, plural = word + "s"): string {
  return `${n.toLocaleString()} ${n === 1 ? word : plural}`;
}

export function extOf(name: string): string {
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(i + 1).toLowerCase() : "";
}

export function stem(name: string): string {
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(0, i) : name;
}

/** "Just now", "5 min ago", "Yesterday", or a date. */
export function ago(ms: number): string {
  if (!ms) return "";
  const diff = Date.now() - ms;
  if (diff < 60_000) return "Just now";
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} min ago`;
  const d = new Date(ms);
  const now = new Date();
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  if (ms >= startToday) return `${Math.floor(diff / 3_600_000)} hr ago`;
  if (ms >= startToday - 86_400_000) return "Yesterday";
  if (diff < 7 * 86_400_000) return d.toLocaleDateString(undefined, { weekday: "long" });
  return dateFmt.format(d);
}
