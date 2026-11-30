<script lang="ts">
  import {
    House, Monitor, Download, FileText, Image, Music, Video, HardDrive, Usb, Disc, Server, PinOff, ChevronRight,
    Columns2, Info, SquareTerminal, ClipboardCopy, Clock, Sparkles, UserRound, Pencil, EyeOff, FolderPlus, Eye,
    RotateCcw, ArrowUp, ArrowDown, Trash2, ExternalLink, Palette, Cloud, Images, FolderGit2,
  } from "@lucide/svelte";
  import { basename, size } from "../fmt";
  import {
    activeTab, BIN, FORYOU, GALLERY, HOME, nav, openTab, promptDialog, RECENT, refreshDrives, saveSettings, settings, toast, ui,
    type MenuItem,
  } from "../store.svelte";
  import { binPurge, showMenu } from "../actions";
  import { api } from "../api";
  import {
    addSection, deleteSection, moveItem, moveSection, pin, pinTargets, removeItem, renameItem, renameSection, resetSide,
    PROJECTS, restore, saveSide, side, toggleSection, type SideItem, type SideSection,
  } from "../sidebar.svelte";
  import { isProjectsRoot, proj } from "../projects/store.svelte";
  import FileIcon from "./FileIcon.svelte";

  const placeIcons: Record<string, any> = {
    home: UserRound,
    desktop: Monitor,
    downloads: Download,
    documents: FileText,
    pictures: Image,
    music: Music,
    videos: Video,
    onedrive: Cloud,
    onedrive2: Cloud,
    onedrive3: Cloud,
    icloud: Cloud,
    icloudphotos: Images,
  };
  const pageInfo: Record<string, { label: string; Icon: any }> = {
    [HOME]: { label: "Home", Icon: House },
    [RECENT]: { label: "Recent", Icon: Clock },
    [FORYOU]: { label: "Recommended", Icon: Sparkles },
    [GALLERY]: { label: "Gallery", Icon: Images },
    [BIN]: { label: "Recycle Bin", Icon: Trash2 },
  };
  const driveIcons: Record<string, any> = { removable: Usb, optical: Disc, network: Server };

  const current = $derived(activeTab()?.path ?? "");
  const same = (a: string, b: string) => a.toLowerCase().replace(/[\\/]+$/, "") === b.toLowerCase().replace(/[\\/]+$/, "");

  type Resolved = { path: string; label: string; Icon?: any; dir: boolean; virtual: boolean };

  function resolve(it: SideItem): Resolved | null {
    if (it.ref === `page:${PROJECTS}`) {
      const root = proj.config?.root;
      return root ? { path: root, label: it.label || "Projects", Icon: FolderGit2, dir: true, virtual: false } : null;
    }
    if (it.ref.startsWith("page:")) {
      const p = it.ref.slice(5);
      const info = pageInfo[p];
      return info ? { path: p, label: it.label || info.label, Icon: info.Icon, dir: true, virtual: true } : null;
    }
    if (it.ref.startsWith("place:")) {
      const pl = nav.places.find((x) => x.id === it.ref.slice(6));
      if (!pl) return null;
      const name = pl.id === "home" ? basename(pl.path) || pl.name : pl.name;
      return { path: pl.path, label: it.label || name, Icon: placeIcons[pl.id] ?? House, dir: true, virtual: false };
    }
    const path = it.ref.slice(5);
    return { path, label: it.label || basename(path) || path, dir: it.dir !== false, virtual: false };
  }

  function refLabel(ref: string) {
    if (ref === "drives") return "This PC (drives)";
    const r = resolve({ ref });
    return r?.label ?? ref;
  }

  function go(e: MouseEvent, r: Resolved) {
    if (!r.dir) {
      api.track(r.path, false);
      api.open(r.path).catch((x) => toast(String(x), "error"));
      return;
    }
    if (e.button === 1 || e.ctrlKey) openTab(r.path, !e.ctrlKey);
    else {
      if (isProjectsRoot(r.path)) proj.filesFor = new Set([...proj.filesFor].filter((x) => x !== activeTab().id));
      activeTab().navigate(r.path);
    }
  }

  // ------------------------------------------------------------ menus
  async function newGroup(at?: number, thenMove?: { sec: string; idx: number }) {
    const name = await promptDialog("New group", "Name", "", "Create");
    if (name === null) return;
    const id = addSection(name, at);
    if (thenMove) {
      moveItem(thenMove, { sec: id, idx: 0 });
      saveSide();
    }
  }

  function moveToItems(sec: SideSection, idx: number): MenuItem[] {
    return [
      ...pinTargets()
        .filter((t) => t.id !== sec.id)
        .map((t) => ({
          label: t.title || (t.id === "pages" ? "Top" : t.id === "places" ? "Your folders" : "Untitled group"),
          run: () => {
            moveItem({ sec: sec.id, idx }, { sec: t.id, idx: t.items.length });
            saveSide();
          },
        })),
      "-",
      { label: "New group…", icon: FolderPlus, run: () => newGroup(undefined, { sec: sec.id, idx }) },
    ];
  }

  function itemMenu(e: MouseEvent, sec: SideSection, idx: number, r: Resolved) {
    e.preventDefault();
    e.stopPropagation();
    const it = sec.items[idx];
    const isPin = it.ref.startsWith("path:");
    const items: MenuItem[] = [];
    if (r.dir) {
      items.push({ label: "Open in new tab", icon: Columns2, run: () => openTab(r.path) });
      if (!r.virtual) items.push({ label: "Open in terminal", icon: SquareTerminal, run: () => api.terminal(r.path).catch((x) => toast(String(x), "error")) });
    } else {
      items.push({ label: "Open", icon: ExternalLink, run: () => api.open(r.path).catch((x) => toast(String(x), "error")) });
      items.push({ label: "Show in folder", icon: FolderPlus, run: () => activeTab().navigate(r.path.replace(/[\\/][^\\/]+$/, "")).then(() => activeTab().select([basename(r.path)], basename(r.path))) });
    }
    if (r.path === BIN) {
      items.push({
        label: "Empty Recycle Bin",
        icon: Trash2,
        danger: true,
        run: async () => {
          const t = activeTab();
          if (t.path !== BIN) await t.navigate(BIN);
          binPurge(activeTab(), null);
        },
      });
    }
    if (!r.virtual) items.push({ label: "Copy path", icon: ClipboardCopy, run: () => navigator.clipboard.writeText(r.path) });
    items.push("-");
    items.push({
      label: "Rename here",
      icon: Pencil,
      run: async () => {
        const v = await promptDialog("Rename in the sidebar", "Name shown in the sidebar (the folder itself isn't renamed)", r.label, "Rename");
        if (v !== null) renameItem(sec.id, it.ref, v);
      },
    });
    items.push({ label: "Move to", submenu: moveToItems(sec, idx) });
    if (!r.virtual) items.push({ label: "Customize icon…", icon: Palette, run: () => (ui.looks = [r.path]) });
    items.push({ label: isPin ? "Unpin" : "Hide", icon: isPin ? PinOff : EyeOff, run: () => removeItem(sec.id, it.ref) });
    if (!r.virtual) {
      items.push("-");
      items.push({ label: "Properties", icon: Info, run: () => (ui.properties = [r.path]) });
    }
    showMenu(e.clientX, e.clientY, items);
  }

  function sectionMenu(e: MouseEvent, si: number) {
    e.preventDefault();
    e.stopPropagation();
    const sec = side.sections[si];
    const items: MenuItem[] = [
      {
        label: sec.title ? "Rename group" : "Give this group a name",
        icon: Pencil,
        run: async () => {
          const v = await promptDialog("Rename group", "Name (leave empty for no heading)", sec.title, "Rename");
          if (v !== null) renameSection(sec.id, v);
        },
      },
      ...(sec.title ? [{ label: sec.collapsed ? "Expand" : "Collapse", run: () => toggleSection(sec.id) }] : []),
      { label: "Move up", icon: ArrowUp, disabled: si === 0, run: () => (moveSection(si, si - 1), saveSide()) },
      { label: "Move down", icon: ArrowDown, disabled: si === side.sections.length - 1, run: () => (moveSection(si, si + 1), saveSide()) },
      "-",
      { label: "New group below", icon: FolderPlus, run: () => newGroup(si + 1) },
      { label: sec.drives ? "Hide drives" : "Remove group", icon: sec.drives ? EyeOff : Trash2, danger: !sec.drives, run: () => deleteSection(sec.id) },
    ];
    showMenu(e.clientX, e.clientY, items);
  }

  function backgroundMenu(e: MouseEvent) {
    if ((e.target as HTMLElement).closest(".item, .shead")) return;
    e.preventDefault();
    const items: MenuItem[] = [{ label: "New group…", icon: FolderPlus, run: () => newGroup() }];
    if (side.hidden.length) {
      items.push({ label: "Show hidden", icon: Eye, submenu: side.hidden.map((h) => ({ label: refLabel(h), run: () => restore(h) })) });
    }
    items.push("-", { label: "Reset the sidebar", icon: RotateCcw, run: resetSide });
    showMenu(e.clientX, e.clientY, items);
  }

  // ------------------------------------------------------------ drag to reorder items and groups
  let dragging = $state<null | { kind: "item" | "sec"; sec: string; idx: number }>(null);
  let dropAt = $state<null | { sec: string; idx: number; secIdx?: number }>(null);

  function itemDown(e: PointerEvent, sec: SideSection, idx: number) {
    if (e.button !== 0) return;
    startDrag(e, { kind: "item", sec: sec.id, idx });
  }

  function sectionDown(e: PointerEvent, si: number) {
    if (e.button !== 0) return;
    startDrag(e, { kind: "sec", sec: side.sections[si].id, idx: si });
  }

  function startDrag(e: PointerEvent, what: { kind: "item" | "sec"; sec: string; idx: number }) {
    const y0 = e.clientY;
    let moved = false;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientY - y0) < 6) return;
      moved = true;
      dragging = what;
      const el = document.elementFromPoint(ev.clientX, ev.clientY)?.closest<HTMLElement>("[data-sec]");
      if (!el) {
        dropAt = null;
        return;
      }
      const r = el.getBoundingClientRect();
      const after = ev.clientY > r.top + r.height / 2;
      const secId = el.dataset.sec!;
      const si = side.sections.findIndex((s) => s.id === secId);
      if (what.kind === "sec") {
        dropAt = { sec: secId, idx: 0, secIdx: si + (after ? 1 : 0) };
      } else if (el.dataset.idx !== undefined) {
        dropAt = { sec: secId, idx: Number(el.dataset.idx) + (after ? 1 : 0) };
      } else if (!side.sections[si]?.drives) {
        dropAt = { sec: secId, idx: side.sections[si].items.length }; // onto a heading: add to the end
      } else dropAt = null;
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (moved && dropAt) {
        if (what.kind === "sec" && dropAt.secIdx !== undefined) {
          const to = dropAt.secIdx > what.idx ? dropAt.secIdx - 1 : dropAt.secIdx;
          moveSection(what.idx, to);
        } else if (what.kind === "item") {
          let to = dropAt.idx;
          if (dropAt.sec === what.sec && to > what.idx) to -= 1;
          moveItem({ sec: what.sec, idx: what.idx }, { sec: dropAt.sec, idx: to });
          const target = side.sections.find((s) => s.id === dropAt!.sec);
          if (target?.collapsed) target.collapsed = false;
        }
        saveSide();
      }
      if (moved) {
        const swallow = (c: MouseEvent) => c.stopPropagation();
        window.addEventListener("click", swallow, { capture: true, once: true });
        setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);
      }
      dragging = null;
      dropAt = null;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  const marker = (sec: string, idx: number) =>
    dragging?.kind === "item" && dropAt?.sec === sec && dropAt.idx === idx;

  function resize(e: PointerEvent) {
    const x0 = e.clientX;
    const w0 = settings.sidebarWidth;
    const move = (ev: PointerEvent) => (settings.sidebarWidth = Math.max(170, Math.min(420, w0 + ev.clientX - x0)));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      saveSettings();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }
</script>

<nav class="sidebar" class:dragging={!!dragging} style:width="{settings.sidebarWidth}px" aria-label="Places">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scroll" oncontextmenu={backgroundMenu}>
    {#each side.sections as sec, si (sec.id)}
      {#if dragging?.kind === "sec" && dropAt?.secIdx === si}<div class="sec-marker"></div>{/if}
      {#if !(sec.id === "pinned" && !sec.items.length && !dragging)}
      <section data-sec={sec.id} class:titled={!!sec.title}>
        {#if sec.title}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="shead" data-sec={sec.id} onpointerdown={(e) => sectionDown(e, si)} oncontextmenu={(e) => sectionMenu(e, si)}>
            <button class="stoggle" onclick={() => toggleSection(sec.id)} aria-expanded={!sec.collapsed}>
              <span class="chev" class:open={!sec.collapsed}><ChevronRight size={12} /></span>
              <span>{sec.title}</span>
            </button>
            {#if sec.drives}
              <button class="refresh" title="Refresh drives" onclick={refreshDrives}>Refresh</button>
            {/if}
          </div>
        {:else}
          <!-- untitled groups get a quiet handle for dragging -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="handle" data-sec={sec.id} onpointerdown={(e) => sectionDown(e, si)} oncontextmenu={(e) => sectionMenu(e, si)}></div>
        {/if}

        {#if !sec.collapsed}
          {#if sec.drives}
            {#each nav.drives as d (d.path)}
              {@const Icon = driveIcons[d.kind] ?? HardDrive}
              {@const used = d.total ? 1 - d.free / d.total : 0}
              <button
                class="item drive"
                class:on={same(current, d.path)}
                data-drop-path={d.path}
                title={d.ready ? `${size(d.free)} free of ${size(d.total)}${d.filesystem ? `, ${d.filesystem}` : ""}` : "Not ready"}
                onmousedown={(e) => e.button === 1 && e.preventDefault()}
                onclick={(e) => go(e, { path: d.path, label: d.label, dir: true, virtual: false })}
                onauxclick={(e) => e.button === 1 && go(e, { path: d.path, label: d.label, dir: true, virtual: false })}
                oncontextmenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  showMenu(e.clientX, e.clientY, [
                    { label: "Open in new tab", icon: Columns2, run: () => openTab(d.path) },
                    { label: "Pin to sidebar", run: () => pin([{ path: d.path, dir: true }]) },
                    { label: "Properties", icon: Info, run: () => (ui.properties = [d.path]) },
                  ]);
                }}
              >
                <Icon size={16} />
                <span class="drive-text">
                  <span class="name">{d.label || (d.kind === "removable" ? "USB drive" : "Local Disk")} ({d.path.replace(/\\$/, "")})</span>
                  {#if d.total}
                    <span class="bar" class:full={used > 0.9}><span style:width="{used * 100}%"></span></span>
                  {/if}
                </span>
              </button>
            {/each}
          {:else}
            {#each sec.items as it, idx (it.ref)}
              {@const r = resolve(it)}
              {#if marker(sec.id, idx)}<div class="marker"></div>{/if}
              {#if r}
                <button
                  class="item"
                  class:on={r.dir && same(current, r.path)}
                  class:lifted={dragging?.kind === "item" && dragging.sec === sec.id && dragging.idx === idx}
                  data-sec={sec.id}
                  data-idx={idx}
                  data-drop-path={r.dir && !r.virtual ? r.path : undefined}
                  title={r.virtual ? undefined : r.path}
                  onpointerdown={(e) => itemDown(e, sec, idx)}
                  onmousedown={(e) => e.button === 1 && e.preventDefault()}
                  onclick={(e) => go(e, r)}
                  onauxclick={(e) => e.button === 1 && go(e, r)}
                  oncontextmenu={(e) => itemMenu(e, sec, idx, r)}
                >
                  {#if r.Icon}
                    {@const I = r.Icon}<I size={16} />
                  {:else}
                    <FileIcon name={basename(r.path)} dir={r.dir} path={r.path} size={16} />
                  {/if}
                  <span>{r.label}</span>
                </button>
              {/if}
            {/each}
            {#if marker(sec.id, sec.items.length)}<div class="marker"></div>{/if}
            {#if !sec.items.length && sec.title}
              <p class="hint">Drag items here, or right-click a file or folder and choose Pin to sidebar.</p>
            {/if}
          {/if}
        {/if}
      </section>
      {/if}
    {/each}
    {#if dragging?.kind === "sec" && dropAt?.secIdx === side.sections.length}<div class="sec-marker"></div>{/if}
  </div>
  <div class="grip" role="separator" aria-orientation="vertical" onpointerdown={resize}></div>
</nav>

<style>
  .sidebar {
    position: relative;
    flex: none;
    background: var(--chrome);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 8px 6px 16px 8px;
  }
  section {
    position: relative;
  }
  section + section {
    margin-top: 12px;
  }
  .handle {
    position: absolute;
    left: 0;
    right: 0;
    top: -8px;
    height: 7px;
    cursor: grab;
  }
  .shead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0 0 2px;
    padding: 0 4px 0 2px;
    cursor: grab;
  }
  .stoggle {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 6px 0 4px;
    border-radius: 6px;
    font-size: var(--t-sm);
    font-weight: 600;
    color: var(--text-3);
    min-width: 0;
  }
  .stoggle span:last-child {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .stoggle:hover {
    color: var(--text);
    background: var(--hover);
  }
  .chev {
    display: grid;
    transition: transform 0.15s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .marker,
  .sec-marker {
    height: 2px;
    margin: -1px 10px;
    border-radius: 1px;
    background: var(--ink);
    position: relative;
    z-index: 2;
  }
  .sec-marker {
    margin: 4px 10px;
  }
  .lifted {
    opacity: 0.45;
  }
  .dragging,
  .dragging * {
    cursor: grabbing !important;
  }
  .hint {
    margin: 2px 10px 4px 26px;
    font-size: var(--t-xs);
    color: var(--text-3);
    line-height: 1.4;
  }
  .refresh {
    font-size: var(--t-xs);
    font-weight: 500;
    color: var(--text-3);
    padding: 1px 6px;
    border-radius: 4px;
    opacity: 0;
  }
  .shead:hover .refresh {
    opacity: 1;
  }
  .refresh:hover {
    background: var(--hover);
    color: var(--text);
  }
  .item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 32px;
    padding: 0 10px;
    border-radius: var(--r-md);
    color: var(--text-2);
    text-align: left;
  }
  .item > span {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text);
  }
  .item:hover {
    background: var(--hover);
  }
  .item.on {
    background: var(--sel);
    color: var(--ink);
  }
  .item.on::before {
    content: "";
    position: absolute;
    left: 0;
    top: 9px;
    bottom: 9px;
    width: 3px;
    border-radius: 2px;
    background: var(--ink);
  }
  .item:global(.drop-over) {
    background: var(--sel-hover);
    box-shadow: inset 0 0 0 1px var(--sel-line);
  }
  .drive {
    min-height: 44px;
  }
  .drive-text {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bar {
    display: block;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--ink);
    border-radius: 2px;
  }
  .bar.full span {
    background: var(--danger);
  }
  .grip {
    position: absolute;
    top: 0;
    right: -3px;
    width: 6px;
    height: 100%;
    cursor: col-resize;
    z-index: 5;
  }
</style>
