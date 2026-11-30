<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { Plus, X, Minus, Square, Copy, Search, House, Clock, Sparkles, Images, Trash2 } from "@lucide/svelte";
  import { app, closeTab, HOME, openTab, persistTabs, sys, ui } from "../store.svelte";
  import FileIcon from "./FileIcon.svelte";
  import { onMount } from "svelte";

  const win = getCurrentWindow();
  let maximized = $state(false);

  onMount(() => {
    win.isMaximized().then((m) => (maximized = m));
    const un = win.onResized(async () => (maximized = await win.isMaximized()));
    return () => {
      un.then((f) => f());
    };
  });

  function activate(i: number) {
    app.active = i;
    persistTabs();
  }

  function onTabMouseDown(e: MouseEvent, i: number) {
    if (e.button === 1) {
      e.preventDefault();
      closeTab(i);
    } else if (e.button === 0) activate(i);
  }

  // Drag to reorder tabs.
  let dragIndex = -1;
  function onTabPointerDown(e: PointerEvent, i: number) {
    if (e.button !== 0) return;
    dragIndex = i;
    const startX = e.clientX;
    let moved = false;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientX - startX) < 6) return;
      moved = true;
      const el = document.elementFromPoint(ev.clientX, 20)?.closest<HTMLElement>("[data-tab-index]");
      if (!el) return;
      const over = Number(el.dataset.tabIndex);
      if (over !== dragIndex && over >= 0) {
        const [t] = app.tabs.splice(dragIndex, 1);
        app.tabs.splice(over, 0, t);
        app.active = over;
        dragIndex = over;
      }
    };
    const up = (ev: PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      // Dropped a tab onto a folder? That's handled elsewhere; just persist.
      void ev;
      if (moved) persistTabs();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function newTab() {
    openTab(HOME);
  }
</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <img src="/quill.svg" alt="" width="18" height="18" draggable="false" />
  </div>

  <div class="tabs" role="tablist" data-tauri-drag-region>
    {#each app.tabs as tab, i (tab.id)}
      <div
        class="tab"
        class:active={i === app.active}
        role="tab"
        tabindex="-1"
        aria-selected={i === app.active}
        title={tab.search ? tab.search.root : tab.path}
        data-tab-index={i}
        data-drop-path={tab.path}
        onmousedown={(e) => onTabMouseDown(e, i)}
        onpointerdown={(e) => onTabPointerDown(e, i)}
      >
        <span class="tab-icon">
          {#if tab.search}
            <Search size={14} />
          {:else if tab.virtual}
            {@const VIcon = tab.path === "quill:recent" ? Clock : tab.path === "quill:foryou" ? Sparkles : tab.path === "quill:gallery" ? Images : tab.path === "quill:bin" ? Trash2 : House}
            <VIcon size={14} />
          {:else}
            <FileIcon name={tab.title} dir size={16} />
          {/if}
        </span>
        <span class="tab-title">{tab.title}</span>
        <button
          class="tab-close"
          aria-label="Close tab"
          onmousedown={(e) => e.stopPropagation()}
          onpointerdown={(e) => e.stopPropagation()}
          onclick={() => closeTab(i)}
        >
          <X size={13} />
        </button>
      </div>
    {/each}
    <button class="new-tab" aria-label="New tab" title="New tab (Ctrl+T)" onclick={newTab}>
      <Plus size={16} />
    </button>
  </div>

  <div class="spacer" data-tauri-drag-region></div>

  <button class="palette-hint" onclick={() => (ui.palette = true)} title="Command palette">
    <Search size={13} />
    <span>Commands</span>
    <kbd>Ctrl K</kbd>
  </button>

  {#if sys.platform !== "macos"}
    <div class="controls">
      <button aria-label="Minimize" onclick={() => win.minimize()}><Minus size={15} strokeWidth={1.5} /></button>
      <button aria-label={maximized ? "Restore" : "Maximize"} onclick={() => win.toggleMaximize()}>
        {#if maximized}<Copy size={12} strokeWidth={1.5} style="transform: scaleX(-1)" />{:else}<Square size={12} strokeWidth={1.5} />{/if}
      </button>
      <button class="close" aria-label="Close" onclick={() => win.close()}><X size={16} strokeWidth={1.5} /></button>
    </div>
  {/if}
</header>

<style>
  .titlebar {
    height: 40px;
    display: flex;
    align-items: flex-end;
    background: var(--chrome);
    flex: none;
    position: relative;
  }
  .brand {
    width: 44px;
    height: 40px;
    display: grid;
    place-items: center;
    flex: none;
  }
  .tabs {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    min-width: 0;
    overflow: hidden;
    height: 100%;
    padding-top: 6px;
  }
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 6px 0 12px;
    min-width: 72px;
    width: 200px;
    flex: 0 1 auto;
    border-radius: 8px 8px 0 0;
    color: var(--text-2);
    transition: background 0.12s;
  }
  .tab:hover:not(.active) {
    background: var(--hover);
  }
  .tab.active {
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 -1px 0 var(--line) inset;
  }
  :global(:root.mica) .tab.active {
    box-shadow: none;
  }
  .tab.active::before,
  .tab.active::after {
    content: "";
    position: absolute;
    bottom: 0;
    width: 8px;
    height: 8px;
    background: radial-gradient(circle at var(--cx) 0, transparent 8px, var(--surface) 8.5px);
  }
  .tab.active::before {
    left: -8px;
    --cx: 0;
  }
  .tab.active::after {
    right: -8px;
    --cx: 8px;
  }
  .tab-icon {
    display: grid;
    place-items: center;
    flex: none;
  }
  .tab-title {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--t-sm);
  }
  .tab-close {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 5px;
    flex: none;
    opacity: 0;
    color: var(--text-2);
  }
  .tab:hover .tab-close,
  .tab.active .tab-close {
    opacity: 1;
  }
  .tab-close:hover {
    background: var(--press);
    color: var(--text);
  }
  .new-tab {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    margin: 0 0 2px 4px;
    border-radius: 7px;
    color: var(--text-2);
    flex: none;
  }
  .new-tab:hover {
    background: var(--hover);
    color: var(--text);
  }
  .spacer {
    flex: 1;
    height: 100%;
    min-width: 24px;
  }
  .palette-hint {
    align-self: center;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 6px 0 10px;
    margin-right: 10px;
    border-radius: 7px;
    color: var(--text-3);
    font-size: var(--t-sm);
    border: 1px solid var(--line);
    flex: none;
  }
  .palette-hint:hover {
    color: var(--text-2);
    background: var(--hover);
  }
  kbd {
    font-family: var(--font-small);
    font-size: 10.5px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--hover);
  }
  .controls {
    display: flex;
    align-self: stretch;
    flex: none;
  }
  .controls button {
    width: 46px;
    display: grid;
    place-items: center;
    color: var(--text);
  }
  .controls button:hover {
    background: var(--hover);
  }
  .controls .close:hover {
    background: #c42b1c;
    color: #fff;
  }
  @media (max-width: 760px) {
    .palette-hint span,
    .palette-hint kbd {
      display: none;
    }
  }
</style>
