// Terminal sessions: one per tab in the terminal pane.

import { api, nextId, type Shell } from "../api";
import { basename } from "../fmt";
import { activeTab, settings, sys, toast, ui, type TermPreset } from "../store.svelte";

export type Session = {
  id: number;
  title: string;
  cwd: string;
  shell: string; // requested shell id ("" = default)
  shellId: string; // the shell that actually started
  command: string | null;
  exited: boolean;
  /** bumps to restart the shell */
  run: number;
};

export const terms = $state({
  sessions: [] as Session[],
  active: -1,
  shells: [] as Shell[],
  admin: false,
});

let shellsLoaded: Promise<void> | null = null;
export function loadShells() {
  shellsLoaded ??= Promise.all([api.termShells(), api.isAdmin()])
    .then(([s, admin]) => {
      terms.shells = s;
      terms.admin = admin;
    })
    .catch(() => {});
  return shellsLoaded;
}

/** The folder the terminal should open in: wherever you're looking. */
export function hereFolder(): string {
  const t = activeTab();
  if (!t) return sys.home;
  if (t.search) return t.search.root || sys.home;
  if (t.virtual) return sys.home;
  return t.path;
}

export function activeSession(): Session | undefined {
  return terms.sessions[terms.active];
}

export function showTerminal() {
  ui.terminalOpen = true;
  ui.rightView = "terminal";
}

export function newTerminal(opts: { cwd?: string; command?: string | null; shell?: string; title?: string } = {}) {
  const cwd = opts.cwd || hereFolder();
  const s: Session = {
    id: nextId(),
    title: opts.title || basename(cwd) || cwd,
    cwd,
    shell: opts.shell ?? settings.term.shell,
    shellId: "",
    command: opts.command ?? null,
    exited: false,
    run: 0,
  };
  terms.sessions.push(s);
  terms.active = terms.sessions.length - 1;
  showTerminal();
  return s;
}

/** The terminal button: open the terminal right where you are. */
export function toggleTerminal() {
  const visible = ui.terminalOpen && ui.rightView === "terminal";
  if (visible) {
    ui.terminalOpen = false;
    ui.terminalExpanded = false;
    ui.rightView = "preview";
    return;
  }
  showTerminal();
  if (!terms.sessions.length) newTerminal();
}

export function closeSession(index: number) {
  const s = terms.sessions[index];
  if (!s) return;
  api.termKill(s.id).catch(() => {});
  terms.sessions.splice(index, 1);
  if (terms.active >= terms.sessions.length) terms.active = terms.sessions.length - 1;
  if (!terms.sessions.length) {
    ui.terminalOpen = false;
    ui.terminalExpanded = false;
    ui.rightView = "preview";
  }
}

export async function runPreset(p: TermPreset) {
  const cwd = p.folder || hereFolder();
  if (p.admin) {
    try {
      await api.termAdmin(p.shell || settings.term.shell, cwd, p.command || null);
      toast(`Opening ${p.name} as admin in its own window`, "info");
    } catch (e) {
      toast(String(e), "error");
    }
    return;
  }
  newTerminal({ cwd, command: p.command || null, shell: p.shell, title: p.name });
}

/** Type a "go to this folder" command for the session's shell. */
export function cdCommand(shellId: string, path: string): string {
  switch (shellId) {
    case "pwsh":
    case "powershell":
      return `Set-Location -LiteralPath '${path.replace(/'/g, "''")}'\r`;
    case "cmd":
      return `cd /d "${path}"\r`;
    case "gitbash":
      return `cd '${path.replace(/\\/g, "/").replace(/'/g, "'\\''")}'\r`;
    case "wsl":
      return `cd "$(wslpath '${path.replace(/'/g, "'\\''")}')"\r`;
    default:
      return `cd '${path.replace(/'/g, "'\\''")}'\r`;
  }
}

export function goHere(s: Session) {
  const here = hereFolder();
  api.termWrite(s.id, cdCommand(s.shellId, here)).catch(() => {});
  s.cwd = here;
  s.title = basename(here) || here;
}

export function newPreset(): TermPreset {
  return { id: `p${Date.now()}`, name: "", command: "", shell: "", folder: "", admin: false };
}
