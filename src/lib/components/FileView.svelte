<script lang="ts">
  import { ChevronUp, ChevronDown, ChevronRight, FolderOpen, TriangleAlert, SearchX, Cloud } from "@lucide/svelte";
  import { ATTR, api, type Entry } from "../api";
  import { ago, date, extOf, size as fmtSize, stem } from "../fmt";
  import { thumbExts, typeName } from "../filetypes";
  import { entryKey, entryPath, groupFor, settings, ui, viewFor, type Tab } from "../store.svelte";
  import {
    backgroundMenu, commitRename, goUp, itemMenu, nativeMenu, openEntry, openSelection, setSort, showMenu, stepView,
  } from "../actions";
  import { beginItemDrag } from "../dnd";
  import { groupEntries, layoutFor, type Group } from "../views";
  import FileIcon from "./FileIcon.svelte";
  import { tick } from "svelte";

  let { tab }: { tab: Tab } = $props();

  // ------------------------------------------------------------ layout
  let scroller: HTMLDivElement | undefined = $state();
  let viewH = $state(600);
  let viewW = $state(800);
  let scrollTop = $state(0);

  const sp = $derived(Math.max(0, Math.min(100, settings.spacing ?? 75)) / 75);
  const pad = $derived(Math.round(2 + 6 * Math.min(1, sp)));
  const HEAD = $derived(Math.round(28 + 8 * Math.min(1, sp)));
  const view = $derived(viewFor(tab.path));
  const groupBy = $derived(tab.search ? "none" : groupFor(tab.path));
  const L = $derived(layoutFor(view, settings.spacing ?? 75));
  const details = $derived(view === "details");
  const cols = $derived(L.itemW ? Math.max(1, Math.floor((viewW - pad * 2) / L.itemW)) : 1);
  const items = $derived(tab.visible);
  const groups: Group[] = $derived(groupEntries(items, groupBy, settings.desc));

  // Folded groups reset when you change folder or grouping.
  let collapsed = $state(new Set<string>());
  $effect(() => {
    void tab.path;
    void groupBy;
    collapsed = new Set();
  });

  type Line =
    | { kind: "h"; g: Group; y: number; h: number }
    | { kind: "i"; idx: number[]; y: number; h: number };

  /** Lay everything out once: lines (group headers, rows of items), display
   *  order, and each item's position (for arrow keys and box-select). */
  const model = $derived.by(() => {
    const lines: Line[] = [];
    const order: Entry[] = [];
    let y = pad;
    for (const g of groups) {
      if (groupBy !== "none") {
        lines.push({ kind: "h", g, y, h: HEAD });
        y += HEAD;
        if (collapsed.has(g.key)) continue;
      }
      const base = order.length;
      const n = g.items.length;
      const rows = Math.ceil(n / cols);
      for (let r = 0; r < rows; r++) {
        const idx: number[] = [];
        for (let c = 0; c < cols; c++) {
          const k = L.columnMajor ? c * rows + r : r * cols + c;
          if (k >= n) {
            if (L.columnMajor) continue;
            break;
          }
          idx.push(base + k);
        }
        lines.push({ kind: "i", idx, y, h: L.itemH });
        y += L.itemH;
      }
      for (const e of g.items) order.push(e);
    }
    const pos: { line: number; col: number }[] = new Array(order.length);
    lines.forEach((ln, li) => {
      if (ln.kind === "i") ln.idx.forEach((di, c) => (pos[di] = { line: li, col: c }));
    });
    const keyIndex = new Map<string, number>();
    order.forEach((e, i) => keyIndex.set(entryKey(e), i));
    return { lines, order, pos, keyIndex, height: y + pad };
  });

  // Only draw what's on screen, plus a margin.
  const visibleLines = $derived.by(() => {
    const { lines } = model;
    const top = scrollTop - 400;
    const bottom = scrollTop + viewH + 400;
    let lo = 0;
    let hi = lines.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (lines[mid].y + lines[mid].h < top) lo = mid + 1;
      else hi = mid;
    }
    const out: Line[] = [];
    for (let i = lo; i < lines.length && lines[i].y < bottom; i++) out.push(lines[i]);
    return out;
  });

  // Columns (details view)
  type Col = "modified" | "type" | "size";
  let widths = $state<Record<Col, number>>(
    JSON.parse(localStorage.getItem("quill.cols") ?? "null") ?? { modified: 160, type: 150, size: 96 },
  );
  const showType = $derived(viewW > 720);
  const showModified = $derived(viewW > 480);

  function resizeCol(e: PointerEvent, col: Col) {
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

  // Ctrl + mouse wheel steps through the views, like Explorer.
  let wheelAcc = 0;
  function onWheel(e: WheelEvent) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    wheelAcc += e.deltaY;
    if (Math.abs(wheelAcc) >= 60) {
      stepView(wheelAcc > 0 ? 1 : -1);
      wheelAcc = 0;
    }
  }

  // ------------------------------------------------------------ Content view: the first words of each document
  let peeks = $state(new Map<string, string>());
  let peekTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (view !== "content" || tab.virtual) return;
    const want = visibleLines
      .flatMap((ln) => (ln.kind === "i" ? ln.idx.map((di) => model.order[di]) : []))
      .filter((e) => e && !e.d)
      .map((e) => entryPath(tab, e))
      .filter((p) => !peeks.has(p));
    if (!want.length) return;
    clearTimeout(peekTimer);
    peekTimer = setTimeout(async () => {
      const got = await api.indexPeek(want).catch(() => [] as [string, string][]);
      const next = new Map(peeks);
      for (const p of want) next.set(p, "");
      for (const [p, t] of got) next.set(p, t);
      peeks = next;
    }, 120);
  });

  // ------------------------------------------------------------ selection helpers
  const indexOfKey = (k: string | null) => (k ? (model.keyIndex.get(k) ?? -1) : -1);

  function scrollIntoView(di: number) {
    if (!scroller || di < 0) return;
    const p = model.pos[di];
    if (!p) return;
    const ln = model.lines[p.line];
    const headroom = groupBy !== "none" ? HEAD : 0;
    if (ln.y - headroom < scroller.scrollTop) scroller.scrollTop = ln.y - pad - headroom;
    else if (ln.y + ln.h > scroller.scrollTop + viewH) scroller.scrollTop = ln.y + ln.h - viewH + pad;
  }

  function focusIndex(i: number, extend: boolean, toggle = false) {
    const order = model.order;
    if (!order.length) return;
    i = Math.max(0, Math.min(order.length - 1, i));
    const key = entryKey(order[i]);
    if (extend) {
      const a = Math.max(0, indexOfKey(tab.anchor));
      const [lo, hi] = a < i ? [a, i] : [i, a];
      tab.selected = new Set(order.slice(lo, hi + 1).map(entryKey));
      tab.focus = key;
    } else if (toggle) {
      tab.focus = key;
    } else {
      tab.select([key], key);
    }
    scrollIntoView(i);
  }

  /** The item straight above or below, skipping group headers. */
  function vertical(cur: number, d: number): number {
    const { pos, lines } = model;
    if (cur < 0) return 0;
    const p = pos[cur];
    if (!p) return 0;
    for (let li = p.line + d; li >= 0 && li < lines.length; li += d) {
      const ln = lines[li];
      if (ln.kind === "i") return ln.idx[Math.min(p.col, ln.idx.length - 1)];
    }
    return cur;
  }

  function horizontal(cur: number, d: number): number {
    if (cur < 0) return 0;
    if (!L.columnMajor) return cur + d;
    const p = model.pos[cur];
    const ln = p && model.lines[p.line];
    if (!ln || ln.kind !== "i") return cur;
    return ln.idx[p.col + d] ?? cur;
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
    beginItemDrag(e, tab.selectedPaths(), () => {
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
    if (e.shiftKey && !tab.virtual) {
      nativeMenu([tab.path], true);
      return;
    }
    showMenu(e.clientX, e.clientY, backgroundMenu(tab));
  }

  function toggleGroup(g: Group) {
    const next = new Set(collapsed);
    if (next.has(g.key)) next.delete(g.key);
    else next.add(g.key);
    collapsed = next;
  }

  function selectGroup(g: Group) {
    const keys = g.items.map(entryKey);
    tab.select(keys, keys[0]);
  }

  // Rubber-band selection on empty space.
  let band = $state<null | { x0: number; y0: number; x1: number; y1: number }>(null);
  function onBackgroundPointerDown(e: PointerEvent) {
    if (e.button !== 0 || !scroller) return;
    if ((e.target as HTMLElement).closest(".item, .ghead")) return;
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
      const top = Math.min(p0.y, p1.y);
      const bottom = Math.max(p0.y, p1.y);
      const left = Math.min(p0.x, p1.x) - pad;
      const right = Math.max(p0.x, p1.x) - pad;
      const next = new Set(base);
      for (const ln of model.lines) {
        if (ln.kind !== "i" || ln.y + ln.h < top || ln.y > bottom) continue;
        ln.idx.forEach((di, c) => {
          if (L.itemW) {
            const x0 = c * L.itemW;
            if (right < x0 + 6 || left > x0 + L.itemW - 6) return;
          }
          const k = entryKey(model.order[di]);
          if (base.has(k)) next.delete(k);
          else next.add(k);
        });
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
    const order = model.order;
    const fi = indexOfKey(tab.focus);
    const ext = e.shiftKey;
    const ctrl = e.ctrlKey || e.metaKey;
    const pageLines = Math.max(1, Math.floor(viewH / L.itemH) - 1);
    const vjump = (d: number, n: number) => {
      let i = fi < 0 ? 0 : fi;
      for (let k = 0; k < n; k++) i = vertical(i, d);
      return i;
    };
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        focusIndex(fi < 0 ? 0 : vertical(fi, 1), ext, ctrl);
        return;
      case "ArrowUp":
        if (e.altKey) return;
        e.preventDefault();
        focusIndex(fi < 0 ? 0 : vertical(fi, -1), ext, ctrl);
        return;
      case "ArrowRight":
        if (!L.itemW || e.altKey) return;
        e.preventDefault();
        focusIndex(horizontal(fi, 1), ext, ctrl);
        return;
      case "ArrowLeft":
        if (!L.itemW || e.altKey) return;
        e.preventDefault();
        focusIndex(horizontal(fi, -1), ext, ctrl);
        return;
      case "PageDown":
        e.preventDefault();
        focusIndex(vjump(1, pageLines), ext, ctrl);
        return;
      case "PageUp":
        e.preventDefault();
        focusIndex(vjump(-1, pageLines), ext, ctrl);
        return;
      case "Home":
        e.preventDefault();
        focusIndex(0, ext, ctrl);
        return;
      case "End":
        e.preventDefault();
        focusIndex(order.length - 1, ext, ctrl);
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
      const ord = [...order.slice(startAt), ...order.slice(0, startAt)];
      const hit = ord.find((x) => x.n.toLowerCase().startsWith(typed));
      if (hit) focusIndex(order.indexOf(hit), false);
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

  const sortIcon = (k: string) => (settings.sort === k ? (settings.desc ? ChevronDown : ChevronUp) : null);
  const isCut = (path: string) => ui.clipboardKeys.has(path);
  const label = (e: Entry) => (settings.showExtensions || e.d ? e.n : stem(e.n));
  const tileIcon = (e: Entry) => (thumbExts.has(extOf(e.n)) && L.icon >= 52 ? Math.min(L.icon + 8, Math.round(L.icon * 1.15)) : L.icon);

  function onKeyCapture(e: KeyboardEvent) {
    if (tab.renaming) return;
    // Copy, paste, delete, rename… are commands (rebindable in Settings).
    if ((e.shiftKey && e.key === "F10") || e.key === "ContextMenu") {
      e.preventDefault();
      const i = indexOfKey(tab.focus);
      const el = scroller?.querySelector<HTMLElement>(`[data-index="${i}"]`);
      const r = el?.getBoundingClientRect() ?? scroller!.getBoundingClientRect();
      const entry = model.order[i];
      if (entry && tab.selected.size) showMenu(r.left + 40, r.top + r.height / 2, itemMenu(tab, entry));
      else showMenu(r.left + 40, r.top + 20, backgroundMenu(tab));
    } else onKey(e);
  }
</script>

{#snippet renameBox(entry: Entry, cls = "")}
  <input
    class="rename {cls}"
    data-dir={entry.d ? "1" : "0"}
    use:renameMount={entry.n}
    onkeydown={(e) => renameKey(e, entry)}
    onblur={(e) => commitRename(tab, entry, e.currentTarget.value)}
    onpointerdown={(e) => e.stopPropagation()}
    spellcheck="false"
  />
{/snippet}

<div class="view v-{view}" style:--pad="{pad}px" style:--tpad="{Math.round(1 + 5 * Math.min(1, sp))}px">
  {#if details}
    <div class="header" role="row">
      <button class="h name" onclick={() => setSort("name")}>
        Name {#if sortIcon("name")}{@const I = sortIcon("name")}<I size={12} />{/if}
      </button>
      {#if showModified}
        <button class="h" style:width="{widths.modified}px" onclick={() => setSort("modified")}>
          <span class="grip" role="separator" onpointerdown={(e) => resizeCol(e, "modified")}></span>
          {tab.path === "quill:bin" ? "Date deleted" : tab.path === "quill:gallery" ? "Date modified" : tab.virtual ? (tab.path === "quill:recent" ? "Opened or added" : "Why") : "Date modified"} {#if !tab.virtual && sortIcon("modified")}{@const I = sortIcon("modified")}<I size={12} />{/if}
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
    onwheel={onWheel}
    onkeydown={onKeyCapture}
    onpointerdown={onBackgroundPointerDown}
    oncontextmenu={onBackgroundContext}
    data-drop-path={tab.search || tab.virtual ? undefined : tab.path}
  >
    <div class="space" style:height="{model.height}px">
      {#each visibleLines as ln (ln.y)}
        {#if ln.kind === "h"}
          {@const g = ln.g}
          <div class="ghead" style:top="{ln.y}px" style:height="{ln.h}px">
            <button class="gbtn" onclick={() => toggleGroup(g)} ondblclick={() => selectGroup(g)} title="Click to fold · double-click to select the group">
              <span class="chev" class:open={!collapsed.has(g.key)}><ChevronRight size={14} /></span>
              <span class="glabel">{g.label}</span>
              <span class="gcount">{g.items.length.toLocaleString()}</span>
            </button>
            <span class="grule"></span>
          </div>
        {:else}
          <div class="line" style:top="{ln.y}px" style:height="{ln.h}px">
            {#each ln.idx as di (entryKey(model.order[di]))}
              {@const entry = model.order[di]}
              {@const key = entryKey(entry)}
              {@const path = entryPath(tab, entry)}
              {@const sel = tab.selected.has(key)}
              {@const renaming = tab.renaming === key}
              <div
                class="item {L.shape}"
                class:sel
                class:focus={tab.focus === key}
                class:hidden={entry.a & ATTR.hidden}
                class:cut={isCut(path)}
                style:width={L.itemW ? `${L.itemW}px` : undefined}
                role="option"
                tabindex="-1"
                aria-selected={sel}
                data-index={di}
                data-drop-path={entry.d ? path : undefined}
                onpointerdown={(e) => onItemPointerDown(e, entry, di)}
                ondblclick={() => !renaming && openEntry(tab, entry)}
                onauxclick={(e) => onItemAux(e, entry)}
                onmousedown={(e) => e.button === 1 && e.preventDefault()}
                oncontextmenu={(e) => onItemContext(e, entry)}
                title={L.shape === "tile" ? entry.n : undefined}
              >
                {#if L.shape === "tile"}
                  <div class="tile-icon" style:height="{L.icon + Math.round(8 * Math.min(1, sp))}px">
                    <FileIcon name={entry.n} dir={entry.d} {path} modified={entry.m} size={tileIcon(entry)} thumb={!(entry.a & ATTR.cloud) && tab.path !== "quill:bin"} link={!!(entry.a & ATTR.link)} />
                  </div>
                  {#if renaming}{@render renameBox(entry, "tile-rename")}{:else}<div class="tile-name">{label(entry)}</div>{/if}
                {:else if L.shape === "tileWide"}
                  <FileIcon name={entry.n} dir={entry.d} {path} modified={entry.m} size={L.icon} thumb={!(entry.a & ATTR.cloud) && tab.path !== "quill:bin"} link={!!(entry.a & ATTR.link)} />
                  <div class="stack">
                    {#if renaming}{@render renameBox(entry)}{:else}<span class="t1">{label(entry)}</span>{/if}
                    <span class="t2">{typeName(entry)}</span>
                    <span class="t2 num">{entry.d ? date(entry.m) : fmtSize(entry.s)}</span>
                  </div>
                {:else if view === "content"}
                  <FileIcon name={entry.n} dir={entry.d} {path} modified={entry.m} size={L.icon} thumb={!(entry.a & ATTR.cloud) && tab.path !== "quill:bin"} link={!!(entry.a & ATTR.link)} />
                  <div class="stack">
                    {#if renaming}{@render renameBox(entry)}{:else}<span class="t1">{label(entry)}{#if entry.a & ATTR.cloud}<span class="cloud" title="Online-only"><Cloud size={12} /></span>{/if}</span>{/if}
                    <span class="t2">{peeks.get(path) || entry.p || typeName(entry)}</span>
                  </div>
                  <div class="content-meta num">
                    <span>{date(entry.m)}</span>
                    <span>{entry.d ? typeName(entry) : fmtSize(entry.s)}</span>
                  </div>
                {:else}
                  <div class="c name">
                    <FileIcon name={entry.n} dir={entry.d} {path} modified={entry.m} size={L.icon} link={!!(entry.a & ATTR.link)} />
                    {#if renaming}
                      {@render renameBox(entry)}
                    {:else}
                      <span class="label">{label(entry)}</span>
                      {#if entry.r === "New"}<span class="pill">New</span>{/if}
                      {#if entry.a & ATTR.cloud}<span class="cloud" title="Online-only: stored in the cloud until you open it"><Cloud size={13} /></span>{/if}
                      {#if details && entry.p}<span class="where">{entry.p}</span>{/if}
                    {/if}
                  </div>
                  {#if details}
                    {#if showModified}
                      <div class="c muted num" style:width="{widths.modified}px" title={entry.r && tab.path === "quill:foryou" ? entry.r : undefined}>
                        {tab.path === "quill:foryou" ? entry.r : tab.path === "quill:recent" ? ago(entry.t ?? entry.m) : date(entry.m)}
                      </div>
                    {/if}
                    {#if showType}<div class="c muted" style:width="{widths.type}px">{typeName(entry)}</div>{/if}
                    <div class="c muted num right" style:width="{widths.size}px">{entry.d ? "" : fmtSize(entry.s)}</div>
                  {/if}
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      {/each}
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
        {:else if tab.path === "quill:bin"}
          <FolderOpen size={28} />
          <p class="big">The Recycle Bin is empty</p>
          <p class="muted">Things you delete land here, and you can put them back with a right-click.</p>
        {:else if tab.path === "quill:gallery"}
          <FolderOpen size={28} />
          <p class="big">No photos or videos yet</p>
          <p class="muted">Gallery shows everything in Pictures, OneDrive Pictures and iCloud Photos.</p>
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
          <p class="muted">Drop files here, or use the + button to make something new.</p>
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
  .line {
    position: absolute;
    left: var(--pad);
    right: var(--pad);
    display: flex;
  }

  /* group headers */
  .ghead {
    position: absolute;
    left: var(--pad);
    right: var(--pad);
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 4px;
  }
  .gbtn {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 8px 0 4px;
    border-radius: 6px;
    color: var(--ink);
    font-weight: 600;
    flex: none;
  }
  .gbtn:hover {
    background: var(--sel);
  }
  .chev {
    display: grid;
    transition: transform 0.15s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .glabel {
    font-size: var(--t-md);
  }
  .gcount {
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--text-3);
  }
  .grule {
    flex: 1;
    height: 1px;
    background: var(--line);
  }

  /* every item */
  .item {
    position: relative;
    display: flex;
    align-items: center;
    border-radius: var(--r-md);
    color: var(--text);
    flex: none;
    height: 100%;
    min-width: 0;
  }
  .item.row {
    flex: 1 1 auto;
  }
  .v-small .item.row,
  .v-list .item.row {
    flex: none;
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
  .item.tile.sel::before {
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

  /* details / small icons / list rows */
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
  }
  .v-small .c.name,
  .v-list .c.name {
    gap: 8px;
    padding-left: 8px;
  }
  .c.right {
    text-align: right;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .where {
    color: var(--text-3);
    font-size: var(--t-sm);
    overflow: hidden;
    text-overflow: ellipsis;
    flex-shrink: 10;
    min-width: 0;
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
  .cloud {
    display: inline-grid;
    flex: none;
    color: var(--text-3);
    margin-left: 4px;
    vertical-align: -2px;
  }

  /* icon tiles */
  .item.tile {
    flex-direction: column;
    justify-content: flex-start;
    padding: var(--tpad);
    gap: calc(var(--tpad) * 0.7);
  }
  .tile-icon {
    display: grid;
    place-items: center;
    width: 100%;
    flex: none;
  }
  .tile-name {
    width: 100%;
    text-align: center;
    font-size: var(--t-sm);
    line-height: 16px;
    max-height: 32px;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    word-break: break-word;
  }
  .v-xl .tile-name,
  .v-large .tile-name {
    font-size: var(--t-md);
    line-height: 18px;
    max-height: 36px;
  }

  /* tiles and content */
  .item.tileWide {
    gap: 12px;
    padding: 0 12px;
  }
  .stack {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    gap: 1px;
  }
  .t1 {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .t2 {
    color: var(--text-2);
    font-size: var(--t-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .v-content .item {
    gap: 14px;
    padding: 0 14px;
  }
  .v-content .line + .line .item::after {
    content: "";
    position: absolute;
    left: 14px;
    right: 14px;
    top: 0;
    height: 1px;
    background: var(--line);
  }
  .content-meta {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    color: var(--text-2);
    font-size: var(--t-sm);
    flex: none;
    min-width: 120px;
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
  .rename.tile-rename {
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
