<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "./lib/api";
  import {
    activeTab, app, dialogs, editor, HOME, nav, openTab, refreshDrives, savedTabs, settings, settleEditor, sys, ui,
  } from "./lib/store.svelte";
  import { applyTheme } from "./lib/theme";
  import { comboOf, commands } from "./lib/commands";
  import { defaultDropMode, transfer } from "./lib/actions";
  import { loadPluginManifests } from "./lib/plugins.svelte";
  import TitleBar from "./lib/components/TitleBar.svelte";
  import Toolbar from "./lib/components/Toolbar.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import FileView from "./lib/components/FileView.svelte";
  import RightPane from "./lib/components/RightPane.svelte";
  import PresetDialog from "./lib/components/PresetDialog.svelte";
  import { terms } from "./lib/term/terms.svelte";
  import StatusBar from "./lib/components/StatusBar.svelte";
  import ContextMenu from "./lib/components/ContextMenu.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import Dialogs from "./lib/components/Dialogs.svelte";
  import Palette from "./lib/components/Palette.svelte";
  import Settings from "./lib/components/Settings.svelte";
  import BulkRename from "./lib/components/BulkRename.svelte";
  import Properties from "./lib/components/Properties.svelte";
  import LookDialog from "./lib/components/LookDialog.svelte";
  import Home from "./lib/components/Home.svelte";
  import ContentResults from "./lib/components/ContentResults.svelte";
  import ProjectsView from "./lib/components/ProjectsView.svelte";
  import ProjectDialogs from "./lib/components/ProjectDialogs.svelte";
  import { isProjectsRoot, loadConfig as loadProjects, proj } from "./lib/projects/store.svelte";

  let ready = $state(false);
  const tab = $derived(app.tabs[app.active]);

  onMount(() => {
    const cleanups: (() => void)[] = [];

    (async () => {
      try {
        Object.assign(sys, await api.sysInfo());
      } catch {
        /* running in a plain browser */
      }
      applyTheme();
      const [places] = await Promise.all([api.places().catch(() => []), refreshDrives()]);
      nav.places = places;
      loadProjects();
      const launched = await api.launchPaths().catch(() => [] as string[]);
      const saved = settings.restoreTabs ? savedTabs() : null;
      if (saved) {
        for (const p of saved.paths) openTab(p, false);
        app.active = Math.min(saved.active, app.tabs.length - 1);
      } else if (!launched.length) {
        openTab(HOME);
      }
      for (const p of launched) await openLaunched(p);
      api.learningSettings(!settings.learn, settings.recentScope).catch(() => {});
      // Start (or resume) the search index in the background.
      api
        .indexConfigure(settings.contentSearch, settings.searchFolders)
        .then((roots) => (ui.index.roots = roots))
        .catch(() => {});
      ready = true;
      // Not requestAnimationFrame: it doesn't fire while the window is hidden.
      setTimeout(() => {
        api.showWindow().catch(() => {});
        document.querySelector<HTMLElement>(".files")?.focus();
      }, 16);
      loadPluginManifests();
    })();

    // Quill is the default file manager and you opened another folder.
    listen<{ paths: string[] }>("open-paths", async (e) => {
      if (!e.payload.paths.length) openTab(HOME);
      for (const p of e.payload.paths) await openLaunched(p);
    }).then((un) => cleanups.push(un));

    listen<typeof ui.index>("index-status", (e) => {
      ui.index = e.payload;
    }).then((un) => cleanups.push(un));

    listen<{ view: number }>("fs-changed", (e) => {
      const t = app.tabs.find((x) => x.id === e.payload.view);
      t?.load(true);
    }).then((un) => cleanups.push(un));

    // Files dropped in from Explorer or the desktop.
    getCurrentWebview()
      .onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "over" || p.type === "enter") {
          const pos = "position" in p ? p.position : null;
          if (!pos) return;
          const el = document
            .elementFromPoint(pos.x / devicePixelRatio, pos.y / devicePixelRatio)
            ?.closest<HTMLElement>("[data-drop-path]");
          document.querySelectorAll(".drop-over").forEach((n) => n !== el && n.classList.remove("drop-over"));
          el?.classList.add("drop-over");
        } else if (p.type === "leave") {
          document.querySelectorAll(".drop-over").forEach((n) => n.classList.remove("drop-over"));
        } else if (p.type === "drop") {
          const el = document
            .elementFromPoint(p.position.x / devicePixelRatio, p.position.y / devicePixelRatio)
            ?.closest<HTMLElement>("[data-drop-path]");
          document.querySelectorAll(".drop-over").forEach((n) => n.classList.remove("drop-over"));
          const dest = el?.dataset.dropPath ?? activeTab().path;
          if (p.paths.length) transfer(p.paths, dest, defaultDropMode(p.paths, dest));
        }
      })
      .then((un) => cleanups.push(un));

    // Don't lose unsaved edits when the window closes.
    getCurrentWindow()
      .onCloseRequested(async (event) => {
        if (!editor.dirty) return;
        event.preventDefault();
        if (await settleEditor()) {
          editor.dirty = false;
          getCurrentWindow().destroy();
        }
      })
      .then((un) => cleanups.push(un));

    const onFocus = () => refreshDrives();
    window.addEventListener("focus", onFocus);
    cleanups.push(() => window.removeEventListener("focus", onFocus));

    return () => cleanups.forEach((f) => f());
  });

  /** Open a folder (new tab) or a file (its folder, with it selected). */
  async function openLaunched(path: string) {
    const info = await api.stat(path).catch(() => null);
    if (!info?.exists) return;
    if (info.isDir) {
      // Already open? Switch to that tab instead of adding another.
      const same = (p: string) => p.toLowerCase().replace(/[\\/]+$/, "") === info.path.toLowerCase().replace(/[\\/]+$/, "");
      const i = app.tabs.findIndex((t) => same(t.path));
      if (i >= 0) {
        app.active = i;
        return;
      }
      openTab(info.path);
      return;
    }
    const parent = info.path.replace(/[\\/][^\\/]*$/, "") || info.path;
    const name = info.path.slice(parent.length + 1);
    const t = openTab(parent);
    setTimeout(() => t.select([name], name), 150);
  }

  function isTyping(t: EventTarget | null) {
    const el = t as HTMLElement | null;
    return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable);
  }

  function onKeydown(e: KeyboardEvent) {
    if (dialogs.current || ui.settings || ui.bulkRename || ui.properties || ui.presetEdit || ui.looks || proj.dialog) return;
    if (ui.menu) return;
    const combo = comboOf(e);
    const typing = isTyping(e.target);
    // Inside the code editor, only tab and window shortcuts pass through.
    const inEditor = !!(e.target as HTMLElement | null)?.closest?.(".cm-editor");
    // Inside a terminal, the shell gets nearly every key (Ctrl+W, Ctrl+K… mean things there).
    const inTerminal = !!(e.target as HTMLElement | null)?.closest?.(".xterm");
    if (inTerminal && !["ctrl+tab", "ctrl+shift+tab", "ctrl+`"].includes(combo)) return;
    const inFiles = !!(e.target as HTMLElement | null)?.closest?.(".files");
    for (const c of commands()) {
      if (c.keys?.includes(combo)) {
        if (c.files && (!inFiles || activeTab()?.renaming)) continue;
        if (inEditor && !(c.id.startsWith("tab.") || c.id === "palette" || c.id === "settings")) return;
        if (typing && !c.global) return;
        if (typing && c.id === "select.all") return;
        e.preventDefault();
        c.run();
        return;
      }
    }
    // Block the web view's own shortcuts that make no sense in a file manager.
    if (["ctrl+p", "ctrl+s", "ctrl+u", "ctrl+g", "f7", "ctrl+shift+i", "ctrl+j"].includes(combo)) e.preventDefault();
  }

  function onMouseUp(e: MouseEvent) {
    // Mouse side buttons
    if (e.button === 3) {
      e.preventDefault();
      activeTab()?.goBack();
    } else if (e.button === 4) {
      e.preventDefault();
      activeTab()?.goForward();
    }
  }

  function onPointerDownCapture(e: PointerEvent) {
    if (ui.menu && !(e.target as HTMLElement).closest(".menu")) ui.menu = null;
  }
</script>

<svelte:window
  onkeydown={onKeydown}
  onmouseup={onMouseUp}
  onpointerdowncapture={onPointerDownCapture}
  onblur={() => (ui.menu = null)}
  onresize={() => (ui.menu = null)}
  oncontextmenu={(e) => {
    if (!isTyping(e.target)) e.preventDefault();
  }}
/>

<div class="shell" class:ready>
  <TitleBar />
  <div class="body">
    <Sidebar />
    {#if tab}
      <main class="main">
        <Toolbar {tab} />
        <div class="content">
          {#key tab.id}
            {#if tab.search?.kind === "contents"}
              <ContentResults {tab} />
            {:else if tab.path === HOME && !tab.search}
              <Home {tab} />
            {:else if !tab.search && isProjectsRoot(tab.path) && !proj.filesFor.has(tab.id)}
              <ProjectsView {tab} />
            {:else}
              <FileView {tab} />
            {/if}
          {/key}
          {#if terms.sessions.length || ui.terminalOpen || editor.path || (settings.preview && tab.path !== HOME && !(isProjectsRoot(tab.path) && !proj.filesFor.has(tab.id)))}
            <RightPane {tab} />
          {/if}
        </div>
        <StatusBar {tab} />
      </main>
    {/if}
  </div>
</div>

{#if ui.menu}
  <ContextMenu items={ui.menu.items} x={ui.menu.x} y={ui.menu.y} onclose={() => (ui.menu = null)} />
{/if}

{#if ui.dragging}
  <div class="ghost" style:left="{ui.dragging.x + 14}px" style:top="{ui.dragging.y + 12}px">
    <span class="count">{ui.dragging.count}</span>
    <span>
      {#if ui.dragging.target}
        {ui.dragging.copy ? "Copy" : "Move"} to <strong>{ui.dragging.target}</strong>
      {:else}
        {ui.dragging.label}
      {/if}
    </span>
  </div>
{/if}

{#if ui.palette}<Palette />{/if}
{#if ui.settings}<Settings />{/if}
{#if ui.bulkRename}<BulkRename paths={ui.bulkRename} />{/if}
{#if ui.properties}<Properties paths={ui.properties} />{/if}
{#if ui.looks}<LookDialog paths={ui.looks} />{/if}
{#if proj.dialog}<ProjectDialogs />{/if}
{#if ui.presetEdit}<PresetDialog draft={ui.presetEdit} />{/if}
<Dialogs />
<Toasts />

<style>
  .shell {
    height: 100%;
    display: flex;
    flex-direction: column;
    opacity: 0;
  }
  .shell.ready {
    opacity: 1;
    transition: opacity 0.12s;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-top-left-radius: 10px;
    border-top: 1px solid var(--line);
    border-left: 1px solid var(--line);
    overflow: hidden;
  }
  .content {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .ghost {
    position: fixed;
    z-index: 120;
    pointer-events: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px 6px 6px;
    border-radius: 8px;
    background: var(--raised);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-pop);
    font-size: var(--t-sm);
    max-width: 320px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .count {
    min-width: 22px;
    height: 22px;
    padding: 0 6px;
    border-radius: 11px;
    display: grid;
    place-items: center;
    background: var(--ink);
    color: var(--ink-text);
    font-weight: 700;
    font-size: 11px;
  }
  :global(body.dragging),
  :global(body.dragging *) {
    cursor: grabbing !important;
  }
</style>
