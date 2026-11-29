<script lang="ts">
  import {
    ArrowLeft, ArrowRight, ArrowUp, RotateCw, Search, X, LayoutGrid, List, PanelRight, Settings2,
    ArrowDownUp, FolderPlus, LoaderCircle, SquareTerminal, FileSearch, SlidersHorizontal,
  } from "@lucide/svelte";
  import { toggleTerminal } from "../term/terms.svelte";
  import { dirname } from "../fmt";
  import { saveSettings, settings, ui, type Tab } from "../store.svelte";
  import AddressBar from "./AddressBar.svelte";
  import { createItem, goUp, setSort, setView, showMenu, togglePreview } from "../actions";
  import { tick } from "svelte";

  let { tab }: { tab: Tab } = $props();
  let searchInput: HTMLInputElement | undefined = $state();
  let searchFocused = $state(false);

  let seen = ui.focusSearch;
  $effect(() => {
    const n = ui.focusSearch;
    if (n !== seen) {
      seen = n;
      tick().then(() => {
        searchInput?.focus();
        searchInput?.select();
      });
    }
  });

  const contents = $derived(settings.searchMode === "contents");
  let timer: ReturnType<typeof setTimeout>;
  let optionsOpen = $state(false);

  // Searching inside files is instant, so it runs as you type.
  function onSearchInput() {
    if (!contents) return;
    clearTimeout(timer);
    timer = setTimeout(() => tab.runContentSearch(tab.filter), 110);
  }

  // Close the options popover when clicking elsewhere.
  $effect(() => {
    if (!optionsOpen) return;
    const close = (e: PointerEvent) => {
      if (!(e.target as HTMLElement).closest(".search")) optionsOpen = false;
    };
    window.addEventListener("pointerdown", close, true);
    return () => window.removeEventListener("pointerdown", close, true);
  });

  function setMode(mode: "names" | "contents") {
    if (settings.searchMode === mode) return;
    settings.searchMode = mode;
    saveSettings();
    if (tab.search) tab.exitSearch();
    if (mode === "contents" && tab.filter.trim()) tab.runContentSearch(tab.filter);
    searchInput?.focus();
  }

  function setOption<K extends "contentMode" | "searchWhere" | "matchCase" | "nearDistance">(k: K, v: (typeof settings)[K]) {
    settings[k] = v;
    saveSettings();
    if (contents && tab.filter.trim()) tab.runContentSearch(tab.filter);
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === "Enter" && contents) {
      e.preventDefault();
      clearTimeout(timer);
      if (tab.filter.trim()) tab.runContentSearch(tab.filter);
      else document.querySelector<HTMLElement>(".results")?.focus();
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      if (tab.filter.trim()) tab.runSearch(tab.filter);
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (tab.search) tab.exitSearch();
      else if (tab.filter) tab.filter = "";
      else searchInput?.blur();
      document.querySelector<HTMLElement>(".files")?.focus();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      document.querySelector<HTMLElement>(".files")?.focus();
    } else if (e.altKey && e.key.toLowerCase() === "i") {
      e.preventDefault();
      setMode(contents ? "names" : "contents");
    }
  }

  function clearSearch() {
    if (tab.search) tab.exitSearch();
    tab.filter = "";
    searchInput?.focus();
  }

  function sortMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const keys: [typeof settings.sort, string][] = [
      ["name", "Name"],
      ["modified", "Date modified"],
      ["created", "Date created"],
      ["type", "Type"],
      ["size", "Size"],
    ];
    showMenu(r.left, r.bottom + 4, [
      ...keys.map(([k, label]) => ({
        label: settings.sort === k ? `${label}  ${settings.desc ? "↓" : "↑"}` : label,
        checked: settings.sort === k,
        run: () => setSort(k),
      })),
    ]);
  }

  const placeholder = $derived(
    tab.path === "quill:home" ? "Search your files" : `Search ${tab.search ? tab.search.root.split(/[\\/]/).filter(Boolean).pop() ?? "" : tab.title}`,
  );
</script>

<div class="toolbar">
  <div class="nav">
    <button class="icon-btn" title="Back (Alt+Left)" aria-label="Back" disabled={!tab.back.length} onclick={() => tab.goBack()}>
      <ArrowLeft size={17} />
    </button>
    <button class="icon-btn" title="Forward (Alt+Right)" aria-label="Forward" disabled={!tab.forward.length} onclick={() => tab.goForward()}>
      <ArrowRight size={17} />
    </button>
    <button class="icon-btn" title="Up (Alt+Up)" aria-label="Up" disabled={tab.virtual || (!tab.search && !dirname(tab.path))} onclick={() => goUp(tab)}>
      <ArrowUp size={17} />
    </button>
    <button class="icon-btn" title="Refresh (F5)" aria-label="Refresh" onclick={() => tab.load()}>
      {#if tab.loading}<span class="spin"><LoaderCircle size={16} /></span>{:else}<RotateCw size={15} />{/if}
    </button>
  </div>

  <AddressBar {tab} />

  <div class="search" class:active={searchFocused || tab.filter || tab.search || optionsOpen} class:contents>
    <button
      class="mode"
      title={contents ? "Searching inside files. Click to search names instead (Alt+I)" : "Searching names. Click to search inside files (Alt+I)"}
      onmousedown={(e) => e.preventDefault()}
      onclick={() => setMode(contents ? "names" : "contents")}
    >
      {#if tab.search?.running}
        <span class="spin"><LoaderCircle size={13} /></span>
      {:else if contents}
        <FileSearch size={13} />
      {:else}
        <Search size={13} />
      {/if}
      {contents ? "In files" : "Names"}
    </button>
    <input
      class="q"
      bind:this={searchInput}
      bind:value={tab.filter}
      oninput={onSearchInput}
      placeholder={contents ? "Search inside files" : placeholder}
      spellcheck="false"
      onkeydown={onSearchKey}
      onfocus={() => (searchFocused = true)}
      onblur={() => (searchFocused = false)}
      aria-label="Filter or search"
    />
    {#if tab.filter || tab.search}
      <button class="clear" aria-label="Clear search" onclick={clearSearch}><X size={13} /></button>
    {/if}
    {#if contents}
      <button class="clear" class:on={optionsOpen} aria-label="Search options" title="Search options" onmousedown={(e) => e.preventDefault()} onclick={() => (optionsOpen = !optionsOpen)}>
        <SlidersHorizontal size={13} />
      </button>
    {/if}
    {#if optionsOpen && contents}
      <div class="options" role="dialog" aria-label="Search options">
        <div class="opt-label">Find files with</div>
        <div class="chips">
          {#each [["all", "All words"], ["any", "Any word"], ["phrase", "Exact phrase"], ["near", "Near"], ["boolean", "Boolean"]] as [v, label]}
            <button class:on={settings.contentMode === v} onclick={() => setOption("contentMode", v as typeof settings.contentMode)}>{label}</button>
          {/each}
        </div>
        <p class="opt-hint">
          {#if settings.contentMode === "all"}Every word, in any order. Use -word to leave a word out.
          {:else if settings.contentMode === "any"}Any of the words.
          {:else if settings.contentMode === "phrase"}The words together, in this order.
          {:else if settings.contentMode === "near"}All the words within
            <input class="near" type="number" min="1" max="200" value={settings.nearDistance} onchange={(e) => setOption("nearDistance", Math.max(1, Math.min(200, Number(e.currentTarget.value) || 8)))} />
            words of each other.
          {:else}AND, OR, NOT and (brackets), like: (vfr OR ifr) NOT night{/if}
          Add * to match the start of a word, and "quotes" for a phrase.
        </p>
        <div class="opt-label">Look in</div>
        <div class="chips">
          {#each [["any", "Anywhere"], ["heads", "Headings"], ["captions", "Captions"], ["body", "Body text"]] as [v, label]}
            <button class:on={settings.searchWhere === v} onclick={() => setOption("searchWhere", v as typeof settings.searchWhere)}>{label}</button>
          {/each}
        </div>
        <label class="opt-check"><input type="checkbox" checked={settings.matchCase} onchange={(e) => setOption("matchCase", e.currentTarget.checked)} /> Match case</label>
        <div class="opt-status">
          {#if ui.index.state === "off"}Searching inside files is off.
          {:else if ui.index.state === "ready"}{ui.index.docs.toLocaleString()} files ready to search.
          {:else if ui.index.total}Reading files: {ui.index.done.toLocaleString()} of {ui.index.total.toLocaleString()}.
          {:else}Getting ready…{/if}
          <button class="link" onclick={() => { optionsOpen = false; ui.settings = true; }}>Folders and settings</button>
        </div>
      </div>
    {/if}
    {#if searchFocused && tab.filter.trim() && !tab.search && !contents}
      <div class="hint">
        {#if tab.virtual}Press <kbd>Enter</kbd> to search everything in your user folder.{:else}Showing matches in this folder. Press <kbd>Enter</kbd> to search all subfolders too.{/if}
      </div>
    {/if}
  </div>

  <div class="views">
    <button class="icon-btn spare" title="New folder (Ctrl+Shift+N)" aria-label="New folder" onclick={() => createItem(tab, true)}>
      <FolderPlus size={16} />
    </button>
    <button class="icon-btn spare" title="Sort" aria-label="Sort" onclick={sortMenu}><ArrowDownUp size={16} /></button>
    <div class="seg" role="radiogroup" aria-label="View">
      <button class="icon-btn" class:on={settings.view === "details"} title="Details (Ctrl+Shift+6)" aria-label="Details view" onclick={() => setView("details")}>
        <List size={16} />
      </button>
      <button class="icon-btn" class:on={settings.view === "grid"} title="Grid (Ctrl+Shift+2)" aria-label="Grid view" onclick={() => setView("grid")}>
        <LayoutGrid size={15} />
      </button>
    </div>
    <button class="icon-btn" class:on={settings.preview && !(ui.terminalOpen && ui.rightView === "terminal")} title="Preview pane (Alt+P)" aria-label="Preview pane" onclick={togglePreview}>
      <PanelRight size={16} />
    </button>
    <button class="icon-btn" class:on={ui.terminalOpen && ui.rightView === "terminal"} title="Terminal, opened right here (Ctrl+`)" aria-label="Terminal" onclick={toggleTerminal}>
      <SquareTerminal size={16} />
    </button>
    <button class="icon-btn" title="Settings" aria-label="Settings" onclick={() => (ui.settings = true)}>
      <Settings2 size={16} />
    </button>
  </div>
</div>

<style>
  .toolbar {
    container-type: inline-size;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px 6px 6px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
    flex: none;
  }
  .nav,
  .views {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: none;
  }
  .seg {
    display: flex;
    gap: 2px;
    padding: 0 4px;
    margin: 0 2px;
    border-left: 1px solid var(--line);
    border-right: 1px solid var(--line);
  }
  .search {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    width: 240px;
    min-width: 132px;
    flex: 0 1 auto;
    height: 32px;
    padding: 0 6px 0 10px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--text-3);
    flex: none;
    transition: width 0.18s var(--ease);
  }
  .search.contents {
    width: 280px;
  }
  .search.contents.active {
    width: 360px;
  }
  .search.active {
    width: 300px;
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink);
    background: var(--surface);
    color: var(--text-2);
  }
  .mode {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 7px;
    margin-left: -4px;
    border-radius: 5px;
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--text-2);
    background: var(--hover);
    flex: none;
  }
  .mode:hover {
    color: var(--text);
    background: var(--press);
  }
  .contents .mode {
    color: var(--ink);
    background: var(--sel);
  }
  .clear.on {
    background: var(--sel);
    color: var(--ink);
  }
  .options {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    width: 340px;
    z-index: 40;
    padding: 12px 14px;
    border-radius: var(--r-lg);
    background: var(--raised);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-pop);
    color: var(--text);
    cursor: default;
  }
  .opt-label {
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--text-3);
    margin: 0 0 6px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-bottom: 8px;
  }
  .chips button {
    padding: 3px 10px;
    border-radius: 12px;
    border: 1px solid var(--line);
    font-size: var(--t-sm);
  }
  .chips button:hover {
    border-color: var(--sel-line);
  }
  .chips button.on {
    background: var(--ink);
    border-color: var(--ink);
    color: var(--ink-text);
    font-weight: 600;
  }
  .opt-hint {
    margin: 0 0 12px;
    font-size: var(--t-sm);
    color: var(--text-2);
    line-height: 1.45;
  }
  .near {
    width: 48px;
    height: 22px;
    padding: 0 4px;
    border: 1px solid var(--line-strong);
    border-radius: 4px;
    background: var(--surface);
    color: var(--text);
  }
  .opt-check {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: var(--t-sm);
    margin-bottom: 10px;
  }
  .opt-check input {
    accent-color: var(--ink);
  }
  .opt-status {
    padding-top: 9px;
    border-top: 1px solid var(--line);
    font-size: var(--t-xs);
    color: var(--text-3);
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .link {
    color: var(--ink);
    font-weight: 600;
    font-size: var(--t-xs);
  }
  .search .q {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: transparent;
    user-select: text;
    -webkit-user-select: text;
    color: var(--text);
  }
  .search .q::placeholder {
    color: var(--text-3);
  }
  .clear {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 4px;
  }
  .clear:hover {
    background: var(--hover);
  }
  .hint {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    width: 280px;
    padding: 8px 10px;
    border-radius: var(--r-md);
    background: var(--raised);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-pop);
    color: var(--text-2);
    font-size: var(--t-sm);
    z-index: 30;
  }
  kbd {
    font-family: var(--font-small);
    font-size: 10.5px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--hover);
    color: var(--text);
  }
  .spin {
    display: grid;
    place-items: center;
    animation: spin 0.8s linear infinite;
    color: var(--ink);
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  /* The path bar gets priority; extras fold away as the toolbar narrows
     (they're all in the right-click menu and the command palette too). */
  @container (max-width: 860px) {
    .search,
    .search.active {
      width: 190px;
    }
    .spare {
      display: none;
    }
  }
  @container (max-width: 700px) {
    .seg {
      display: none;
    }
    .search,
    .search.active {
      width: 150px;
    }
  }
</style>
