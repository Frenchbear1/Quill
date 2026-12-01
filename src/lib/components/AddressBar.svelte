<script lang="ts">
  import { ChevronRight } from "@lucide/svelte";
  import { api } from "../api";
  import { basename, dirname, segments } from "../fmt";
  import { settings, toast, ui, type MenuItem, type Tab } from "../store.svelte";
  import { showMenu } from "../actions";
  import { tick, untrack } from "svelte";

  let { tab }: { tab: Tab } = $props();

  let editing = $state(false);
  let value = $state("");
  let suggestions: string[] = $state([]);
  let pick = $state(-1);
  let input: HTMLInputElement | undefined = $state();
  let crumbs: HTMLDivElement | undefined = $state();

  const segs = $derived(tab.virtual && !tab.search ? [] : segments(tab.search ? tab.search.root : tab.path));

  // Keep the end of a long path in view, and fade the cut-off start.
  let clipped = $state(false);
  $effect(() => {
    void segs;
    tick().then(() => {
      if (!crumbs) return;
      crumbs.scrollLeft = crumbs.scrollWidth;
      clipped = crumbs.scrollLeft > 0;
    });
  });

  // Ctrl+L / Alt+D. Only react to the counter, not to anything startEdit reads.
  let seen = ui.focusAddress;
  $effect(() => {
    const n = ui.focusAddress;
    if (n !== seen) {
      seen = n;
      untrack(startEdit);
    }
  });

  async function startEdit() {
    editing = true;
    value = tab.virtual ? "" : tab.path;
    suggestions = [];
    await tick();
    input?.focus();
    input?.select();
  }

  function stopEdit() {
    editing = false;
    suggestions = [];
    clearTimeout(timer);
  }

  let timer: ReturnType<typeof setTimeout>;
  function onInput() {
    pick = -1;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      suggestions = /[\\/]/.test(value) ? await api.suggestDirs(value, settings.showHidden) : [];
    }, 90);
  }

  async function go(target = value) {
    const t = target.trim().replace(/^"|"$/g, "");
    if (!t) return stopEdit();
    const info = await api.stat(t);
    if (!info.exists) {
      toast(`Quill can't find "${t}". Check the spelling and try again.`, "error");
      return;
    }
    stopEdit();
    if (info.isDir) tab.navigate(info.path);
    else {
      const parent = dirname(info.path);
      if (parent) {
        const name = basename(info.path);
        await tab.navigate(parent);
        tab.select([name], name);
      }
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      stopEdit();
    } else if (e.key === "Enter") {
      e.preventDefault();
      go(pick >= 0 ? suggestions[pick] : value);
    } else if (e.key === "ArrowDown" && suggestions.length) {
      e.preventDefault();
      pick = (pick + 1) % suggestions.length;
    } else if (e.key === "ArrowUp" && suggestions.length) {
      e.preventDefault();
      pick = (pick - 1 + suggestions.length) % suggestions.length;
    } else if (e.key === "Tab" && suggestions.length) {
      e.preventDefault();
      value = suggestions[Math.max(0, pick)] + (window.navigator.userAgent.includes("Windows") ? "\\" : "/");
      onInput();
    }
  }

  async function childMenu(e: MouseEvent, path: string) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const items: MenuItem[] = [];
    try {
      const dirs: string[] = [];
      await api.listDir(999_999, path, { sort: "name", desc: false, foldersFirst: true, showHidden: settings.showHidden, dirsOnly: true }, Date.now(), (b) => {
        for (const d of b.entries) dirs.push(d.n);
      });
      for (const name of dirs.slice(0, 300)) {
        const full = path.endsWith("\\") || path.endsWith("/") ? path + name : path + (path.includes("\\") ? "\\" : "/") + name;
        items.push({ label: name, run: () => tab.navigate(full) });
      }
    } catch {
      /* ignore */
    }
    if (!items.length) items.push({ label: "No folders", disabled: true });
    showMenu(r.left, r.bottom + 4, items);
  }
</script>

<div class="address" class:editing>
  {#if editing}
    <input
      bind:this={input}
      bind:value
      class="edit"
      spellcheck="false"
      onkeydown={onKey}
      oninput={onInput}
      onblur={() => setTimeout(stopEdit, 120)}
      aria-label="Folder path"
    />
    {#if suggestions.length}
      <ul class="suggest" role="listbox">
        {#each suggestions as s, i}
          <li role="option" aria-selected={i === pick} class:on={i === pick} onmousedown={(e) => { e.preventDefault(); go(s); }}>
            {s}
          </li>
        {/each}
      </ul>
    {/if}
  {:else}
    <div class="crumbs" class:clipped bind:this={crumbs} onscroll={() => (clipped = (crumbs?.scrollLeft ?? 0) > 0)} ondblclick={startEdit} role="navigation" aria-label="Path">
      {#if tab.virtual && !tab.search}
        <span class="crumb last virtual">{tab.title}</span>
      {:else}
      {#each segs as seg, i (seg.path)}
        <button
          class="crumb"
          class:last={i === segs.length - 1}
          data-drop-path={seg.path}
          onclick={() => tab.navigate(seg.path)}
        >{seg.name}</button>
        <button class="chev" aria-label="Folders in {seg.name}" onclick={(e) => childMenu(e, seg.path)}>
          <ChevronRight size={13} />
        </button>
      {/each}
      {/if}
      {#if tab.search}
        <span class="search-tag">Results for “{tab.search.query}”</span>
      {/if}
      <button class="fill" aria-label="Edit path" onclick={startEdit}></button>
    </div>
  {/if}
</div>

<style>
  .address {
    position: relative;
    /* As wide as the path needs, between a floor and a ceiling. */
    flex: 0 1 auto;
    width: max-content;
    min-width: 200px;
    max-width: min(560px, 48%);
    height: 32px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    border: 1px solid var(--line);
    display: flex;
    align-items: center;
  }
  :global(:root.mica) .address {
    background: color-mix(in srgb, var(--surface) 70%, transparent);
  }
  .address.editing {
    width: min(560px, 48%);
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink);
    background: var(--surface);
  }
  .crumbs {
    display: flex;
    align-items: center;
    height: 100%;
    width: 100%;
    max-width: 100%;
    overflow: hidden;
    padding-left: 4px;
    padding-right: 6px;
    white-space: nowrap;
    scrollbar-width: none;
  }
  .crumbs.clipped {
    mask-image: linear-gradient(to right, transparent 0, #000 36px);
    -webkit-mask-image: linear-gradient(to right, transparent 0, #000 36px);
  }
  .crumbs::-webkit-scrollbar {
    display: none;
  }
  .crumb {
    height: 24px;
    padding: 0 6px;
    border-radius: 4px;
    color: var(--text-2);
    flex: none;
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .crumb.virtual {
    display: inline-flex;
    align-items: center;
    padding-left: 8px;
  }
  .crumb.last {
    color: var(--text);
    font-weight: 600;
  }
  .crumb:hover,
  .chev:hover {
    background: var(--hover);
    color: var(--text);
  }
  .chev {
    display: grid;
    place-items: center;
    width: 18px;
    height: 24px;
    border-radius: 4px;
    color: var(--text-3);
    flex: none;
  }
  .crumbs :global(.drop-over) {
    background: var(--sel);
    color: var(--ink);
  }
  .fill {
    flex: 1;
    align-self: stretch;
    min-width: 24px;
  }
  .search-tag {
    margin-left: 6px;
    padding: 2px 8px;
    border-radius: 10px;
    background: var(--sel);
    color: var(--ink);
    font-size: var(--t-sm);
    font-weight: 600;
    flex: none;
  }
  .edit {
    width: 100%;
    height: 100%;
    border: 0;
    background: transparent;
    padding: 0 10px;
    user-select: text;
    -webkit-user-select: text;
  }
  .suggest {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    z-index: 30;
    margin: 0;
    padding: 4px;
    list-style: none;
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: var(--r-lg);
    box-shadow: var(--shadow-pop);
  }
  .suggest li {
    padding: 6px 10px;
    border-radius: var(--r-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .suggest li:hover,
  .suggest li.on {
    background: var(--sel);
  }
</style>
