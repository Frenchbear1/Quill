import { invoke, Channel, convertFileSrc } from "@tauri-apps/api/core";

export type Entry = {
  /** a unique key when names can repeat (Recycle Bin) */
  k?: string;
  /** name */ n: string;
  /** is folder */ d: boolean;
  /** size */ s: number;
  /** modified (ms) */ m: number;
  /** created (ms) */ c: number;
  /** attribute bits */ a: number;
  /** parent folder, search results only */ p?: string;
  /** note, e.g. why it's recommended (virtual folders) */ r?: string;
  /** when opened or added (virtual folders) */ t?: number;
  /** best page for a content hit */ g?: number;
  /** how many pages/parts matched */ h?: number;
  /** pages with matches */ pg?: number[];
  /** content hit: matching part id (to fetch its snippet) */ x?: number;
};

export const ATTR = { hidden: 1, system: 2, readonly: 4, link: 8, cloud: 16 } as const;

export type SortKey = "name" | "modified" | "created" | "size" | "type";

export type ListOpts = {
  sort: SortKey;
  desc: boolean;
  foldersFirst: boolean;
  showHidden: boolean;
  dirsOnly?: boolean;
};

export type Batch = { gen: number; total: number; offset: number; entries: Entry[]; done: boolean };
export type SysInfo = {
  platform: "windows" | "linux" | "macos";
  mica: boolean;
  accent: string | null;
  light: boolean;
  home: string;
  sep: string;
  version: string;
};
export type Place = { id: string; name: string; path: string };
export type Drive = {
  path: string;
  label: string;
  kind: string;
  filesystem: string;
  free: number;
  total: number;
  ready: boolean;
};
export type PathInfo = {
  path: string;
  exists: boolean;
  isDir: boolean;
  size: number;
  modified: number;
  created: number;
  accessed: number;
  readonly: boolean;
};
export type Conflict = {
  name: string;
  src: string;
  dest: string;
  srcDir: boolean;
  destDir: boolean;
  srcSize: number;
  destSize: number;
  srcModified: number;
  destModified: number;
};
export type Progress = {
  phase: "scan" | "copy" | "done";
  doneBytes: number;
  totalBytes: number;
  doneItems: number;
  totalItems: number;
  current: string;
};
export type TransferResult = {
  done: [string, string][];
  skipped: string[];
  errors: string[];
  cancelled: boolean;
};
export type Policy = "replace" | "skip" | "keepBoth";
export type Handler = { id: number; name: string; icon: string | null; exe: string; recommended: boolean };
export type DirSize = { bytes: number; files: number; folders: number; done: boolean };
export type TextPreview = { text: string; truncated: boolean; binary: boolean };
export type EditDoc = {
  text: string;
  encoding: "utf8" | "utf8bom" | "utf16le";
  eol: "crlf" | "lf";
  modified: number;
  readonly: string | null;
};
export type Shell = { id: string; name: string; program: string };
export type TermMsg = { kind: "data"; data: string } | { kind: "exit"; code: number };
export type IndexStatus = {
  state: "off" | "scanning" | "indexing" | "ready" | "";
  done: number;
  total: number;
  docs: number;
  bytes: number;
  roots: string[];
};
export type ContentQuery = {
  text: string;
  mode: "any" | "all" | "phrase" | "near" | "boolean";
  near: number;
  where: "any" | "heads" | "captions" | "body";
  matchCase: boolean;
  scope: string;
  limit: number;
  live?: boolean;
  snippets?: number;
};
export type SearchBatch = { entries: Entry[]; done: boolean; scanned: number };

export const isWindows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");

/** URL for Quill's own `quill://` protocol (icons, thumbnails, plugins). */
export function proto(path: string): string {
  return isWindows ? `http://quill.localhost${path}` : `quill://localhost${path}`;
}

export function fileUrl(path: string): string {
  return convertFileSrc(path);
}

export function iconUrl(path: string, size = 32, modified = 0): string {
  return proto(`/icon?size=${size}&m=${modified}&path=${encodeURIComponent(path)}`);
}

export function thumbUrl(path: string, size = 128, modified = 0): string {
  return proto(`/thumb?size=${size}&m=${modified}&path=${encodeURIComponent(path)}`);
}

export function appIconUrl(location: string, size = 32, exe = ""): string {
  const i = location.lastIndexOf("#");
  const file = i >= 0 ? location.slice(0, i) : location;
  const index = i >= 0 ? location.slice(i + 1) : "0";
  return proto(`/appicon?size=${size}&index=${index}&file=${encodeURIComponent(file)}&exe=${encodeURIComponent(exe)}`);
}

let opCounter = 1;
export const nextId = () => opCounter++;

export const api = {
  sysInfo: () => invoke<SysInfo>("sys_info"),
  places: () => invoke<Place[]>("places"),
  drives: () => invoke<Drive[]>("drives"),
  listDir(view: number, path: string, opts: ListOpts, gen: number, onBatch: (b: Batch) => void) {
    const ch = new Channel<Batch>();
    ch.onmessage = onBatch;
    return invoke<{ path: string; total: number }>("list_dir", { view, path, opts, gen, onBatch: ch });
  },
  stat: (path: string) => invoke<PathInfo>("stat", { path }),
  suggestDirs: (input: string, showHidden: boolean) => invoke<string[]>("suggest_dirs", { input, showHidden }),
  watch: (view: number, path: string) => invoke<void>("watch", { view, path }),
  unwatch: (view: number) => invoke<void>("unwatch", { view }),
  search(id: number, root: string, query: string, showHidden: boolean, onBatch: (b: SearchBatch) => void) {
    const ch = new Channel<SearchBatch>();
    ch.onmessage = onBatch;
    return invoke<void>("search", { id, root, query, showHidden, onBatch: ch });
  },
  cancel: (id: number) => invoke<void>("cancel_op", { id }),
  conflicts: (sources: string[], dest: string) => invoke<Conflict[]>("conflicts", { sources, dest }),
  transfer(
    id: number,
    sources: string[],
    dest: string,
    mode: "copy" | "move",
    policy: Policy,
    onProgress: (p: Progress) => void,
  ) {
    const ch = new Channel<Progress>();
    ch.onmessage = onProgress;
    return invoke<TransferResult>("transfer", { id, sources, dest, mode, policy, onProgress: ch });
  },
  delete: (paths: string[], permanent: boolean) => invoke<void>("delete_items", { paths, permanent }),
  restore: (paths: string[]) => invoke<number>("restore_items", { paths }),
  rename: (path: string, name: string) => invoke<string>("rename_item", { path, name }),
  bulkRename: (pairs: [string, string][]) =>
    invoke<{ done: [string, string][]; errors: string[] }>("bulk_rename", { pairs }),
  create: (dir: string, name: string, folder: boolean) => invoke<string>("create_item", { dir, name, folder }),
  dirSize(id: number, path: string, onTick: (d: DirSize) => void) {
    const ch = new Channel<DirSize>();
    ch.onmessage = onTick;
    return invoke<DirSize>("dir_size", { id, path, onTick: ch });
  },
  readText: (path: string, max = 256 * 1024) => invoke<TextPreview>("read_text", { path, max }),
  writeText: (path: string, text: string) => invoke<void>("write_text", { path, text }),
  open: (path: string) => invoke<void>("open_path", { path }),
  runAsAdmin: (path: string) => invoke<void>("run_as_admin", { path }),
  openWithList: (path: string) => invoke<Handler[]>("open_with_list", { path }),
  openWithInvoke: (id: number, paths: string[]) => invoke<void>("open_with_invoke", { id, paths }),
  openWithDialog: (path: string) => invoke<void>("open_with_dialog", { path }),
  nativeProperties: (path: string) => invoke<void>("native_properties", { path }),
  nativeMenu: (paths: string[], extended: boolean) => invoke<void>("native_menu", { paths, extended }),
  terminal: (path: string) => invoke<void>("open_terminal", { path }),
  clipSet: (paths: string[], cut: boolean) => invoke<void>("clipboard_set", { paths, cut }),
  clipGet: () => invoke<{ paths: string[]; cut: boolean }>("clipboard_get"),
  clipClear: () => invoke<void>("clipboard_clear"),
  clipHas: () => invoke<boolean>("clipboard_has"),
  pluginsDir: () => invoke<string>("plugins_dir"),
  listPlugins: () => invoke<any[]>("list_plugins"),
  showWindow: () => invoke<void>("show_window"),
  readForEdit: (path: string) => invoke<EditDoc>("read_for_edit", { path }),
  saveText: (path: string, text: string, encoding: string, eol: string, expected: number, force: boolean) =>
    invoke<number>("save_text", { path, text, encoding, eol, expected, force }),
  track: (path: string, dir: boolean) => invoke<void>("track", { path, dir }).catch(() => {}),
  recommended: (limit: number, exclude: string[] = []) =>
    invoke<Entry[]>("recommended", { limit, tz: -new Date().getTimezoneOffset(), exclude }),
  recent: (limit: number, includeWindows: boolean) => invoke<Entry[]>("recent", { limit, includeWindows }),
  gallery: (limit: number) => invoke<Entry[]>("gallery", { limit }),
  binList: () => invoke<Entry[]>("bin_list"),
  binRestore: (keys: string[]) => invoke<number>("bin_restore", { keys }),
  binPurge: (keys: string[] | null) => invoke<number>("bin_purge", { keys }),
  learningSettings: (paused: boolean, scope: string) => invoke<void>("learning_settings", { paused, scope }),
  forgetItem: (path: string) => invoke<void>("forget_item", { path }),
  clearHistory: () => invoke<void>("clear_history"),
  termShells: () => invoke<Shell[]>("term_shells"),
  termSpawn(id: number, shell: string, cwd: string, command: string | null, cols: number, rows: number, onData: (m: TermMsg) => void) {
    const ch = new Channel<TermMsg>();
    ch.onmessage = onData;
    return invoke<string>("term_spawn", { id, shell, cwd, command, cols, rows, onData: ch });
  },
  termWrite: (id: number, data: string) => invoke<void>("term_write", { id, data }),
  termResize: (id: number, cols: number, rows: number) => invoke<void>("term_resize", { id, cols, rows }),
  termKill: (id: number) => invoke<void>("term_kill", { id }),
  termAdmin: (shell: string, cwd: string, command: string | null) => invoke<void>("term_admin", { shell, cwd, command }),
  restartAsAdmin: () => invoke<void>("restart_as_admin"),
  isAdmin: () => invoke<boolean>("is_admin"),
  indexConfigure: (enabled: boolean, extra: string[]) => invoke<string[]>("index_configure", { enabled, extra }),
  indexStatus: () => invoke<IndexStatus>("index_status"),
  indexRebuild: () => invoke<void>("index_rebuild"),
  contentSearch: (query: ContentQuery) =>
    invoke<{ entries: Entry[]; ms: number; terms: string[] }>("content_search", { query }),
  launchPaths: () => invoke<string[]>("launch_paths"),
  defaultAppStatus: () => invoke<{ supported: boolean; enabled: boolean }>("default_app_status"),
  setDefaultApp: (enable: boolean) => invoke<void>("set_default_app", { enable }),
  indexPeek: (paths: string[]) => invoke<[string, string][]>("index_peek", { paths }),
  contentSnippets: (query: ContentQuery, rids: number[]) =>
    invoke<[number, string][]>("content_snippets", { query, rids }),
};
