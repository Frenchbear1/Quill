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
};
