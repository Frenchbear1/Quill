<script lang="ts">
  import {
    ArrowLeft, ArrowRight, ArrowUp, RotateCw, Search, X, LayoutGrid, List, PanelRight, Settings2,
    ArrowDownUp, FolderPlus, LoaderCircle,
  } from "@lucide/svelte";
  import { dirname } from "../fmt";
  import { settings, ui, type Tab } from "../store.svelte";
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

  function onSearchKey(e: KeyboardEvent) {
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

  <div class="search" class:active={searchFocused || tab.filter || tab.search}>
    {#if tab.search?.running}
      <span class="spin lead"><LoaderCircle size={14} /></span>
    {:else}
      <Search size={14} class="lead" />
    {/if}
    <input
      bind:this={searchInput}
      bind:value={tab.filter}
      {placeholder}
      spellcheck="false"
      onkeydown={onSearchKey}
      onfocus={() => (searchFocused = true)}
      onblur={() => (searchFocused = false)}
      aria-label="Filter or search"
    />
    {#if tab.filter || tab.search}
      <button class="clear" aria-label="Clear search" onclick={clearSearch}><X size={13} /></button>
    {/if}
    {#if searchFocused && tab.filter.trim() && !tab.search}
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
    <button class="icon-btn" class:on={settings.preview} title="Preview pane (Alt+P)" aria-label="Preview pane" onclick={togglePreview}>
      <PanelRight size={16} />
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
  .search.active {
    width: 300px;
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink);
    background: var(--surface);
    color: var(--text-2);
  }
  .search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: transparent;
    user-select: text;
    -webkit-user-select: text;
    color: var(--text);
  }
  .search input::placeholder {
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
