// Plugins live in %APPDATA%\io.github.frenchbear1.quill\plugins\<folder>\
// with a manifest.json. Manifests are read at startup (cheap); a plugin's
// code is only downloaded and run the first time one of its commands is used.

import { invoke } from "@tauri-apps/api/core";
import { Puzzle } from "@lucide/svelte";
import { api, proto, type Entry } from "./api";
import { extOf } from "./fmt";
import { activeTab, entryPath, openTab, toast, type MenuItem, type Tab } from "./store.svelte";

export type PluginCommand = {
  id: string;
  title: string;
  /** Show in the item context menu. */
  contextMenu?: { when?: "file" | "folder" | "any"; extensions?: string[]; multiple?: boolean };
};

export type Manifest = {
  id: string;
  name: string;
  version?: string;
  description?: string;
  main: string;
  commands: PluginCommand[];
  folder: string;
};

export const plugins = $state({ list: [] as Manifest[], dir: "" });

const loaded = new Map<string, any>();

export async function loadPluginManifests() {
  try {
    plugins.dir = await api.pluginsDir();
    const raw = await api.listPlugins();
    plugins.list = raw
      .filter((m) => m && typeof m.id === "string" && typeof m.main === "string" && Array.isArray(m.commands))
      .map((m) => m as Manifest);
  } catch {
    plugins.list = [];
  }
}

/** What plugins can use. Kept small and stable. */
function pluginApi(tab: Tab) {
  return {
    version: 1,
    invoke,
    currentFolder: () => tab.path,
    selection: () => tab.selectedPaths(),
    navigate: (path: string) => tab.navigate(path),
    openTab: (path: string) => openTab(path),
    refresh: () => tab.load(true),
    toast: (text: string, kind: "info" | "error" | "success" = "info") => toast(text, kind),
    readText: (path: string) => api.readText(path, 2 * 1024 * 1024).then((r) => r.text),
    writeText: (path: string, text: string) => api.writeText(path, text),
    open: (path: string) => api.open(path),
  };
}

async function moduleFor(m: Manifest) {
  if (loaded.has(m.id)) return loaded.get(m.id);
  const url = proto(`/plugin/${encodeURIComponent(m.folder)}/${m.main}`);
  const mod = await import(/* @vite-ignore */ url);
  loaded.set(m.id, mod);
  return mod;
}

export async function runPluginCommand(m: Manifest, cmd: PluginCommand, tab = activeTab()) {
  try {
    const mod = await moduleFor(m);
    const fn = mod.commands?.[cmd.id] ?? mod.default?.commands?.[cmd.id];
    if (typeof fn !== "function") throw new Error(`${m.name} doesn't define "${cmd.id}"`);
    await fn(pluginApi(tab));
  } catch (e) {
    toast(`${m.name}: ${e instanceof Error ? e.message : e}`, "error");
  }
}

function matches(cmd: PluginCommand, sel: Entry[]): boolean {
  const cm = cmd.contextMenu;
  if (!cm || !sel.length) return false;
  if (sel.length > 1 && cm.multiple === false) return false;
  const when = cm.when ?? "any";
  return sel.every((e) => {
    if (when === "file" && e.d) return false;
    if (when === "folder" && !e.d) return false;
    if (cm.extensions?.length && !e.d) {
      return cm.extensions.map((x) => x.replace(/^\./, "").toLowerCase()).includes(extOf(e.n));
    }
    return true;
  });
}

export function pluginMenuItems(tab: Tab, sel: Entry[]): MenuItem[] {
  const items: MenuItem[] = [];
  for (const m of plugins.list) {
    for (const cmd of m.commands) {
      if (matches(cmd, sel)) items.push({ label: cmd.title, icon: Puzzle, run: () => runPluginCommand(m, cmd, tab) });
    }
  }
  return items;
}

export function pluginPaletteItems() {
  return plugins.list.flatMap((m) =>
    m.commands.map((cmd) => ({ id: `plugin:${m.id}:${cmd.id}`, title: `${m.name}: ${cmd.title}`, run: () => runPluginCommand(m, cmd) })),
  );
}

export { entryPath };
