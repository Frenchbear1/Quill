// Streamline inside Quill: calls to the Rust side.
import { invoke, Channel } from "@tauri-apps/api/core";

export type Config = { root: string; owner: string; excluded: string[]; parallel: number; targets: Record<string, string> };
export type PlaySummary = {
  kind: string;
  action: string;
  label: string;
  detail: string;
  canPlay: boolean;
  port: number | null;
  stopFile: string | null;
  notes: string[];
};
export type Project = {
  name: string;
  path: string;
  url: string;
  slug: string | null;
  branch: string;
  changed: number;
  ahead: number;
  behind: number;
  edited: number;
  play: PlaySummary;
};
export type Account = { user: string; active: boolean };
export type Auth = { ghFound: boolean; signedIn: boolean; user: string | null; accounts: Account[] };
export type Links = { repo: string; homepage: string; pages: string; release: string; private: boolean; description: string };
export type FileInWay = { path: string; kind: string };
export type Outcome = {
  name: string;
  branch: string;
  state: "Updated" | "Cloned" | "Current" | "Skipped" | "Paused" | "Error";
  detail: string;
  info?: { code: string; files?: FileInWay[]; moreFiles: number; commits?: string[]; onBranch?: string };
};
export type SyncEvent =
  | { kind: "phase"; text: string }
  | { kind: "progress"; done: number; total: number }
  | { kind: "result"; result: Outcome }
  | { kind: "done"; summary: string; warning: string | null; cancelled: boolean; error: string | null };
export type Go =
  | { how: "terminal"; file: string; cwd: string; title: string }
  | { how: "open"; path: string }
  | { how: "url"; url: string }
  | { how: "extension"; dir: string }
  | { how: "nothing"; reason: string };
export type Editor = { id: string; label: string; exe: string };
export type Incoming = { branch: string; ahead: number; behind: number; files: [string, string][]; commits: string[]; local: string[] };
export type Repo = { name: string; fullName: string; url: string; branch: string };
export type UploadPlan = {
  branch: string;
  web: string;
  files: { path: string; status: "new" | "modified" | "unchanged"; size: number }[];
  filesTruncated: boolean;
  new: number;
  modified: number;
  unchanged: number;
  bytes: number;
  excluded: string[];
  excludedCount: number;
  tooLarge: string[];
  ignoredCount: number;
  warnings: string[];
  ahead: number;
  behind: number;
};
export type CheckResult = {
  path: string;
  name: string;
  status: "ok" | "fail" | "warn" | "skip";
  label: string;
  detail: string;
  note: string;
  problem: string;
  output: string[];
  at: number;
};
export type Health = { results: Record<string, CheckResult>; ignored: string[] };
export type CheckEvent =
  | { kind: "progress"; done: number; total: number; name: string }
  | { kind: "result"; result: CheckResult }
  | { kind: "done"; ok: number; fail: number; warn: number; skip: number; cancelled: boolean };
export type Applied = {
  name: string;
  path: string;
  ok: boolean;
  errors: string[];
  warnings: string[];
  cannotRun: string | null;
  questions: string[];
  label: string;
  detail: string;
};

export const papi = {
  config: () => invoke<Config>("projects_config"),
  setConfig: (config: Config) => invoke<void>("projects_set_config", { config }),
  scan: (root: string) => invoke<Project[]>("projects_scan", { root }),
  auth: () => invoke<Auth>("projects_auth"),
  switchTo: (user: string) => invoke<Auth>("projects_switch", { user }),
  logout: (user: string) => invoke<Auth>("projects_logout", { user }),
  links: (slugs: string[], refresh: boolean) => invoke<Record<string, Links>>("projects_links", { slugs, refresh }),
  sync: (on: (e: SyncEvent) => void) => {
    const ch = new Channel<SyncEvent>();
    ch.onmessage = on;
    return invoke<void>("projects_sync", { onEvent: ch });
  },
  cancelSync: () => invoke<void>("projects_sync_cancel"),
  retry: (name: string) => invoke<Outcome>("projects_retry", { name }),
  fix: (project: string, file: string, action: "move" | "delete" | "restore") => invoke<void>("projects_fix", { project, file, action }),
  play: (path: string, name: string) => invoke<Go>("projects_play", { path, name }),
  stopServing: (path: string) => invoke<boolean>("projects_stop_serving", { path }),
  serving: () => invoke<string[]>("projects_serving"),
  editors: () => invoke<Editor[]>("projects_editors"),
  openIn: (editor: string, folder: string) => invoke<void>("projects_open_in", { editor, folder }),
  incoming: (path: string) => invoke<Incoming>("projects_incoming", { path }),
  getFile: (path: string, file: string) => invoke<void>("projects_get_file", { path, file }),
  notDownloaded: () => invoke<Repo[]>("projects_not_downloaded"),
  clone: (url: string) => invoke<string>("projects_clone", { url }),
  uploadPreview: (path: string, items: string[], sub: string) => invoke<UploadPlan>("projects_upload_preview", { path, items, sub }),
  upload: (path: string, items: string[], sub: string, message: string, onLog: (l: string) => void) => {
    const ch = new Channel<string>();
    ch.onmessage = onLog;
    return invoke<[string, string]>("projects_upload", { path, items, sub, message, onLog: ch });
  },
  health: () => invoke<Health>("projects_health"),
  ignore: (path: string, ignored: boolean) => invoke<Health>("projects_ignore", { path, ignored }),
  check: (paths: string[], on: (e: CheckEvent) => void) => {
    const ch = new Channel<CheckEvent>();
    ch.onmessage = on;
    return invoke<void>("projects_check", { paths, onEvent: ch });
  },
  cancelCheck: () => invoke<void>("projects_check_cancel"),
  fixPrompt: (path: string) => invoke<string>("projects_fix_prompt", { path }),
  fixBatchPrompt: () => invoke<[string, number]>("projects_fix_batch_prompt"),
  applyReply: (reply: string, path: string | null, save: boolean) => invoke<Applied[]>("projects_apply_reply", { reply, path, save }),
  resetPlay: (path: string) => invoke<void>("projects_reset_play", { path }),
  sharePrompt: (path: string, chosen: [string, string][], device: string, note: string, priv: boolean) =>
    invoke<string>("projects_share_prompt", { path, chosen, device, note, private: priv }),
  shareSave: (path: string, reply: string) => invoke<string>("projects_share_save", { path, reply }),
  shareZip: (path: string) => invoke<string>("projects_share_zip", { path }),
};
