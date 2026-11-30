// Every command lives here once: the keyboard handler and the command
// palette both read from this list.

import {
  copyAsPath, copySelection, createItem, deleteSelection, goUp, invertSelection, paste, selectAll, setGroup, setView,
  startRename, terminalHere, toggleHidden, togglePin, togglePreview,
} from "./actions";
import {
  activeTab, app, closeTab, FORYOU, HOME, openTab, persistTabs, RECENT, reopenClosedTab, settings, sys, ui, undo,
} from "./store.svelte";
import { runPreset, toggleTerminal } from "./term/terms.svelte";
import { GROUPS, VIEWS } from "./views";

export type Command = {
  id: string;
  title: string;
  shortcut?: string;
  /** Normalised combos like "ctrl+shift+n". */
  keys?: string[];
  /** Works even while typing in a text box. */
  global?: boolean;
  /** Only while the file list has focus. */
  files?: boolean;
  run: () => void;
};

/** Your shortcuts on top of the built-in ones (Settings → Keyboard shortcuts). */
export function commands(): Command[] {
  const map = settings.keymap ?? {};
  return builtin().map((c) => {
    const keys = map[c.id];
    if (!keys) return c.shortcut || !c.keys?.length ? c : { ...c, shortcut: comboLabel(c.keys[0]) };
    return { ...c, keys, shortcut: keys[0] ? comboLabel(keys[0]) : undefined };
  });
}

/** Commands with shortcuts that can be changed (not "switch to tab 3"). */
export function bindable(): Command[] {
  return builtin().filter((c) => !/^tab\.\d$/.test(c.id));
}

export function defaultKeys(id: string): string[] {
  return builtin().find((c) => c.id === id)?.keys ?? [];
}

const keyNames: Record<string, string> = {
  arrowleft: "Left", arrowright: "Right", arrowup: "Up", arrowdown: "Down", pageup: "PgUp", pagedown: "PgDn",
  delete: "Del", escape: "Esc", space: "Space", browserback: "Back button", browserforward: "Forward button",
  enter: "Enter", backspace: "Backspace", insert: "Ins", home: "Home", end: "End", tab: "Tab",
};

export function comboLabel(combo: string): string {
  return combo
    .split("+")
    .map((p, i, a) => {
      if (i < a.length - 1) return p[0].toUpperCase() + p.slice(1);
      return keyNames[p] ?? (p.length === 1 ? p.toUpperCase() : p[0].toUpperCase() + p.slice(1));
    })
    .join("+");
}

function builtin(): Command[] {
  const tab = activeTab();
  const cycle = (d: number) => {
    app.active = (app.active + d + app.tabs.length) % app.tabs.length;
    persistTabs();
  };
  return [
    { id: "palette", title: "Show all commands", shortcut: "Ctrl+K", keys: ["ctrl+k", "ctrl+shift+p"], global: true, run: () => (ui.palette = !ui.palette) },
    { id: "tab.new", title: "New tab", shortcut: "Ctrl+T", keys: ["ctrl+t"], global: true, run: () => openTab(HOME) },
    { id: "go.home", title: "Go to the Home page", keys: [], global: true, run: () => tab.navigate(HOME) },
    { id: "go.recent", title: "Show recent files", keys: [], global: true, run: () => tab.navigate(RECENT) },
    { id: "go.foryou", title: "Show recommended", keys: [], global: true, run: () => tab.navigate(FORYOU) },
    { id: "tab.close", title: "Close tab", shortcut: "Ctrl+W", keys: ["ctrl+w", "ctrl+f4"], global: true, run: () => closeTab(app.active) },
    { id: "tab.reopen", title: "Reopen closed tab", shortcut: "Ctrl+Shift+T", keys: ["ctrl+shift+t"], global: true, run: reopenClosedTab },
    { id: "tab.next", title: "Next tab", shortcut: "Ctrl+Tab", keys: ["ctrl+tab", "ctrl+pagedown"], global: true, run: () => cycle(1) },
    { id: "tab.prev", title: "Previous tab", shortcut: "Ctrl+Shift+Tab", keys: ["ctrl+shift+tab", "ctrl+pageup"], global: true, run: () => cycle(-1) },
    { id: "nav.back", title: "Go back", shortcut: "Alt+Left", keys: ["alt+arrowleft", "browserback"], global: true, run: () => tab.goBack() },
    { id: "nav.forward", title: "Go forward", shortcut: "Alt+Right", keys: ["alt+arrowright", "browserforward"], global: true, run: () => tab.goForward() },
    { id: "nav.up", title: "Go up one folder", shortcut: "Alt+Up", keys: ["alt+arrowup"], global: true, run: () => goUp(tab) },
    { id: "nav.home", title: "Go to your user folder", shortcut: "Alt+Home", keys: ["alt+home"], global: true, run: () => tab.navigate(sys.home) },
    { id: "nav.refresh", title: "Refresh", shortcut: "F5", keys: ["f5", "ctrl+r"], global: true, run: () => tab.load() },
    { id: "nav.address", title: "Edit the folder path", shortcut: "Ctrl+L", keys: ["ctrl+l", "alt+d", "f4"], global: true, run: () => ui.focusAddress++ },
    { id: "search", title: "Search", shortcut: "Ctrl+F", keys: ["ctrl+f", "ctrl+e", "f3"], global: true, run: () => ui.focusSearch++ },
    { id: "new.folder", title: "New folder", shortcut: "Ctrl+Shift+N", keys: ["ctrl+shift+n"], run: () => createItem(tab, true) },
    { id: "new.file", title: "New text document", shortcut: "Ctrl+Alt+N", keys: ["ctrl+alt+n"], run: () => createItem(tab, false) },
    { id: "undo", title: "Undo", shortcut: "Ctrl+Z", keys: ["ctrl+z"], run: () => undo() },
    // These act on the file list, so they only fire while it has focus.
    { id: "edit.copy", title: "Copy", keys: ["ctrl+c"], files: true, run: () => copySelection(tab, false) },
    { id: "edit.cut", title: "Cut", keys: ["ctrl+x"], files: true, run: () => copySelection(tab, true) },
    { id: "edit.paste", title: "Paste", keys: ["ctrl+v"], files: true, run: () => paste(tab) },
    { id: "edit.delete", title: "Delete (to the Recycle Bin)", keys: ["delete"], files: true, run: () => deleteSelection(tab) },
    { id: "edit.purge", title: "Delete permanently", keys: ["shift+delete"], files: true, run: () => deleteSelection(tab, true) },
    { id: "edit.rename", title: "Rename", keys: ["f2"], files: true, run: () => startRename(tab) },
    { id: "edit.icon", title: "Customize icon of the selection", keys: [], files: true, run: () => { if (tab.selectedPaths().length) ui.looks = tab.selectedPaths(); } },
    { id: "new.md", title: "New Markdown document", keys: [], run: () => createItem(tab, "md") },
    { id: "new.docx", title: "New Word document", keys: [], run: () => createItem(tab, "docx") },
    { id: "new.xlsx", title: "New Excel workbook", keys: [], run: () => createItem(tab, "xlsx") },
    { id: "new.pptx", title: "New PowerPoint presentation", keys: [], run: () => createItem(tab, "pptx") },
    { id: "select.all", title: "Select all", shortcut: "Ctrl+A", keys: ["ctrl+a"], run: () => selectAll(tab) },
    { id: "select.invert", title: "Invert selection", shortcut: "Ctrl+I", keys: ["ctrl+i"], run: () => invertSelection(tab) },
    { id: "copy.path", title: "Copy as path", shortcut: "Ctrl+Shift+C", keys: ["ctrl+shift+c"], run: () => copyAsPath(tab) },
    { id: "view.hidden", title: "Show or hide hidden items", shortcut: "Ctrl+H", keys: ["ctrl+h"], global: true, run: toggleHidden },
    { id: "view.preview", title: "Show or hide the preview pane", shortcut: "Alt+P", keys: ["alt+p"], global: true, run: togglePreview },
    // Explorer's view shortcuts (shifted digits are listed too, for keyboards that report them)
    ...VIEWS.map((v, i) => ({
      id: `view.${v.id}`,
      title: `${v.label} view`,
      shortcut: `Ctrl+Shift+${i + 1}`,
      keys: [`ctrl+shift+${i + 1}`, `ctrl+shift+${"!@#$%^&*"[i]}`],
      global: true,
      run: () => setView(v.id),
    })),
    ...GROUPS.map((g) => ({ id: `group.${g.id}`, title: g.id === "none" ? "Don't group" : `Group by ${g.label.toLowerCase()}`, run: () => setGroup(g.id) })),
    { id: "props", title: "Properties", shortcut: "Alt+Enter", keys: ["alt+enter"], run: () => (ui.properties = tab.selectedPaths().length ? tab.selectedPaths() : [tab.path]) },
    { id: "terminal", title: "Show or hide the terminal", shortcut: "Ctrl+`", keys: ["ctrl+`"], global: true, run: toggleTerminal },
    { id: "terminal.new", title: "New terminal here", shortcut: "Ctrl+Shift+`", keys: ["ctrl+shift+`", "ctrl+shift+~"], global: true, run: () => terminalHere(tab) },
    ...settings.termPresets.map((p) => ({ id: `preset.${p.id}`, title: `Run preset: ${p.name || p.command}`, run: () => runPreset(p) })),
    { id: "pin", title: "Pin or unpin this folder", shortcut: "Ctrl+D", keys: ["ctrl+d"], global: true, run: () => togglePin(tab.path) },
    { id: "settings", title: "Settings", shortcut: "Ctrl+,", keys: ["ctrl+,"], global: true, run: () => (ui.settings = true) },
    ...app.tabs.slice(0, 9).map((t, i) => ({
      id: `tab.${i + 1}`,
      title: `Switch to tab ${i + 1}: ${t.title}`,
      shortcut: `Ctrl+${i + 1}`,
      keys: [`ctrl+${i + 1}`],
      global: true,
      run: () => {
        app.active = i;
        persistTabs();
      },
    })),
  ];
}

export function comboOf(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("ctrl");
  if (e.altKey) parts.push("alt");
  if (e.shiftKey) parts.push("shift");
  parts.push(e.key === " " ? "space" : e.key.toLowerCase());
  return parts.join("+");
}
