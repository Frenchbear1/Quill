import { api, nextId, type Drive, type Entry, type ListOpts, type Place, type SortKey, type SysInfo } from "./api";
import { basename, join } from "./fmt";

// ---------------------------------------------------------------- system

export const sys: SysInfo = $state({
  platform: "windows",
  mica: false,
  accent: null,
  light: true,
  home: "",
  sep: "\\",
  version: "0.1.0",
});

// ---------------------------------------------------------------- settings

export type Theme = "system" | "light" | "dark";
export type { ViewMode, GroupBy } from "./views";
import type { GroupBy, ViewMode } from "./views";
export type Density = "compact" | "comfortable";

export type Settings = {
  theme: Theme;
  accent: string; // "system" or a hex colour
  density: Density;
  /** 0 = super slim … 100 = roomy (75 is the classic comfortable look) */
  spacing: number;
  /** "one" = a single button that slides out Back/Forward/Up/Refresh */
  navStyle: "one" | "all";
  view: ViewMode;
  group: GroupBy;
  sort: SortKey;
  desc: boolean;
  foldersFirst: boolean;
  showHidden: boolean;
  showExtensions: boolean;
  confirmDelete: boolean;
  preview: boolean;
  previewWidth: number;
  sidebarWidth: number;
  restoreTabs: boolean;
  gridSize: number;
  pinned: string[];
  /** quill = Quill's own icons; windows = the icons Windows shows; simple = outlines */
  iconStyle: "quill" | "windows" | "simple";
  /** command id → key combos, replacing the built-in ones */
  keymap: Record<string, string[]>;
  folderColor: string;
  learn: boolean;
  recentScope: "folders" | "drives" | "off";
  recentFromWindows: boolean;
  term: TermSettings;
  termPresets: TermPreset[];
  contentSearch: boolean;
  searchFolders: string[];
  searchMode: "names" | "contents";
  contentMode: "any" | "all" | "phrase" | "near" | "boolean";
  nearDistance: number;
  searchWhere: "any" | "heads" | "captions" | "body";
  matchCase: boolean;
};

export type TermSettings = {
  shell: string; // "" = best available
  theme: "quill" | "midnight" | "paper" | "ocean" | "ember";
  fontFamily: string;
  fontSize: number;
  cursor: "bar" | "block" | "underline";
  blink: boolean;
  opacity: number; // 0.5..1 background
};

export type TermPreset = {
  id: string;
  name: string;
  command: string;
  shell: string; // "" = default
  folder: string; // "" = the folder you're in
  admin: boolean;
};

const defaults: Settings = {
  theme: "system",
  accent: "system",
  density: "comfortable",
  spacing: 75,
  navStyle: "one",
  view: "details",
  group: "none",
  sort: "name",
  desc: false,
  foldersFirst: true,
  showHidden: false,
  showExtensions: true,
  confirmDelete: false,
  preview: false,
  previewWidth: 340,
  sidebarWidth: 232,
  restoreTabs: true,
  gridSize: 112,
  pinned: [],
  iconStyle: "quill",
  keymap: {},
  folderColor: "",
  learn: true,
  recentScope: "folders",
  recentFromWindows: true,
  term: { shell: "", theme: "quill", fontFamily: "Cascadia Mono", fontSize: 13, cursor: "bar", blink: true, opacity: 1 },
  termPresets: [{ id: "claude", name: "Claude", command: "claude", shell: "", folder: "", admin: false }],
  contentSearch: true,
  searchFolders: [],
  searchMode: "names",
  contentMode: "all",
  nearDistance: 8,
  searchWhere: "any",
  matchCase: false,
};

function loadSettings(): Settings {
  try {
    const saved = JSON.parse(localStorage.getItem("quill.settings") ?? "{}");
    if (saved.view === "grid") saved.view = "medium"; // from 0.3
    if (saved.spacing === undefined && saved.density === "compact") saved.spacing = 38; // from 0.4
    return { ...defaults, ...saved, term: { ...defaults.term, ...(saved.term ?? {}) } };
  } catch {
    return { ...defaults };
  }
}

export const settings: Settings = $state(loadSettings());

export function saveSettings() {
  try {
    localStorage.setItem("quill.settings", JSON.stringify($state.snapshot(settings)));
  } catch {
    /* storage may be unavailable */
  }
}

export function listOpts(): ListOpts {
  return {
    sort: settings.sort,
    desc: settings.desc,
    foldersFirst: settings.foldersFirst,
    showHidden: settings.showHidden,
  };
}

// ---------------------------------------------------------------- per-folder views

type FolderView = { view?: ViewMode; group?: GroupBy; t: number };

function loadFolderViews(): Record<string, FolderView> {
  try {
    return JSON.parse(localStorage.getItem("quill.folderViews") ?? "{}");
  } catch {
    return {};
  }
}

/** Each folder remembers its own view and grouping, like Explorer. */
export const folderViews: Record<string, FolderView> = $state(loadFolderViews());

const fkey = (path: string) => path.toLowerCase().replace(/[\\/]+$/, "");

export function viewFor(path: string): ViewMode {
  const v = folderViews[fkey(path)]?.view;
  if (v) return v;
  if (path === GALLERY) return "medium";
  if (path === BIN) return "details";
  return settings.view;
}

export function groupFor(path: string): GroupBy {
  const g = folderViews[fkey(path)]?.group;
  if (g) return g;
  if (path === GALLERY || path === BIN) return "modified";
  // Like Explorer, Downloads starts out grouped by date.
  const dl = nav.places.find((p) => p.id === "downloads")?.path;
  if (dl && fkey(dl) === fkey(path)) return "modified";
  return settings.group;
}

export function rememberView(path: string, patch: { view?: ViewMode; group?: GroupBy }) {
  const k = fkey(path);
  folderViews[k] = { ...folderViews[k], ...patch, t: Date.now() };
  const keys = Object.keys(folderViews);
  if (keys.length > 3000) {
    keys.sort((a, b) => folderViews[a].t - folderViews[b].t);
    for (const old of keys.slice(0, keys.length - 2500)) delete folderViews[old];
  }
  try {
    localStorage.setItem("quill.folderViews", JSON.stringify($state.snapshot(folderViews)));
  } catch {
    /* ignore */
  }
}

/** "Use this view everywhere": make it the default and forget per-folder choices. */
export function applyViewEverywhere(view: ViewMode, group: GroupBy) {
  settings.view = view;
  settings.group = group;
  for (const k of Object.keys(folderViews)) delete folderViews[k];
  try {
    localStorage.setItem("quill.folderViews", "{}");
  } catch {
    /* ignore */
  }
  saveSettings();
}

// ---------------------------------------------------------------- places

export const nav = $state({
  places: [] as Place[],
  drives: [] as Drive[],
  recent: [] as string[],
});

export async function refreshDrives() {
  try {
    nav.drives = await api.drives();
  } catch {
    /* ignore */
  }
}

function pushRecent(path: string) {
  nav.recent = [path, ...nav.recent.filter((p) => p !== path)].slice(0, 30);
}

// ---------------------------------------------------------------- tabs

export type SearchState = {
  query: string;
  root: string;
  running: boolean;
  scanned: number;
  id: number;
  /** "names" walks folders; "contents" asks the index */
  kind: "names" | "contents";
  /** content search: how long the index took, ms */
  ms?: number;
  /** content search: the folder was outside the indexed folders */
  everywhere?: boolean;
  error?: string;
};

function samePrefix(path: string, root: string) {
  const p = path.toLowerCase().replace(/[\\/]+$/, "");
  const r = root.toLowerCase().replace(/[\\/]+$/, "");
  return p === r || p.startsWith(r + "\\") || p.startsWith(r + "/");
}

export const HOME = "quill:home";
export const RECENT = "quill:recent";
export const FORYOU = "quill:foryou";
export const GALLERY = "quill:gallery";
export const BIN = "quill:bin";
const virtualTitles: Record<string, string> = {
  [HOME]: "Home", [RECENT]: "Recent", [FORYOU]: "Recommended", [GALLERY]: "Gallery", [BIN]: "Recycle Bin",
};
export const isVirtual = (path: string) => path.startsWith("quill:");

export function entryPath(tab: Tab, e: Entry): string {
  return join(e.p ?? tab.path, e.n);
}

export function entryKey(e: Entry): string {
  if (e.k) return e.k;
  return e.p ? join(e.p, e.n) : e.n;
}

export class Tab {
  readonly id = nextId();
  path = $state("");
  entries: Entry[] = $state.raw([]);
  total = $state(0);
  loading = $state(false);
  error: string | null = $state(null);
  filter = $state("");
  search: SearchState | null = $state(null);
  selected: Set<string> = $state.raw(new Set());
  focus: string | null = $state(null);
  anchor: string | null = null;
  renaming: string | null = $state(null);
  back: string[] = $state([]);
  forward: string[] = $state([]);
  scrollTop = 0;
  /** Keys of rows that should look "cut" (clipboard). */
  private gen = 0;

  virtual = $derived(isVirtual(this.path));
  title = $derived(
    this.search ? `${this.search.kind === "contents" ? "Inside files" : "Search"}: ${this.search.query}` : virtualTitles[this.path] ?? (basename(this.path) || "Quill"),
  );

  visible: Entry[] = $derived.by(() => {
    const f = this.filter.trim().toLowerCase();
    if (!f || this.search) return this.entries;
    const words = f.split(/\s+/);
    return this.entries.filter((e) => {
      const n = e.n.toLowerCase();
      return words.every((w) => n.includes(w));
    });
  });

  constructor(path: string) {
    this.path = path;
  }

  async navigate(path: string, opts: { history?: boolean; keepFilter?: boolean; track?: boolean } = {}) {
    if (!path) return;
    if (opts.track !== false && !isVirtual(path) && opts.history !== false) api.track(path, true);
    this.cancelSearch();
    if (opts.history !== false && this.path && this.path !== path) {
      this.back = [...this.back, this.path].slice(-100);
      this.forward = [];
    }
    if (!opts.keepFilter) this.filter = "";
    this.selected = new Set();
    this.focus = null;
    this.anchor = null;
    this.scrollTop = 0;
    this.path = path;
    await this.load();
  }

  /** Reload the current folder, keeping selection and scroll. */
  async load(quiet = false) {
    if (this.search) return;
    const gen = ++this.gen;
    if (this.virtual) {
      this.error = null;
      if (this.path === HOME) {
        this.entries = [];
        this.total = 0;
        return;
      }
      if (!quiet) this.loading = true;
      try {
        const list =
          this.path === RECENT
            ? await api.recent(300, settings.recentFromWindows)
            : this.path === GALLERY
              ? await api.gallery(20000)
              : this.path === BIN
                ? (await api.binList()).map((e) => ({ ...e, k: e.r }))
                : await api.recommended(120);
        if (gen !== this.gen) return;
        this.entries = list;
        this.total = list.length;
      } catch (err) {
        if (gen === this.gen) this.error = String(err);
      } finally {
        if (gen === this.gen) this.loading = false;
      }
      api.unwatch(this.id).catch(() => {});
      return;
    }
    if (!quiet) this.loading = true;
    let acc: Entry[] = [];
    const firstPaint = !quiet;
    try {
      const meta = await api.listDir(this.id, this.path, listOpts(), gen, (b) => {
        if (b.gen !== gen) return;
        if (b.offset === 0) acc = [];
        acc.push(...b.entries);
        this.total = b.total;
        if (firstPaint || b.done) {
          this.entries = acc.slice();
          this.error = null;
          if (b.offset === 0) this.loading = false;
        }
      });
      if (gen !== this.gen) return;
      if (meta.path !== this.path) this.path = meta.path;
      this.entries = acc;
      this.error = null;
      // Drop selection for items that disappeared.
      if (this.selected.size) {
        const names = new Set(acc.map((e) => e.n));
        const next = new Set([...this.selected].filter((k) => names.has(k)));
        if (next.size !== this.selected.size) this.selected = next;
      }
      pushRecent(this.path);
      api.watch(this.id, this.path).catch(() => {});
    } catch (err) {
      if (gen !== this.gen || String(err) === "superseded") return;
      this.entries = [];
      this.total = 0;
      this.error = String(err);
    } finally {
      if (gen === this.gen) this.loading = false;
    }
  }

  goBack() {
    const prev = this.back.at(-1);
    if (!prev) return;
    this.back = this.back.slice(0, -1);
    this.forward = [this.path, ...this.forward];
    this.navigate(prev, { history: false });
  }

  goForward() {
    const next = this.forward[0];
    if (!next) return;
    this.forward = this.forward.slice(1);
    this.back = [...this.back, this.path];
    this.navigate(next, { history: false });
  }

  async runSearch(query: string) {
    const q = query.trim();
    if (!q) return this.cancelSearch();
    this.cancelSearch();
    const id = nextId();
    const root = this.virtual ? sys.home : this.path;
    this.search = { query: q, root, running: true, scanned: 0, id, kind: "names" };
    this.entries = [];
    this.selected = new Set();
    this.focus = null;
    let acc: Entry[] = [];
    let last = 0;
    try {
      await api.search(id, root, q, settings.showHidden, (b) => {
        if (this.search?.id !== id) return;
        acc.push(...b.entries);
        this.search.scanned = b.scanned;
        const now = performance.now();
        if (b.done || now - last > 120) {
          last = now;
          this.entries = acc.slice();
        }
        if (b.done) this.search.running = false;
      });
    } catch (err) {
      toast(String(err), "error");
    } finally {
      if (this.search?.id === id) {
        this.search.running = false;
        this.entries = acc;
      }
    }
  }

  /** Search inside documents using the index. Fast enough to run as you type. */
  async runContentSearch(query: string) {
    const q = query.trim();
    if (!q) {
      if (this.search?.kind === "contents") this.exitSearch();
      return;
    }
    if (this.search && this.search.kind !== "contents") this.cancelSearch();
    const id = nextId();
    const inRoots = !this.virtual && ui.index.roots.some((r) => samePrefix(this.path, r));
    const root = this.search?.kind === "contents" ? this.search.root : this.virtual ? "" : this.path;
    const scope = inRoots || this.search?.kind === "contents" ? root : "";
    if (!this.search) {
      this.selected = new Set();
      this.focus = null;
    }
    this.search = { query: q, root: root || this.path, running: true, scanned: 0, id, kind: "contents", everywhere: !scope };
    const cq = {
      text: q,
      mode: settings.contentMode,
      near: settings.nearDistance,
      where: settings.searchWhere,
      matchCase: settings.matchCase,
      scope: scope && !this.virtual ? scope : "",
      limit: 300,
      live: true,
      snippets: 40,
    };
    try {
      const r = await api.contentSearch(cq);
      if (this.search?.id !== id) return;
      this.entries = r.entries;
      this.search.ms = r.ms;
      this.search.error = undefined;
      ui.highlight = r.terms;
      // Fill in the rest of the snippets right after the first screen shows.
      const missing = r.entries.filter((e) => !e.r && e.x !== undefined);
      for (let i = 0; i < missing.length; i += 60) {
        const chunk = missing.slice(i, i + 60);
        const got = await api.contentSnippets(cq, chunk.map((e) => e.x!)).catch(() => []);
        if (this.search?.id !== id) return;
        const map = new Map(got);
        this.entries = this.entries.map((e) => (e.x !== undefined && map.has(e.x) ? { ...e, r: map.get(e.x) } : e));
      }
    } catch (e) {
      if (this.search?.id !== id) return;
      this.entries = [];
      this.search.error = String(e);
    } finally {
      if (this.search?.id === id) this.search.running = false;
    }
  }

  cancelSearch() {
    if (!this.search) return;
    if (this.search.kind === "names") api.cancel(this.search.id).catch(() => {});
    this.search = null;
  }

  exitSearch() {
    if (!this.search) return;
    const wasContents = this.search.kind === "contents";
    this.cancelSearch();
    this.filter = "";
    if (wasContents) ui.highlight = [];
    this.load();
  }

  selectedEntries(): Entry[] {
    if (!this.selected.size) return [];
    return this.visible.filter((e) => this.selected.has(entryKey(e)));
  }

  selectedPaths(): string[] {
    return this.selectedEntries().map((e) => entryPath(this, e));
  }

  focusedEntry(): Entry | undefined {
    if (!this.focus) return undefined;
    return this.visible.find((e) => entryKey(e) === this.focus);
  }

  select(keys: string[], focus?: string) {
    this.selected = new Set(keys);
    if (focus !== undefined) this.focus = focus;
    if (keys.length) this.anchor = focus ?? keys[0];
  }

  dispose() {
    this.gen++;
    this.cancelSearch();
    api.unwatch(this.id).catch(() => {});
  }
}

export const app = $state({
  tabs: [] as Tab[],
  active: 0,
});

export function activeTab(): Tab {
  return app.tabs[app.active] ?? app.tabs[0];
}

export function openTab(path: string, activate = true): Tab {
  const t = new Tab(path);
  const at = Math.min(app.active + 1, app.tabs.length);
  app.tabs.splice(at, 0, t);
  if (activate) app.active = at;
  t.load();
  persistTabs();
  return t;
}

export function closeTab(index: number) {
  if (app.tabs.length <= 1) {
    // Closing the last tab just goes back to the Home page.
    activeTab().navigate(HOME);
    return;
  }
  const [t] = app.tabs.splice(index, 1);
  t.dispose();
  if (app.active >= app.tabs.length) app.active = app.tabs.length - 1;
  else if (index < app.active) app.active--;
  closedTabs.push(t.path);
  persistTabs();
}

const closedTabs: string[] = [];
export function reopenClosedTab() {
  const p = closedTabs.pop();
  if (p) openTab(p);
}

export function persistTabs() {
  try {
    localStorage.setItem(
      "quill.tabs",
      JSON.stringify({ paths: app.tabs.map((t) => t.search?.root ?? t.path), active: app.active }),
    );
  } catch {
    /* ignore */
  }
}

export function savedTabs(): { paths: string[]; active: number } | null {
  try {
    const v = JSON.parse(localStorage.getItem("quill.tabs") ?? "null");
    return v && Array.isArray(v.paths) && v.paths.length ? v : null;
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------- UI chrome

export type MenuItem =
  | {
      label: string;
      icon?: any;
      iconUrl?: string;
      shortcut?: string;
      danger?: boolean;
      bold?: boolean;
      disabled?: boolean;
      checked?: boolean;
      run?: () => void;
      submenu?: MenuItem[] | (() => Promise<MenuItem[]>);
    }
  | "-";

export const ui = $state({
  menu: null as null | { x: number; y: number; items: MenuItem[] },
  palette: false,
  settings: false,
  focusAddress: 0,
  focusSearch: 0,
  clipboardKeys: new Set<string>() as Set<string>,
  clipboardCut: false,
  dragging: null as null | { count: number; label: string; x: number; y: number; target: string | null; copy: boolean },
  bulkRename: null as null | string[],
  properties: null as null | string[],
  /** paths whose icon is being customized */
  looks: null as null | string[],
  /** which view the right-hand pane shows */
  rightView: "preview" as "preview" | "terminal",
  terminalOpen: false,
  terminalExpanded: false,
  presetEdit: null as null | TermPresetDraft,
  /** words to highlight in the preview after a content search */
  highlight: [] as string[],
  index: { state: "", done: 0, total: 0, docs: 0, bytes: 0, roots: [] } as import("./api").IndexStatus,
});

export type TermPresetDraft = TermPreset & { isNew: boolean };

// ---------------------------------------------------------------- editor

export const editor = $state({
  path: "",
  name: "",
  dirty: false,
  expanded: false,
  /** set by the editor component: saves and resolves true on success */
  save: null as null | (() => Promise<boolean>),
});

// ---------------------------------------------------------------- toasts

export type Toast = {
  id: number;
  text: string;
  kind: "info" | "error" | "success";
  action?: { label: string; run: () => void };
};

export const toasts: Toast[] = $state([]);

export function toast(text: string, kind: Toast["kind"] = "info", action?: Toast["action"], ms = 4200) {
  const t: Toast = { id: nextId(), text, kind, action };
  toasts.push(t);
  if (toasts.length > 4) toasts.shift();
  setTimeout(() => dismissToast(t.id), kind === "error" ? ms + 2500 : ms);
}

export function dismissToast(id: number) {
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
}

// ---------------------------------------------------------------- operations

export type Job = {
  id: number;
  label: string;
  done: number;
  total: number;
  current: string;
  phase: string;
};

export const jobs: Job[] = $state([]);

// ---------------------------------------------------------------- undo

type Undo = { label: string; run: () => Promise<void> };
const undoStack: Undo[] = [];

export function pushUndo(label: string, run: () => Promise<void>) {
  undoStack.push({ label, run });
  if (undoStack.length > 50) undoStack.shift();
}

export async function undo() {
  const u = undoStack.pop();
  if (!u) {
    toast("Nothing to undo");
    return;
  }
  try {
    await u.run();
    toast(`Undid ${u.label}`, "success");
  } catch (e) {
    toast(`Couldn't undo ${u.label}: ${e}`, "error");
  }
  refreshAll();
}

export function refreshAll() {
  for (const t of app.tabs) t.load(true);
}

// ---------------------------------------------------------------- dialogs

export type DialogSpec =
  | { kind: "confirm"; title: string; message: string; confirm: string; danger?: boolean; resolve: (v: boolean) => void }
  | { kind: "conflict"; conflicts: import("./api").Conflict[]; mode: "copy" | "move"; resolve: (v: import("./api").Policy | null) => void }
  | { kind: "prompt"; title: string; label: string; value: string; confirm: string; resolve: (v: string | null) => void }
  | { kind: "choice"; title: string; message: string; choices: { label: string; value: string; style?: "primary" | "danger" }[]; resolve: (v: string | null) => void };

export const dialogs: { current: DialogSpec | null } = $state({ current: null });

export function confirmDialog(title: string, message: string, confirm: string, danger = false) {
  return new Promise<boolean>((resolve) => {
    dialogs.current = { kind: "confirm", title, message, confirm, danger, resolve };
  });
}

export function conflictDialog(conflicts: import("./api").Conflict[], mode: "copy" | "move") {
  return new Promise<import("./api").Policy | null>((resolve) => {
    dialogs.current = { kind: "conflict", conflicts, mode, resolve };
  });
}

export function promptDialog(title: string, label: string, value: string, confirm: string) {
  return new Promise<string | null>((resolve) => {
    dialogs.current = { kind: "prompt", title, label, value, confirm, resolve };
  });
}

export function choiceDialog(title: string, message: string, choices: { label: string; value: string; style?: "primary" | "danger" }[]) {
  return new Promise<string | null>((resolve) => {
    dialogs.current = { kind: "choice", title, message, choices, resolve };
  });
}

/** If the editor has unsaved changes, ask what to do. Resolves false to cancel. */
export async function settleEditor(): Promise<boolean> {
  if (!editor.path || !editor.dirty) return true;
  const choice = await choiceDialog(
    `Save changes to ${editor.name}?`,
    "Your changes will be lost if you don't save them.",
    [
      { label: "Cancel", value: "cancel" },
      { label: "Don't save", value: "discard" },
      { label: "Save", value: "save", style: "primary" },
    ],
  );
  if (choice === "save") return (await editor.save?.()) ?? false;
  return choice === "discard";
}

export async function closeEditor(force = false) {
  if (!force && !(await settleEditor())) return false;
  editor.path = "";
  editor.name = "";
  editor.dirty = false;
  editor.expanded = false;
  editor.save = null;
  return true;
}

export async function openEditor(path: string) {
  if (editor.path === path) return;
  if (!(await closeEditor())) return;
  editor.path = path;
  editor.name = basename(path);
  editor.dirty = false;
  settings.preview = true;
  api.track(path, false);
}
