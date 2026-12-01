import {
  ClipboardCopy, ClipboardPaste, Copy, ExternalLink, FilePlus2, FolderOpen, FolderPlus, Info, LayoutGrid,
  List, Pencil, Pin, PinOff, RefreshCw, Scissors, Shield, SquareMousePointer, SquareTerminal, Trash2,
  ArrowDownUp, AppWindow, Columns2, EyeOff, Rows3, Palette, RotateCcw, FolderGit2, Upload, FileText, NotebookPen, FileType, Sheet, Presentation,
} from "@lucide/svelte";
import { api, appIconUrl, isWindows, nextId, type Entry, type Policy } from "./api";
import { executableExts, previewKind } from "./filetypes";
import { basename, count, dirname, driveOf, join } from "./fmt";
import {
  activeTab, app, closeEditor, conflictDialog, confirmDialog, editor, entryKey, entryPath, FORYOU, jobs, nav,
  BIN, groupFor, openEditor, openTab, promptDialog, pushUndo, RECENT, refreshAll, rememberView, saveSettings, settings, toast, ui, undo,
  viewFor, type MenuItem, type Tab,
} from "./store.svelte";
import { pluginMenuItems } from "./plugins.svelte";
import { newTerminal } from "./term/terms.svelte";
import { GROUPS, VIEWS, type GroupBy, type ViewMode } from "./views";
import { moveLook } from "./looks.svelte";
import { isProjectsRoot, proj } from "./projects/store.svelte";
import { addSection, isPinned, pin, pinTargets, togglePinned, unpin } from "./sidebar.svelte";

// ---------------------------------------------------------------- opening

export async function openEntry(tab: Tab, e: Entry, inNewTab = false) {
  if (tab.path === BIN) {
    toast("Restore it first to open it (right-click → Restore).");
    return;
  }
  const path = entryPath(tab, e);
  if (e.d) {
    if (inNewTab) openTab(path, false);
    else tab.navigate(path);
    return;
  }
  api.track(path, false);
  try {
    await api.open(path);
  } catch (err) {
    toast(String(err), "error");
  }
}

export function openSelection(tab: Tab) {
  const sel = tab.selectedEntries();
  if (!sel.length) return;
  const folders = sel.filter((e) => e.d);
  if (sel.length === 1 || (folders.length === 1 && sel.length === 1)) return openEntry(tab, sel[0]);
  // Several items: files open, folders go to new tabs.
  for (const e of sel) openEntry(tab, e, e.d);
}

export function goUp(tab: Tab) {
  if (tab.search) return tab.exitSearch();
  if (tab.virtual) return;
  const parent = dirname(tab.path);
  if (parent) {
    const from = basename(tab.path);
    tab.navigate(parent, { track: false }).then(() => tab.select([from], from));
  }
}

// ---------------------------------------------------------------- clipboard

export async function copySelection(tab: Tab, cut: boolean) {
  const paths = tab.selectedPaths();
  if (!paths.length) return;
  try {
    await api.clipSet(paths, cut);
    ui.clipboardKeys = cut ? new Set(paths) : new Set();
    ui.clipboardCut = cut;
    toast(`${cut ? "Cut" : "Copied"} ${count(paths.length, "item")}`);
  } catch (e) {
    toast(String(e), "error");
  }
}

export async function paste(tab: Tab, dest = tab.path) {
  try {
    const clip = await api.clipGet();
    if (!clip.paths.length) {
      toast("There's nothing to paste");
      return;
    }
    const ok = await transfer(clip.paths, dest, clip.cut ? "move" : "copy");
    if (ok && clip.cut) {
      await api.clipClear();
      ui.clipboardKeys = new Set();
    }
  } catch (e) {
    toast(String(e), "error");
  }
}

export async function copyAsPath(tab: Tab) {
  const paths = tab.selectedPaths();
  const text = (paths.length ? paths : [tab.path]).map((p) => (p.includes(" ") ? `"${p}"` : p)).join("\r\n");
  await navigator.clipboard.writeText(text);
  toast(paths.length > 1 ? `Copied ${paths.length} paths` : "Copied path");
}

// ---------------------------------------------------------------- transfer

/** Explorer's rule: same drive moves, different drive copies. */
export function defaultDropMode(sources: string[], dest: string): "copy" | "move" {
  return sources.every((s) => driveOf(s) === driveOf(dest)) ? "move" : "copy";
}

export async function transfer(sources: string[], dest: string, mode: "copy" | "move"): Promise<boolean> {
  if (!sources.length) return false;
  let policy: Policy = "keepBoth";
  try {
    const conflicts = await api.conflicts(sources, dest);
    if (conflicts.length) {
      const choice = await conflictDialog(conflicts, mode);
      if (!choice) return false;
      policy = choice;
    }
  } catch (e) {
    toast(String(e), "error");
    return false;
  }
  const id = nextId();
  const verb = mode === "copy" ? "Copying" : "Moving";
  const job = { id, label: `${verb} ${count(sources.length, "item")} to ${basename(dest)}`, done: 0, total: 0, current: "", phase: "scan" };
  jobs.push(job);
  const live = jobs.find((j) => j.id === id)!;
  try {
    const res = await api.transfer(id, sources, dest, mode, policy, (p) => {
      live.done = p.doneBytes;
      live.total = p.totalBytes;
      live.current = p.current;
      live.phase = p.phase;
    });
    const moved = res.done;
    if (moved.length) {
      if (mode === "copy") {
        pushUndo("copy", async () => api.delete(moved.map(([, to]) => to), false));
      } else {
        pushUndo("move", async () => {
          const byParent = new Map<string, string[]>();
          for (const [from, to] of moved) {
            const parent = dirname(from)!;
            byParent.set(parent, [...(byParent.get(parent) ?? []), to]);
          }
          for (const [parent, items] of byParent) {
            await api.transfer(nextId(), items, parent, "move", "keepBoth", () => {});
          }
        });
      }
    }
    if (res.errors.length) {
      toast(res.errors.slice(0, 3).join("\n") + (res.errors.length > 3 ? `\n…and ${res.errors.length - 3} more` : ""), "error");
    } else if (res.cancelled) {
      toast(`${mode === "copy" ? "Copy" : "Move"} cancelled`);
    } else if (moved.length) {
      const what = moved.length === 1 ? `"${basename(moved[0][1])}"` : count(moved.length, "item");
      toast(`${mode === "copy" ? "Copied" : "Moved"} ${what} to ${basename(dest)}`, "success", {
        label: "Undo",
        run: () => undo(),
      });
    }
    // Select what arrived if we're looking at the destination.
    const tab = activeTab();
    await tab.load(true);
    if (tab.path === dest && moved.length) {
      const names = moved.map(([, to]) => basename(to));
      tab.select(names, names[0]);
    }
    for (const t of app.tabs) if (t !== tab) t.load(true);
    return !res.errors.length && !res.cancelled;
  } catch (e) {
    toast(String(e), "error");
    return false;
  } finally {
    const i = jobs.findIndex((j) => j.id === id);
    if (i >= 0) jobs.splice(i, 1);
  }
}

// ---------------------------------------------------------------- delete

/** Recycle Bin: put items back where they came from. */
export async function binRestore(tab: Tab, entries: Entry[]) {
  const keys = entries.map((e) => e.r).filter(Boolean) as string[];
  if (!keys.length) return;
  try {
    const n = await api.binRestore(keys);
    toast(n === 1 ? `Restored ${entries[0].n}` : `Restored ${n} items`);
  } catch (err) {
    toast(String(err), "error");
  }
  tab.load(true);
}

/** Recycle Bin: delete for good (all of it when entries is null). */
export async function binPurge(tab: Tab, entries: Entry[] | null) {
  const what = entries === null ? "Everything in the Recycle Bin" : entries.length === 1 ? `"${entries[0].n}"` : count(entries.length, "item");
  const ok = await confirmDialog(
    entries === null ? "Empty the Recycle Bin?" : "Delete permanently?",
    `${what} will be deleted for good. This can't be undone.`,
    entries === null ? "Empty Recycle Bin" : "Delete permanently",
    true,
  );
  if (!ok) return;
  try {
    const n = await api.binPurge(entries === null ? null : (entries.map((e) => e.r).filter(Boolean) as string[]));
    toast(n === 1 ? "Deleted 1 item for good" : `Deleted ${n} items for good`);
  } catch (err) {
    toast(String(err), "error");
  }
  tab.load(true);
}

export async function deleteSelection(tab: Tab, permanent = false) {
  if (tab.path === BIN) {
    const sel = tab.selectedEntries();
    if (sel.length) binPurge(tab, sel);
    return;
  }
  const paths = tab.selectedPaths();
  if (!paths.length) return;
  const what = paths.length === 1 ? `"${basename(paths[0])}"` : count(paths.length, "item");
  if (permanent) {
    const ok = await confirmDialog(
      "Delete permanently?",
      `${what} will be deleted for good. This can't be undone.`,
      "Delete permanently",
      true,
    );
    if (!ok) return;
  } else if (settings.confirmDelete) {
    const ok = await confirmDialog("Move to Recycle Bin?", `${what} will be moved to the Recycle Bin.`, "Move to Recycle Bin");
    if (!ok) return;
  }
  // Pick a neighbour to focus afterwards so the keyboard flow continues.
  const vis = tab.visible;
  const lastIndex = Math.max(...tab.selectedEntries().map((e) => vis.indexOf(e)));
  const next = vis.slice(lastIndex + 1).find((e) => !tab.selected.has(entryKey(e))) ??
    vis.slice(0, lastIndex).reverse().find((e) => !tab.selected.has(entryKey(e)));
  try {
    await api.delete(paths, permanent);
    if (!permanent && isWindows) {
      pushUndo("delete", async () => {
        await api.restore(paths);
      });
    }
    toast(
      permanent ? `Deleted ${what}` : `Moved ${what} to the Recycle Bin`,
      "success",
      !permanent && isWindows ? { label: "Undo", run: () => undo() } : undefined,
    );
  } catch (e) {
    toast(String(e), "error");
  }
  if (tab.search) {
    const gone = new Set(paths);
    tab.entries = tab.entries.filter((e) => !gone.has(entryPath(tab, e)));
  } else {
    await tab.load(true);
  }
  if (next) tab.select([entryKey(next)], entryKey(next));
  else tab.select([]);
}

// ---------------------------------------------------------------- rename / create

export function startRename(tab: Tab) {
  const sel = tab.selectedEntries();
  if (sel.length > 1) {
    ui.bulkRename = tab.selectedPaths();
    return;
  }
  const e = tab.focusedEntry() ?? sel[0];
  if (e) tab.renaming = entryKey(e);
}

export async function commitRename(tab: Tab, e: Entry, name: string) {
  // Enter commits, then the input's blur fires too: only the first counts.
  if (tab.renaming !== entryKey(e)) return;
  tab.renaming = null;
  const clean = name.trim();
  if (!clean || clean === e.n) return;
  const path = entryPath(tab, e);
  try {
    const newPath = await api.rename(path, clean);
    moveLook(path, newPath);
    pushUndo("rename", async () => {
      await api.rename(newPath, e.n);
    });
    if (tab.search) {
      tab.entries = tab.entries.map((x) => (x === e ? { ...x, n: clean } : x));
      tab.select([entryKey({ ...e, n: clean })]);
    } else {
      await tab.load(true);
      tab.select([clean], clean);
    }
  } catch (err) {
    toast(String(err), "error");
  }
}

const newIcons: Record<string, typeof FolderPlus> = {
  folder: FolderPlus, txt: FileText, md: NotebookPen, docx: FileType, xlsx: Sheet, pptx: Presentation,
};

/** The New menu (the + button and right-click → New). */
export function newItems(tab: Tab): MenuItem[] {
  return [
    ...NEW_KINDS.flatMap((k, i): MenuItem[] => [
      ...(i === 1 ? ["-" as const] : []),
      { label: k.label, icon: newIcons[k.id], shortcut: k.id === "folder" ? "Ctrl+Shift+N" : undefined, run: () => createItem(tab, k.id) },
    ]),
  ];
}

/** New-item kinds offered by the + button and the right-click menu. */
export const NEW_KINDS = [
  { id: "folder", label: "Folder", name: "New folder" },
  { id: "txt", label: "Text document", name: "New text document.txt" },
  { id: "md", label: "Markdown document", name: "New document.md" },
  { id: "docx", label: "Word document", name: "New Microsoft Word Document.docx" },
  { id: "xlsx", label: "Excel workbook", name: "New Microsoft Excel Worksheet.xlsx" },
  { id: "pptx", label: "PowerPoint presentation", name: "New Microsoft PowerPoint Presentation.pptx" },
] as const;
export type NewKind = (typeof NEW_KINDS)[number]["id"];

export async function createItem(tab: Tab, folder: boolean | NewKind) {
  if (tab.search) tab.exitSearch();
  if (tab.virtual) {
    toast("Open a folder first, then make something new there.");
    return;
  }
  const kind: NewKind = folder === true ? "folder" : folder === false ? "txt" : folder;
  const spec = NEW_KINDS.find((k) => k.id === kind)!;
  folder = kind === "folder";
  try {
    // Office files start empty (0 bytes), the way Explorer makes them; Word,
    // Excel and PowerPoint open those as new documents.
    const path = await api.create(tab.path, spec.name, folder);
    pushUndo(folder ? "new folder" : "new file", async () => api.delete([path], false));
    await tab.load(true);
    const name = basename(path);
    tab.select([name], name);
    tab.renaming = name;
  } catch (e) {
    toast(String(e), "error");
  }
}

// ---------------------------------------------------------------- misc

export function togglePin(path: string, dir = true) {
  togglePinned(path, dir);
}

/** "Pin to sidebar", with a choice of group once you have more than one. */
function pinItems(items: { path: string; dir: boolean }[]): MenuItem {
  const all = items.every((i) => isPinned(i.path));
  if (all) return { label: "Unpin from sidebar", icon: PinOff, run: () => items.forEach((i) => unpin(i.path)) };
  const targets = pinTargets().filter((t) => t.title);
  if (targets.length <= 1) return { label: "Pin to sidebar", icon: Pin, run: () => pin(items, targets[0]?.id) };
  return {
    label: "Pin to sidebar",
    icon: Pin,
    submenu: [
      ...targets.map((t) => ({ label: t.title, run: () => pin(items, t.id) })),
      "-",
      {
        label: "New group…",
        icon: FolderPlus,
        run: async () => {
          const name = await promptDialog("New group", "Name", "", "Create");
          if (name !== null) pin(items, addSection(name));
        },
      },
    ],
  };
}

export function selectAll(tab: Tab) {
  tab.select(tab.visible.map(entryKey), tab.focus ?? undefined);
}

export function invertSelection(tab: Tab) {
  tab.select(tab.visible.map(entryKey).filter((k) => !tab.selected.has(k)));
}

function folderFor(tab: Tab, e?: Entry) {
  return e ? (e.d ? entryPath(tab, e) : e.p ?? tab.path) : tab.virtual ? "" : tab.path;
}

/** Quill's own terminal, opened right in that folder. */
export function terminalHere(tab: Tab, e?: Entry) {
  newTerminal({ cwd: folderFor(tab, e) || undefined });
}

/** A separate Windows Terminal / PowerShell window. */
export async function externalTerminal(tab: Tab, e?: Entry) {
  try {
    await api.terminal(folderFor(tab, e) || tab.path);
  } catch (err) {
    toast(String(err), "error");
  }
}

export async function nativeMenu(paths: string[], extended = false) {
  try {
    await api.nativeMenu(paths, extended);
    setTimeout(refreshAll, 400);
  } catch (e) {
    toast(String(e), "error");
  }
}

/** Change the view of the folder you're in (remembered for that folder). */
export function setView(v: ViewMode) {
  rememberView(activeTab().path, { view: v });
}

export function setGroup(g: GroupBy) {
  rememberView(activeTab().path, { group: g });
}

/** Step through the views, like Ctrl + mouse wheel in Explorer. */
export function stepView(delta: number) {
  const cur = VIEWS.findIndex((v) => v.id === viewFor(activeTab().path));
  const next = Math.max(0, Math.min(VIEWS.length - 1, cur + delta));
  if (next !== cur) setView(VIEWS[next].id);
}

export function setSort(key: typeof settings.sort) {
  if (settings.sort === key) settings.desc = !settings.desc;
  else {
    settings.sort = key;
    settings.desc = key === "modified" || key === "created" || key === "size";
  }
  saveSettings();
  for (const t of app.tabs) t.load(true);
}

export function toggleHidden() {
  settings.showHidden = !settings.showHidden;
  saveSettings();
  for (const t of app.tabs) t.load(true);
  toast(settings.showHidden ? "Showing hidden items" : "Hiding hidden items");
}

export async function togglePreview() {
  if (ui.terminalOpen && ui.rightView === "terminal") {
    ui.rightView = "preview";
    if (!settings.preview) {
      settings.preview = true;
      saveSettings();
    }
    return;
  }
  if (settings.preview && editor.path && !(await closeEditor())) return;
  settings.preview = !settings.preview;
  saveSettings();
}

// ---------------------------------------------------------------- menus

async function openWithItems(tab: Tab, paths: string[]): Promise<MenuItem[]> {
  const items: MenuItem[] = [];
  try {
    const handlers = await api.openWithList(paths[0]);
    for (const h of handlers) {
      items.push({
        label: h.name,
        iconUrl: appIconUrl(h.icon ?? "", 32, h.exe),
        icon: AppWindow, // shown if the real icon can't be found
        run: () => api.openWithInvoke(h.id, paths).catch((e) => toast(String(e), "error")),
      });
    }
  } catch {
    /* fall through to the chooser */
  }
  if (items.length) items.push("-");
  items.push({
    label: "Choose another app…",
    run: () => api.openWithDialog(paths[0]).catch((e) => toast(String(e), "error")),
  });
  void tab;
  return items;
}

function sortItems(): MenuItem[] {
  const keys: [typeof settings.sort, string][] = [
    ["name", "Name"],
    ["modified", "Date modified"],
    ["created", "Date created"],
    ["type", "Type"],
    ["size", "Size"],
  ];
  return [
    ...keys.map(([k, label]) => ({ label, checked: settings.sort === k, run: () => setSort(k) })),
    "-",
    {
      label: "Folders first",
      checked: settings.foldersFirst,
      run: () => {
        settings.foldersFirst = !settings.foldersFirst;
        saveSettings();
        refreshAll();
      },
    },
  ];
}

/** Menu for selected items. */
export function itemMenu(tab: Tab, e: Entry): MenuItem[] {
  if (tab.path === BIN) {
    const chosen = tab.selectedEntries();
    return [
      { label: "Restore", icon: RotateCcw, run: () => binRestore(tab, chosen) },
      { label: "Delete permanently", icon: Trash2, danger: true, shortcut: "Delete", run: () => binPurge(tab, chosen) },
      "-",
      { label: "Show where it was", icon: FolderOpen, disabled: !e.p, run: () => openTab(e.p!) },
    ];
  }
  const sel = tab.selectedEntries();
  const paths = tab.selectedPaths();
  const single = sel.length === 1;
  const path = entryPath(tab, e);
  const files = sel.filter((x) => !x.d);
  const items: MenuItem[] = [];

  items.push({ label: "Open", bold: true, icon: FolderOpen, shortcut: "Enter", run: () => openSelection(tab) });
  if (single && e.d) items.push({ label: "Open in new tab", icon: Columns2, run: () => openTab(path) });
  if (files.length && isWindows) {
    items.push({ label: "Open with", icon: AppWindow, submenu: () => openWithItems(tab, files.map((f) => entryPath(tab, f))) });
  }
  if (single && !e.d && executableExts.has(e.n.split(".").pop()?.toLowerCase() ?? "") && isWindows) {
    items.push({ label: "Run as administrator", icon: Shield, run: () => api.runAsAdmin(path).catch((x) => toast(String(x), "error")) });
  }
  if (single && !e.d && previewKind(e.n) === "text") {
    items.push({ label: "Edit", icon: Pencil, run: () => openEditor(path) });
  }
  if (e.p) {
    items.push({
      label: "Open file location",
      icon: ExternalLink,
      run: () => tab.navigate(e.p!).then(() => tab.select([e.n], e.n)),
    });
  }
  items.push("-");
  items.push({ label: "Cut", icon: Scissors, shortcut: "Ctrl+X", run: () => copySelection(tab, true) });
  items.push({ label: "Copy", icon: Copy, shortcut: "Ctrl+C", run: () => copySelection(tab, false) });
  if (single && e.d) items.push({ label: "Paste into folder", icon: ClipboardPaste, run: () => paste(tab, path) });
  items.push({ label: "Copy as path", icon: ClipboardCopy, shortcut: "Ctrl+Shift+C", run: () => copyAsPath(tab) });
  items.push("-");
  items.push({ label: sel.length > 1 ? "Rename all…" : "Rename", icon: Pencil, shortcut: "F2", run: () => startRename(tab) });
  items.push({ label: "Delete", icon: Trash2, shortcut: "Del", danger: true, run: () => deleteSelection(tab) });
  items.push("-");
  items.push(pinItems(sel.map((x) => ({ path: entryPath(tab, x), dir: x.d }))));
  items.push({ label: "Customize icon…", icon: Palette, run: () => (ui.looks = paths) });
  if (proj.config?.root) {
    const root = proj.config.root.toLowerCase().replace(/[\\/]+$/, "");
    const inside = paths[0]?.toLowerCase().startsWith(root + (paths[0].includes("\\") ? "\\" : "/"));
    const project = inside ? proj.config.root + paths[0].slice(root.length).split(/[\\/]/).slice(0, 2).join(paths[0].includes("\\") ? "\\" : "/") : null;
    items.push({ label: "Upload to a GitHub project…", icon: Upload, run: () => (proj.dialog = { kind: "upload", path: project, items: paths }) });
  }
  if (single && e.d) {
    items.push({ label: "Open in terminal", icon: SquareTerminal, run: () => terminalHere(tab, e) });
    if (isWindows) items.push({ label: "Open in Windows Terminal", icon: ExternalLink, run: () => externalTerminal(tab, e) });
  }
  if (tab.path === RECENT || tab.path === FORYOU) {
    items.push({
      label: tab.path === RECENT ? "Remove from Recent" : "Don't recommend",
      icon: EyeOff,
      run: async () => {
        for (const p of paths) await api.forgetItem(p);
        tab.load(true);
      },
    });
  }
  const plugin = pluginMenuItems(tab, sel);
  if (plugin.length) items.push("-", ...plugin);
  items.push("-");
  items.push({ label: "Properties", icon: Info, shortcut: "Alt+Enter", run: () => (ui.properties = paths) });
  if (isWindows) {
    items.push({ label: "More Windows options", icon: SquareMousePointer, shortcut: "Shift+F10", run: () => nativeMenu(paths) });
  }
  return items;
}

/** Menu for empty space in the folder. */
export function backgroundMenu(tab: Tab): MenuItem[] {
  if (tab.path === BIN) {
    return [
      { label: "Restore everything", icon: RotateCcw, disabled: !tab.entries.length, run: () => binRestore(tab, tab.entries) },
      { label: "Empty Recycle Bin", icon: Trash2, danger: true, disabled: !tab.entries.length, run: () => binPurge(tab, null) },
      "-",
      { label: "Refresh", icon: RefreshCw, shortcut: "F5", run: () => tab.load() },
    ];
  }
  if (tab.virtual) {
    return [
      { label: "Refresh", icon: RefreshCw, shortcut: "F5", run: () => tab.load() },
      { label: "Select all", shortcut: "Ctrl+A", run: () => selectAll(tab) },
    ];
  }
  const items: MenuItem[] = [
    {
      label: "View",
      icon: viewFor(tab.path) === "details" ? List : LayoutGrid,
      submenu: [
        ...VIEWS.map((v, i) => ({
          label: v.label,
          checked: viewFor(tab.path) === v.id,
          shortcut: `Ctrl+Shift+${i + 1}`,
          run: () => setView(v.id),
        })),
        "-",
        { label: "Hidden items", checked: settings.showHidden, shortcut: "Ctrl+H", run: toggleHidden },
        { label: "Preview pane", checked: settings.preview, shortcut: "Alt+P", run: togglePreview },
      ],
    },
    { label: "Sort by", icon: ArrowDownUp, submenu: sortItems() },
    {
      label: "Group by",
      icon: Rows3,
      submenu: GROUPS.map((g) => ({ label: g.label, checked: groupFor(tab.path) === g.id, run: () => setGroup(g.id) })),
    },
    { label: "Refresh", icon: RefreshCw, shortcut: "F5", run: () => tab.load() },
    "-",
    { label: "Paste", icon: ClipboardPaste, shortcut: "Ctrl+V", run: () => paste(tab) },
    { label: "Undo", shortcut: "Ctrl+Z", run: () => undo() },
    "-",
    { label: "New", icon: FilePlus2, submenu: newItems(tab) },
    "-",
    { label: "Select all", shortcut: "Ctrl+A", run: () => selectAll(tab) },
    { label: "Open in terminal", icon: SquareTerminal, shortcut: "Ctrl+`", run: () => terminalHere(tab) },
    ...(isWindows ? [{ label: "Open in Windows Terminal", icon: ExternalLink, run: () => externalTerminal(tab) }] : []),
    { label: "Copy folder path", icon: ClipboardCopy, run: () => navigator.clipboard.writeText(tab.path).then(() => toast("Copied path")) },
  ];
  if (isProjectsRoot(tab.path) && proj.filesFor.has(tab.id)) {
    items.push({ label: "Show as Projects", icon: FolderGit2, run: () => (proj.filesFor = new Set([...proj.filesFor].filter((x) => x !== tab.id))) });
  }
  if (!tab.virtual) {
    items.push(pinItems([{ path: tab.path, dir: true }]));
    items.push({ label: "Customize folder icon…", icon: Palette, run: () => (ui.looks = [tab.path]) });
  }
  items.push("-");
  items.push({ label: "Properties", icon: Info, run: () => (ui.properties = [tab.path]) });
  if (isWindows) items.push({ label: "More Windows options", icon: SquareMousePointer, run: () => nativeMenu([tab.path]) });
  return items;
}

export function showMenu(x: number, y: number, items: MenuItem[]) {
  ui.menu = { x, y, items };
}

export { join, nav };
