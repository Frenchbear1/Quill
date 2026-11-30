// Streamline inside Quill: state for the Projects view.

import { api } from "../api";
import { toast } from "../store.svelte";
import { closeSession, newTerminal, terms } from "../term/terms.svelte";
import { papi, type Auth, type Config, type Editor, type Links, type Outcome, type Project } from "./api";

export const proj = $state({
  config: null as Config | null,
  list: [] as Project[],
  loading: false,
  loaded: false,
  auth: null as Auth | null,
  links: {} as Record<string, Links>,
  editors: [] as Editor[],
  sort: (localStorage.getItem("quill.projects.sort") ?? "edited") as "edited" | "name" | "status",
  filter: "",
  /** tab ids showing plain files in the projects folder */
  filesFor: new Set<number>(),
  sync: null as null | {
    running: boolean;
    phase: string;
    done: number;
    total: number;
    results: Outcome[];
    summary: string;
    warning: string | null;
    error: string | null;
  },
  /** project path → terminal session id running it */
  running: {} as Record<string, number>,
  serving: [] as string[],
});

const norm = (p: string) => p.toLowerCase().replace(/[\\/]+$/, "");

export function isProjectsRoot(path: string) {
  return !!proj.config?.root && norm(path) === norm(proj.config.root);
}

let configP: Promise<void> | null = null;
export function loadConfig(force = false) {
  if (force || !configP)
    configP = papi
      .config()
      .then((c) => {
        proj.config = c;
      })
      .catch(() => {});
  return configP;
}

export async function saveConfig(patch: Partial<Config>) {
  if (!proj.config) await loadConfig();
  const next = { ...(proj.config as Config), ...patch };
  proj.config = next;
  await papi.setConfig($state.snapshot(next) as Config).catch((e) => toast(String(e), "error"));
}

export async function refresh(withLinks = false) {
  const root = proj.config?.root;
  if (!root) return;
  proj.loading = true;
  try {
    proj.list = await papi.scan(root);
    proj.loaded = true;
  } catch (e) {
    toast(String(e), "error");
  } finally {
    proj.loading = false;
  }
  const slugs = proj.list.map((p) => p.slug).filter(Boolean) as string[];
  // Links: last known straight away, fresh from GitHub in the background.
  papi.links(slugs, false).then((l) => (proj.links = l)).catch(() => {});
  if (withLinks) papi.links(slugs, true).then((l) => (proj.links = l)).catch(() => {});
  papi.serving().then((s) => (proj.serving = s)).catch(() => {});
}

export async function refreshAuth() {
  proj.auth = await papi.auth().catch(() => ({ ghFound: false, signedIn: false, user: null, accounts: [] }));
}

export function loadEditors() {
  if (!proj.editors.length) papi.editors().then((e) => (proj.editors = e)).catch(() => {});
}

// ------------------------------------------------------------ GitHub accounts

let watchingLogin: ReturnType<typeof setInterval> | undefined;

/** Sign in (or add another account) in the terminal: the one-time code shows there and the browser opens. */
export function signIn() {
  newTerminal({
    shell: "cmd",
    cwd: proj.config?.root || undefined,
    title: "GitHub sign-in",
    command: "gh auth login --hostname github.com --git-protocol https --web --skip-ssh-key && gh auth setup-git --hostname github.com",
  });
  const before = JSON.stringify(proj.auth?.accounts ?? []);
  clearInterval(watchingLogin);
  let tries = 0;
  watchingLogin = setInterval(async () => {
    tries++;
    await refreshAuth();
    if (JSON.stringify(proj.auth?.accounts ?? []) !== before || tries > 100) {
      clearInterval(watchingLogin);
      if (proj.auth?.user) {
        toast(`Signed in as ${proj.auth.user}`);
        refresh(true);
      }
    }
  }, 3000);
}

export async function switchAccount(user: string) {
  try {
    proj.auth = await papi.switchTo(user);
    toast(`Now using ${user}`);
    refresh(true);
  } catch (e) {
    toast(String(e), "error");
  }
}

export async function signOut(user: string) {
  try {
    proj.auth = await papi.logout(user);
    toast(`Signed out of ${user}`);
  } catch (e) {
    toast(String(e), "error");
  }
}

// ------------------------------------------------------------ Update Local GitHub

export async function startSync() {
  if (proj.sync?.running) return;
  proj.sync = { running: true, phase: "Starting", done: 0, total: 0, results: [], summary: "", warning: null, error: null };
  try {
    await papi.sync((e) => {
      const s = proj.sync;
      if (!s) return;
      if (e.kind === "phase") s.phase = e.text;
      else if (e.kind === "progress") {
        s.done = e.done;
        s.total = e.total;
      } else if (e.kind === "result") s.results.push(e.result);
      else {
        s.running = false;
        s.summary = e.summary;
        s.warning = e.warning;
        s.error = e.error;
        refresh();
      }
    });
  } catch (e) {
    proj.sync = { ...proj.sync!, running: false, error: String(e) };
  }
}

export function cancelSync() {
  papi.cancelSync().catch(() => {});
}

/** Check one project again (or pull it) and update its line in the last results. */
export async function retry(name: string) {
  try {
    const r = await papi.retry(name);
    if (proj.sync) {
      const i = proj.sync.results.findIndex((x) => x.name === name);
      if (i >= 0) proj.sync.results[i] = r;
    }
    const msg: Record<string, string> = {
      Updated: `${name} is up to date with GitHub now`,
      Cloned: `Downloaded ${name}`,
      Current: `${name} was already up to date`,
      Skipped: `${name} was already up to date`,
      Paused: `${name}: ${r.detail}`,
      Error: `${name}: ${r.detail}`,
    };
    toast(msg[r.state], r.state === "Error" || r.state === "Paused" ? "error" : undefined);
    refresh();
    return r;
  } catch (e) {
    toast(String(e), "error");
  }
}

export async function fixFile(project: string, file: string, action: "move" | "delete" | "restore") {
  try {
    await papi.fix(project, file, action);
    const r = proj.sync?.results.find((x) => x.name === project);
    if (r?.info?.files) r.info.files = r.info.files.filter((f) => f.path !== file);
    if (r && r.info && !r.info.files?.length) retry(project);
  } catch (e) {
    toast(String(e), "error");
  }
}

// ------------------------------------------------------------ Play

export type Target = "local" | "homepage" | "pages" | "release";

export function targetOf(p: Project): Target {
  const t = proj.config?.targets?.[p.name] as Target | undefined;
  const l = p.slug ? proj.links[p.slug] : undefined;
  if (t && (t === "local" || (t === "homepage" && l?.homepage) || (t === "pages" && l?.pages) || (t === "release" && l?.release))) return t;
  // Until you choose, a project with a website opens the website (like Streamline).
  return l?.homepage ? "homepage" : l?.pages ? "pages" : "local";
}

export function setTarget(p: Project, t: Target) {
  saveConfig({ targets: { ...(proj.config?.targets ?? {}), [p.name]: t } });
}

export function isRunning(p: Project) {
  const id = proj.running[norm(p.path)];
  const s = id ? terms.sessions.find((x) => x.id === id) : undefined;
  return (!!s && !s.exited) || proj.serving.some((x) => norm(x).startsWith(norm(p.path)));
}

export async function play(p: Project, target: Target = targetOf(p)) {
  const l = p.slug ? proj.links[p.slug] : undefined;
  if (target !== "local") {
    const url = target === "homepage" ? l?.homepage : target === "pages" ? l?.pages : l?.release;
    if (url) return api.open(url).catch((e) => toast(String(e), "error"));
  }
  try {
    const go = await papi.play(p.path, p.name);
    switch (go.how) {
      case "terminal": {
        const s = newTerminal({ shell: "cmd", cwd: go.cwd, title: go.title, command: `"${go.file}"` });
        proj.running[norm(p.path)] = s.id;
        break;
      }
      case "open":
        await api.open(go.path);
        break;
      case "url":
        await api.open(go.url);
        proj.serving = await papi.serving();
        break;
      case "extension":
        await api.open(go.dir);
        toast('In Chrome, open chrome://extensions, turn on Developer mode, then "Load unpacked" and pick this folder.', "info");
        break;
      default:
        toast(go.reason, "error");
    }
  } catch (e) {
    toast(String(e), "error");
  }
}

export async function stop(p: Project) {
  const id = proj.running[norm(p.path)];
  const i = terms.sessions.findIndex((x) => x.id === id);
  if (i >= 0) closeSession(i);
  delete proj.running[norm(p.path)];
  if (await papi.stopServing(p.path).catch(() => false)) proj.serving = await papi.serving();
  if (p.play.stopFile) newTerminal({ shell: "cmd", cwd: p.path, title: `Stop ${p.name}`, command: `"${p.play.stopFile}"` });
}

export function setSort(s: typeof proj.sort) {
  proj.sort = s;
  localStorage.setItem("quill.projects.sort", s);
}

export function sorted(): Project[] {
  const q = proj.filter.trim().toLowerCase();
  const list = q ? proj.list.filter((p) => p.name.toLowerCase().includes(q)) : [...proj.list];
  const weight = (p: Project) => (p.changed ? 3 : 0) + (p.ahead ? 2 : 0) + (p.behind ? 1 : 0);
  if (proj.sort === "name") list.sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true }));
  else if (proj.sort === "status") list.sort((a, b) => weight(b) - weight(a) || b.edited - a.edited);
  else list.sort((a, b) => b.edited - a.edited);
  return list;
}
