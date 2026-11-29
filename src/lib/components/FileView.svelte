<script lang="ts">
  import { ChevronUp, ChevronDown, FolderOpen, TriangleAlert, SearchX, Cloud } from "@lucide/svelte";
  import { ATTR, type Entry } from "../api";
  import { ago, date, extOf, size as fmtSize, stem } from "../fmt";
  import { thumbExts, typeName } from "../filetypes";
  import { entryKey, entryPath, settings, ui, type Tab } from "../store.svelte";
  import {
    backgroundMenu, commitRename, copySelection, deleteSelection, goUp, itemMenu, nativeMenu, openEntry,
    openSelection, paste, setSort, showMenu, startRename,
  } from "../actions";
  import { beginItemDrag } from "../dnd";
  import FileIcon from "./FileIcon.svelte";
  import { tick } from "svelte";

  let { tab }: { tab: Tab } = $props();

  // ------------------------------------------------------------ layout
  let scroller: HTMLDivElement | undefined = $state();
  let viewH = $state(600);
  let viewW = $state(800);
  let scrollTop = $state(0);

  const grid = $derived(settings.view === "grid");
  const rowH = $derived(settings.density === "compact" ? 26 : 32);
  const tileW = $derived(settings.gridSize + 16);
  const tileH = $derived(settings.gridSize + 44);
  const pad = 8;
  const cols = $derived(grid ? Math.max(1, Math.floor((viewW - pad * 2) / tileW)) : 1);
  const lineH = $derived(grid ? tileH : rowH);
  const items = $derived(tab.visible);
  const lines = $derived(Math.ceil(items.length / cols));
  const contentH = $derived(lines * lineH + pad * 2);
  const overscan = 6;
  const firstLine = $derived(Math.max(0, Math.floor((scrollTop - pad) / lineH) - overscan));
  const lastLine = $derived(Math.min(lines, Math.ceil((scrollTop + viewH) / lineH) + overscan));
  const slice = $derived(items.slice(firstLine * cols, lastLine * cols));

  // Columns (details view)
  type Col = "name" | "modified" | "type" | "size";
  let widths = $state<Record<Exclude<Col, "name">, number>>(
    JSON.parse(localStorage.getItem("quill.cols") ?? "null") ?? { modified: 160, type: 150, size: 96 },
  );
  const showType = $derived(viewW > 720);
  const showModified = $derived(viewW > 480);

  function resizeCol(e: PointerEvent, col: Exclude<Col, "name">) {
    e.stopPropagation();
    const x0 = e.clientX;
    const w0 = widths[col];
    const move = (ev: PointerEvent) => (widths[col] = Math.max(60, Math.min(420, w0 - (ev.clientX - x0))));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      localStorage.setItem("quill.cols", JSON.stringify(widths));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  // Restore / remember scroll per tab.
  $effect(() => {
    const t = tab;
    tick().then(() => {
      if (scroller) scroller.scrollTop = t.scrollTop;
    });
  });

  function onScroll() {
    if (!scroller) return;
    scrollTop = scroller.scrollTop;
    tab.scrollTop = scrollTop;
  }

  // ------------------------------------------------------------ helpers
  const indexOfKey = (k: string | null) => (k ? items.findIndex((e) => entryKey(e) === k) : -1);

  function scrollIntoView(index: number) {
    if (!scroller || index < 0) return;
    const line = Math.floor(index / cols);
    const top = pad + line * lineH;
    const bottom = top + lineH;
    if (top < scroller.scrollTop) scroller.scrollTop = top - pad;
    else if (bottom > scroller.scrollTop + viewH) scroller.scrollTop = bottom - viewH + pad;
  }

  function focusIndex(i: number, extend: boolean, toggle = false) {
    if (!items.length) return;
    i = Math.max(0, Math.min(items.length - 1, i));
    const key = entryKey(items[i]);
    if (extend) {
      const a = Math.max(0, indexOfKey(tab.anchor));
      const [lo, hi] = a < i ? [a, i] : [i, a];
      tab.selected = new Set(items.slice(lo, hi + 1).map(entryKey));
      tab.focus = key;
    } else if (toggle) {
      tab.focus = key;
    } else {
      tab.select([key], key);
    }
    scrollIntoView(i);
  }

  // ------------------------------------------------------------ mouse
  function onItemPointerDown(e: PointerEvent, entry: Entry, index: number) {
    if (e.button !== 0) return;
    if (tab.renaming === entryKey(entry)) return;
    const key = entryKey(entry);
    scroller?.focus({ preventScroll: true });
    if (e.shiftKey) {
      focusIndex(index, true);
      return;
    }
    if (e.ctrlKey) {
      const next = new Set(tab.selected);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      tab.selected = next;
      tab.focus = key;
      tab.anchor = key;
      return;
    }
    const wasSelected = tab.selected.has(key);
    if (!wasSelected) tab.select([key], key);
    tab.focus = key;
    const paths = tab.selectedPaths();
    beginItemDrag(e, paths, () => {
      // A plain click on an already-selected item narrows the selection.
      if (wasSelected && tab.selected.size > 1) tab.select([key], key);
    });
  }

  function onItemAux(e: MouseEvent, entry: Entry) {
    if (e.button === 1 && entry.d) {
      e.preventDefault();
      openEntry(tab, entry, true);
    }
  }

  function onItemContext(e: MouseEvent, entry: Entry) {
    e.preventDefault();
    e.stopPropagation();
    const key = entryKey(entry);
    if (!tab.selected.has(key)) tab.select([key], key);
    if (e.shiftKey) {
      nativeMenu(tab.selectedPaths(), true);
      return;
    }
    showMenu(e.clientX, e.clientY, itemMenu(tab, entry));
  }

  function onBackgroundContext(e: MouseEvent) {
    e.preventDefault();
    if (tab.search) return;
    tab.select([]);
    if (e.shiftKey) {
      nativeMenu([tab.path], true);
      return;
    }
    showMenu(e.clientX, e.clientY, backgroundMenu(tab));
  }

  // Rubber-band selection on empty space.
  let band = $state<null | { x0: number; y0: number; x1: number; y1: number }>(null);
  function onBackgroundPointerDown(e: PointerEvent) {
    if (e.button !== 0 || !scroller) return;
    if ((e.target as HTMLElement).closest(".item")) return;
    scroller.focus({ preventScroll: true });
    const rect = scroller.getBoundingClientRect();
    const toContent = (cx: number, cy: number) => ({ x: cx - rect.left, y: cy - rect.top + scroller!.scrollTop });
    const p0 = toContent(e.clientX, e.clientY);
    const base = e.ctrlKey ? new Set(tab.selected) : new Set<string>();
    if (!e.ctrlKey) tab.select([]);
    let lastClient = { x: e.clientX, y: e.clientY };
    let active = false;

    const update = () => {
      const p1 = toContent(lastClient.x, lastClient.y);
      band = { x0: p0.x, y0: p0.y, x1: p1.x, y1: p1.y };
      const top = Math.min(p0.y, p1.y) - pad;
      const bottom = Math.max(p0.y, p1.y) - pad;
      const left = Math.min(p0.x, p1.x) - pad;
      const right = Math.max(p0.x, p1.x) - pad;
      const next = new Set(base);
      const l0 = Math.max(0, Math.floor(top / lineH));
      const l1 = Math.min(lines - 1, Math.floor(bottom / lineH));
      for (let l = l0; l <= l1; l++) {
        for (let c = 0; c < cols; c++) {
          const i = l * cols + c;
          if (i >= items.length) break;
          if (grid) {
            const tx0 = c * tileW;
            if (right < tx0 + 6 || left > tx0 + tileW - 6) continue;
          }
          const k = entryKey(items[i]);
          if (base.has(k)) next.delete(k);
          else next.add(k);
        }
      }
      tab.selected = next;
    };
    const move = (ev: PointerEvent) => {
      lastClient = { x: ev.clientX, y: ev.clientY };
      if (!active && Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < 4) return;
      active = true;
      update();
    };
    const timer = setInterval(() => {
      if (!active || !scroller) return;
      const r = scroller.getBoundingClientRect();
      if (lastClient.y < r.top + 24) scroller.scrollTop -= 18;
      else if (lastClient.y > r.bottom - 24) scroller.scrollTop += 18;
      else return;
      update();
    }, 30);
    const up = () => {
      clearInterval(timer);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      band = null;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  // ------------------------------------------------------------ keyboard
  let typed = "";
  let typedAt = 0;

  function onKey(e: KeyboardEvent) {
    if (tab.renaming) return;
    const fi = Math.max(indexOfKey(tab.focus), -1);
    const page = Math.max(1, Math.floor(viewH / lineH) - 1) * cols;
    const ext = e.shiftKey;
    const ctrl = e.ctrlKey || e.metaKey;
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        focusIndex(fi < 0 ? 0 : fi + cols, ext, ctrl);
        return;
      case "ArrowUp":
        if (e.altKey) return;
        e.preventDefault();
        focusIndex(fi < 0 ? 0 : fi - cols, ext, ctrl);
        return;
      case "ArrowRight":
        if (!grid || e.altKey) return;
        e.preventDefault();
        focusIndex(fi + 1, ext, ctrl);
        return;
      case "ArrowLeft":
        if (!grid || e.altKey) return;
        e.preventDefault();
        focusIndex(fi - 1, ext, ctrl);
        return;
      case "PageDown":
        e.preventDefault();
        focusIndex(fi + page, ext, ctrl);
        return;
      case "PageUp":
        e.preventDefault();
        focusIndex(fi - page, ext, ctrl);
        return;
      case "Home":
        e.preventDefault();
        focusIndex(0, ext, ctrl);
        return;
      case "End":
        e.preventDefault();
        focusIndex(items.length - 1, ext, ctrl);
        return;
      case " ":
        if (ctrl && tab.focus) {
          e.preventDefault();
          const next = new Set(tab.selected);
          if (next.has(tab.focus)) next.delete(tab.focus);
          else next.add(tab.focus);
          tab.selected = next;
          return;
        }
        break;
      case "Enter":
        if (e.altKey) return;
        e.preventDefault();
        if (ctrl) {
          for (const en of tab.selectedEntries()) if (en.d) openEntry(tab, en, true);
        } else openSelection(tab);
        return;
      case "Backspace":
        e.preventDefault();
        goUp(tab);
        return;
      case "Escape":
        if (tab.selected.size) {
          e.preventDefault();
          tab.select([]);
        } else if (tab.search || tab.filter) {
          e.preventDefault();
          if (tab.search) tab.exitSearch();
          else tab.filter = "";
        }
        return;
    }
    // Type to jump to a name.
    if (e.key.length === 1 && !ctrl && !e.altKey && /\S/.test(e.key)) {
      const now = performance.now();
      typed = now - typedAt > 800 ? e.key.toLowerCase() : typed + e.key.toLowerCase();
      typedAt = now;
      const startAt = typed.length === 1 ? fi + 1 : Math.max(0, fi);
      const order = [...items.slice(startAt), ...items.slice(0, startAt)];
      const hit = order.find((x) => x.n.toLowerCase().startsWith(typed));
      if (hit) focusIndex(items.indexOf(hit), false);
    }
  }

  // ------------------------------------------------------------ rename
  function renameMount(node: HTMLInputElement, name: string) {
    node.value = name;
    node.focus();
    const isDir = node.dataset.dir === "1";
    node.setSelectionRange(0, isDir ? name.length : stem(name).length);
  }

  function renameKey(e: KeyboardEvent, entry: Entry) {
    e.stopPropagation();
    if (e.key === "Enter") {
      e.preventDefault();
      commitRename(tab, entry, (e.currentTarget as HTMLInputElement).value);
      scroller?.focus();
    } else if (e.key === "Escape") {
      e.preventDefault();
      tab.renaming = null;
      scroller?.focus();
    }
  }

  // ------------------------------------------------------------ external file drops (from Explorer etc.)
  export function dropTargetAt(x: number, y: number): string {
    const el = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-drop-path]");
    return el?.dataset.dropPath ?? tab.path;
  }

  const sortIcon = (k: string) => (settings.sort === k ? (settings.desc ? ChevronDown : ChevronUp) : null);
  const isCut = (path: string) => ui.clipboardKeys.has(path);

  // Keyboard actions that live on the list itself.
  function onKeyCapture(e: KeyboardEvent) {
    if (tab.renaming) return;
    const ctrl = e.ctrlKey || e.metaKey;
    if (ctrl && !e.shiftKey && e.key.toLowerCase() === "c") { e.preventDefault(); copySelection(tab, false); }
    else if (ctrl && e.key.toLowerCase() === "x") { e.preventDefault(); copySelection(tab, true); }
    else if (ctrl && e.key.toLowerCase() === "v") { e.preventDefault(); paste(tab); }
    else if (e.key === "Delete") { e.preventDefault(); deleteSelection(tab, e.shiftKey); }
    else if (e.key === "F2") { e.preventDefault(); startRename(tab); }
    else if ((e.shiftKey && e.key === "F10") || e.key === "ContextMenu") {
      e.preventDefault();
      const i = indexOfKey(tab.focus);
      const el = scroller?.querySelector<HTMLElement>(`[data-index="${i}"]`);
      const r = el?.getBoundingClientRect() ?? scroller!.getBoundingClientRect();
      const entry = items[i];
      if (entry && tab.selected.size) showMenu(r.left + 40, r.top + r.height / 2, itemMenu(tab, entry));
      else showMenu(r.left + 40, r.top + 20, backgroundMenu(tab));
    } else onKey(e);
  }
</script>

<div class="view" class:grid>
  {#if !grid}
    <div class="header" role="row">
      <button class="h name" onclick={() => setSort("name")}>
        Name {#if sortIcon("name")}{@const I = sortIcon("name")}<I size={12} />{/if}
      </button>
      {#if showModified}
        <button class="h" style:width="{widths.modified}px" onclick={() => setSort("modified")}>
          <span class="grip" role="separator" onpointerdown={(e) => resizeCol(e, "modified")}></span>
          {tab.virtual ? (tab.path === "quill:recent" ? "Opened or added" : "Why") : "Date modified"} {#if !tab.virtual && sortIcon("modified")}{@const I = sortIcon("modified")}<I size={12} />{/if}
        </button>
      {/if}
      {#if showType}
        <button class="h" style:width="{widths.type}px" onclick={() => setSort("type")}>
          <span class="grip" role="separator" onpointerdown={(e) => resizeCol(e, "type")}></span>
          Type {#if sortIcon("type")}{@const I = sortIcon("type")}<I size={12} />{/if}
        </button>
      {/if}
      <button class="h right" style:width="{widths.size}px" onclick={() => setSort("size")}>
        <span class="grip" role="separator" onpointerdown={(e) => resizeCol(e, "size")}></span>
        {#if sortIcon("size")}{@const I = sortIcon("size")}<I size={12} />{/if} Size
      </button>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="files"
    tabindex="0"
    role="listbox"
    aria-multiselectable="true"
    aria-label="Files"
    bind:this={scroller}
    bind:clientHeight={viewH}
    bind:clientWidth={viewW}
    onscroll={onScroll}
    onkeydown={onKeyCapture}
    onpointerdown={onBackgroundPointerDown}
    oncontextmenu={onBackgroundContext}
    data-drop-path={tab.search || tab.virtual ? undefined : tab.path}
  >
    <div class="space" style:height="{contentH}px">
      <div
        class="window"
        style:transform="translateY({pad + firstLine * lineH}px)"
        style:grid-template-columns={grid ? `repeat(${cols}, ${tileW}px)` : undefined}
      >
        {#each slice as entry, j (entryKey(entry))}
          {@const i = firstLine * cols + j}
          {@const key = entryKey(entry)}
          {@const path = entryPath(tab, entry)}
          {@const sel = tab.selected.has(key)}
          <div
            class="item"
            class:sel
            class:focus={tab.focus === key}
            class:hidden={entry.a & ATTR.hidden}
            class:cut={isCut(path)}
            style:height="{lineH}px"
            role="option"
            tabindex="-1"
            aria-selected={sel}
            data-index={i}
            data-drop-path={entry.d ? path : undefined}
            onpointerdown={(e) => onItemPointerDown(e, entry, i)}
            ondblclick={() => tab.renaming !== key && openEntry(tab, entry)}
            onauxclick={(e) => onItemAux(e, entry)}
            onmousedown={(e) => e.button === 1 && e.preventDefault()}
            oncontextmenu={(e) => onItemContext(e, entry)}
            title={grid ? entry.n : undefined}
          >
            {#if grid}
              <div class="tile-icon">
                <FileIcon name={entry.n} dir={entry.d} {path} modified={entry.m} size={Math.round(settings.gridSize * (thumbExts.has(extOf(entry.n)) ? 0.8 : 0.6))} thumb={!(entry.a & ATTR.cloud)} link={!!(entry.a & ATTR.link)} />
              </div>
              {#if tab.renaming === key}
                <input class="rename tile-rename" data-dir={entry.d ? "1" : "0"} use:renameMount={entry.n} onkeydown={(e) => renameKey(e, entry)} onblur={(e) => commitRename(tab, entry, e.currentTarget.value)} onpointerdown={(e) => e.stopPropagation()} spellcheck="false" />
              {:else}
                <div class="tile-name">{settings.showExtensions || entry.d ? entry.n : stem(entry.n)}</div>
              {/if}
            {:else}
              <div class="c name">
                <FileIcon name={entry.n} dir={entry.d} {path} modified={entry.m} size={settings.density === "compact" ? 16 : 18} link={!!(entry.a & ATTR.link)} />
                {#if tab.renaming === key}
                  <input class="rename" data-dir={entry.d ? "1" : "0"} use:renameMount={entry.n} onkeydown={(e) => renameKey(e, entry)} onblur={(e) => commitRename(tab, entry, e.currentTarget.value)} onpointerdown={(e) => e.stopPropagation()} spellcheck="false" />
                {:else}
                  <span class="label">{settings.showExtensions || entry.d ? entry.n : stem(entry.n)}</span>
                  {#if entry.a & ATTR.cloud}<span class="cloud" title="Online-only: stored in the cloud until you open it"><Cloud size={13} /></span>{/if}
                  {#if entry.r === "New"}<span class="pill">New</span>{/if}
                  {#if entry.p}<span class="where">{entry.p}</span>{/if}
                {/if}
              </div>
              {#if showModified}
                <div class="c muted num" style:width="{widths.modified}px" title={entry.r && tab.path === "quill:foryou" ? entry.r : undefined}>
                  {tab.path === "quill:foryou" ? entry.r : tab.path === "quill:recent" ? ago(entry.t ?? entry.m) : date(entry.m)}
                </div>
              {/if}
              {#if showType}<div class="c muted" style:width="{widths.type}px">{typeName(entry)}</div>{/if}
              <div class="c muted num right" style:width="{widths.size}px">{entry.d ? "" : fmtSize(entry.s)}</div>
            {/if}
          </div>
        {/each}
      </div>
    </div>

    {#if band}
      <div
        class="band"
        style:left="{Math.min(band.x0, band.x1)}px"
        style:top="{Math.min(band.y0, band.y1)}px"
        style:width="{Math.abs(band.x1 - band.x0)}px"
        style:height="{Math.abs(band.y1 - band.y0)}px"
      ></div>
    {/if}

    {#if !tab.loading && !items.length}
      <div class="empty">
        {#if tab.error}
          <TriangleAlert size={28} />
          <p class="big">{tab.error}</p>
          <p class="muted">
            <button class="link" onclick={() => tab.goBack()} disabled={!tab.back.length}>Go back</button>
            or <button class="link" onclick={() => tab.load()}>try again</button>.
          </p>
        {:else if tab.search}
          {#if tab.search.running}
            <p class="muted">Searching {tab.search.scanned.toLocaleString()} items…</p>
          {:else}
            <SearchX size={28} />
            <p class="big">Nothing matches “{tab.search.query}”</p>
            <p class="muted">Try fewer words, or a wildcard like <code>*.pdf</code>.</p>
          {/if}
        {:else if tab.path === "quill:recent"}
          <FolderOpen size={28} />
          <p class="big">Nothing recent yet</p>
          <p class="muted">New downloads and files you open will show up here.</p>
        {:else if tab.path === "quill:foryou"}
          <FolderOpen size={28} />
          <p class="big">No recommendations yet</p>
          <p class="muted">As you open files and folders, Quill learns what you use and recommends it here.</p>
        {:else if tab.filter}
          <SearchX size={28} />
          <p class="big">No items here match “{tab.filter}”</p>
          <p class="muted">Press Enter in the search box to look in subfolders too.</p>
        {:else}
          <FolderOpen size={28} />
          <p class="big">This folder is empty</p>
          <p class="muted">Drop files here, or press Ctrl+Shift+N to make a new folder.</p>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .view {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface);
  }
  .header {
    display: flex;
    height: 30px;
    padding: 0 8px;
    border-bottom: 1px solid var(--line);
    flex: none;
  }
  .h {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 10px;
    font-size: var(--t-sm);
    color: var(--text-2);
    flex: none;
    border-radius: var(--r-sm);
    margin: 3px 0;
  }
  .h:hover {
    background: var(--hover);
    color: var(--text);
  }
  .h.name {
    flex: 1;
    min-width: 0;
    padding-left: 38px;
  }
  .h.right {
    justify-content: flex-end;
  }
  .grip {
    position: absolute;
    left: -4px;
    top: 0;
    bottom: 0;
    width: 8px;
    cursor: col-resize;
  }
  .grip::after {
    content: "";
    position: absolute;
    left: 3px;
    top: 6px;
    bottom: 6px;
    width: 1px;
    background: var(--line);
  }

  .files {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    contain: strict;
  }
  .files:focus-visible {
    outline: none;
  }
  .space {
    position: relative;
  }
  .window {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    padding: 0 8px;
    will-change: transform;
  }
  .grid .window {
    display: grid;
    gap: 0;
    padding: 0 8px;
  }

  .item {
    position: relative;
    display: flex;
    align-items: center;
    border-radius: var(--r-md);
    color: var(--text);
  }
  .item:hover {
    background: var(--hover);
  }
  .item.sel {
    background: var(--sel);
  }
  .item.sel:hover {
    background: var(--sel-hover);
  }
  /* The signature: a short ink stroke marks the selection. */
  .item.sel::before {
    content: "";
    position: absolute;
    left: 0;
    top: 22%;
    bottom: 22%;
    width: 3px;
    border-radius: 2px;
    background: var(--ink);
  }
  .grid .item.sel::before {
    left: 50%;
    top: auto;
    bottom: 3px;
    width: 22px;
    height: 3px;
    margin-left: -11px;
  }
  .files:focus .item.focus:not(.sel) {
    box-shadow: inset 0 0 0 1px var(--sel-line);
  }
  .item.hidden,
  .item.cut {
    opacity: 0.55;
  }
  .item:global(.drop-over) {
    background: var(--sel-hover);
    box-shadow: inset 0 0 0 1.5px var(--ink);
  }

  .c {
    padding: 0 10px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex: none;
    font-size: var(--t-sm);
  }
  .c.name {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: var(--t-md);
    padding-left: 10px;
  }
  .c.right {
    text-align: right;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cloud {
    display: grid;
    flex: none;
    color: var(--text-3);
  }
  .pill {
    flex: none;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--sel);
    color: var(--ink);
    font-size: var(--t-xs);
    font-weight: 700;
    line-height: 16px;
  }
  .where {
    color: var(--text-3);
    font-size: var(--t-sm);
    overflow: hidden;
    text-overflow: ellipsis;
    flex-shrink: 10;
    min-width: 0;
  }

  /* grid tiles */
  .grid .item {
    flex-direction: column;
    justify-content: flex-start;
    padding: 8px 6px 6px;
    margin: 0 4px;
    gap: 6px;
  }
  .tile-icon {
    flex: 1;
    display: grid;
    place-items: center;
    min-height: 0;
    width: 100%;
  }
  .tile-name {
    width: 100%;
    text-align: center;
    font-size: var(--t-sm);
    line-height: 16px;
    height: 32px;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    word-break: break-word;
  }

  .rename {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 6px;
    margin-left: -6px;
    border: 1px solid var(--ink);
    border-radius: var(--r-sm);
    background: var(--surface);
    box-shadow: 0 0 0 1px var(--ink);
    user-select: text;
    -webkit-user-select: text;
  }
  .tile-rename {
    margin: 0;
    width: 100%;
    flex: none;
    text-align: center;
  }

  .band {
    position: absolute;
    border: 1px solid var(--ink);
    background: color-mix(in srgb, var(--ink) 12%, transparent);
    border-radius: 2px;
    pointer-events: none;
  }

  .empty {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: var(--text-3);
    text-align: center;
    padding: 24px;
    pointer-events: none;
  }
  .empty p {
    margin: 0;
    max-width: 420px;
  }
  .empty .big {
    color: var(--text);
    font-size: var(--t-lg);
    font-weight: 600;
    margin-top: 6px;
  }
  .empty .link {
    pointer-events: auto;
    color: var(--ink);
    font-weight: 600;
  }
  .empty .link:disabled {
    color: var(--text-3);
  }
  code {
    font-family: var(--mono);
    font-size: 12px;
    background: var(--hover);
    padding: 1px 4px;
    border-radius: 3px;
  }
</style>
