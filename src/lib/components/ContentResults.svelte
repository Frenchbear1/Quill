<script lang="ts">
  import { FileSearch, LoaderCircle, TriangleAlert } from "@lucide/svelte";
  import type { Entry } from "../api";
  import { basename, count } from "../fmt";
  import { entryKey, entryPath, settings, ui, type Tab } from "../store.svelte";
  import { itemMenu, openEntry, showMenu } from "../actions";
  import FileIcon from "./FileIcon.svelte";
  import { tick } from "svelte";

  let { tab }: { tab: Tab } = $props();
  let list: HTMLDivElement | undefined = $state();

  const s = $derived(tab.search!);
  const items = $derived(tab.entries);
  // Draw a screenful first, then more as you scroll.
  let shown = $state(60);
  $effect(() => {
    void s.query;
    shown = 60;
  });
  const visibleItems = $derived(items.slice(0, shown));
  function onScroll(e: Event) {
    const el = e.currentTarget as HTMLElement;
    if (el.scrollTop + el.clientHeight > el.scrollHeight - 600 && shown < items.length) shown += 60;
  }
  const modeLabel: Record<string, string> = {
    any: "Any word",
    all: "All words",
    phrase: "Exact phrase",
    near: "Near",
    boolean: "Boolean",
  };
  const whereLabel: Record<string, string> = { any: "", heads: "in headings", captions: "in captions", body: "in body text" };

  function esc(t: string) {
    return t.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);
  }
  function snippet(e: Entry) {
    return esc((e.r ?? "").replace(/\s+/g, " ")).replace(/\u0001/g, "<mark>").replace(/\u0002/g, "</mark>");
  }
  function where(e: Entry) {
    if (!e.pg?.length) return "";
    const kind = /\.pptx?$/i.test(e.n) ? "slide" : "page";
    return e.pg.length === 1 ? `${kind === "slide" ? "Slide" : "Page"} ${e.pg[0]}` : `${count(e.pg.length, kind)}`;
  }

  function select(e: Entry) {
    const k = entryKey(e);
    tab.select([k], k);
  }

  function move(d: number) {
    if (!items.length) return;
    const i = items.findIndex((e) => entryKey(e) === tab.focus);
    const n = Math.max(0, Math.min(items.length - 1, i < 0 ? 0 : i + d));
    if (n >= shown) shown = n + 30;
    select(items[n]);
    tick().then(() => list?.querySelector(`[data-i="${n}"]`)?.scrollIntoView({ block: "nearest" }));
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      move(1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      move(-1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const cur = tab.focusedEntry();
      if (cur) openEntry(tab, cur);
    } else if (e.key === "Escape") {
      e.preventDefault();
      tab.exitSearch();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="results files" tabindex="0" role="listbox" aria-label="Files containing your search" bind:this={list} onkeydown={onKey} onscroll={onScroll}>
  <header>
    <div class="title">
      {#if s.running && !items.length}
        <span class="spin"><LoaderCircle size={15} /></span> Searching…
      {:else if s.error}
        <TriangleAlert size={15} /> {s.error}
      {:else}
        <strong>{items.length >= 300 ? "300+" : items.length.toLocaleString()}</strong>
        {items.length === 1 ? "file contains" : "files contain"} “{s.query}”
      {/if}
    </div>
    <div class="meta">
      {modeLabel[settings.contentMode]}{whereLabel[settings.searchWhere] ? `, ${whereLabel[settings.searchWhere]}` : ""}{settings.matchCase ? ", match case" : ""}
      <span class="sep"></span>
      {s.everywhere ? "All indexed folders" : `In ${basename(s.root)}`}
      {#if s.ms !== undefined}<span class="sep"></span>{s.ms} ms{/if}
      {#if ui.index.state === "indexing" || ui.index.state === "scanning"}
        <span class="sep"></span>
        <span class="busy">Still reading files{ui.index.total ? `: ${ui.index.done.toLocaleString()} of ${ui.index.total.toLocaleString()}` : ""}</span>
      {/if}
    </div>
  </header>

  {#each visibleItems as e, i (entryKey(e))}
    {@const k = entryKey(e)}
    <div
      class="hit"
      class:sel={tab.selected.has(k)}
      role="option"
      tabindex="-1"
      aria-selected={tab.selected.has(k)}
      data-i={i}
      onmousedown={() => select(e)}
      ondblclick={() => openEntry(tab, e)}
      oncontextmenu={(ev) => {
        ev.preventDefault();
        select(e);
        showMenu(ev.clientX, ev.clientY, itemMenu(tab, e));
      }}
      title={entryPath(tab, e)}
    >
      <FileIcon name={e.n} path={entryPath(tab, e)} modified={e.m} size={22} />
      <div class="body">
        <div class="line1">
          <span class="name">{e.n}</span>
          {#if where(e)}<span class="badge">{where(e)}</span>{/if}
          <span class="folder">{e.p}</span>
        </div>
        {#if e.r}<div class="snip">{@html snippet(e)}</div>{:else if e.x !== undefined}<div class="snip pending"></div>{/if}
      </div>
    </div>
  {:else}
    {#if !s.running && !s.error}
      <div class="empty">
        <FileSearch size={28} />
        <p class="big">No files contain that</p>
        <p class="muted">
          {#if ui.index.state === "off"}
            Searching inside files is turned off. Turn it on in Settings.
          {:else if ui.index.state !== "ready"}
            Quill is still reading your files, so more may turn up in a moment.
          {:else}
            Try fewer words, "Any word", or a wildcard like <code>fuel*</code>.
          {/if}
        </p>
      </div>
    {/if}
  {/each}
</div>

<style>
  .results {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    background: var(--surface);
    padding: 0 8px 16px;
  }
  .results:focus-visible {
    outline: none;
  }
  header {
    position: sticky;
    top: 0;
    z-index: 2;
    padding: 12px 10px 10px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
    margin: 0 -8px 6px;
    padding-left: 18px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--t-lg);
  }
  .meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 3px;
    color: var(--text-3);
    font-size: var(--t-sm);
  }
  .sep {
    width: 1px;
    height: 11px;
    background: var(--line-strong);
  }
  .busy {
    color: var(--ink);
  }
  .hit {
    position: relative;
    display: flex;
    gap: 12px;
    padding: 9px 10px;
    border-radius: var(--r-md);
  }
  .hit:hover {
    background: var(--hover);
  }
  .hit.sel {
    background: var(--sel);
  }
  .hit.sel::before {
    content: "";
    position: absolute;
    left: 0;
    top: 12px;
    bottom: 12px;
    width: 3px;
    border-radius: 2px;
    background: var(--ink);
  }
  .body {
    min-width: 0;
    flex: 1;
  }
  .line1 {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex: 0 1 auto;
  }
  .badge {
    flex: none;
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--ink);
    background: var(--sel);
    padding: 0 7px;
    border-radius: 8px;
    line-height: 17px;
  }
  .folder {
    flex: 1;
    min-width: 0;
    color: var(--text-3);
    font-size: var(--t-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .snip {
    margin-top: 3px;
    color: var(--text-2);
    font-size: var(--t-sm);
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .snip.pending {
    height: 14px;
    width: 60%;
    margin-top: 6px;
    border-radius: 4px;
    background: var(--hover);
  }
  .snip :global(mark) {
    background: color-mix(in srgb, var(--ink) 22%, transparent);
    color: var(--text);
    border-radius: 3px;
    padding: 0 2px;
    font-weight: 600;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 60px 20px;
    color: var(--text-3);
    text-align: center;
  }
  .empty p {
    margin: 0;
  }
  .big {
    color: var(--text);
    font-size: var(--t-lg);
    font-weight: 600;
  }
  code {
    font-family: var(--mono);
    font-size: 12px;
    background: var(--hover);
    padding: 1px 4px;
    border-radius: 3px;
  }
  .spin {
    display: grid;
    animation: spin 0.8s linear infinite;
    color: var(--ink);
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
