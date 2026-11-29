<script lang="ts">
  import {
    House, Monitor, Download, FileText, Image, Music, Video, HardDrive, Usb, Disc, Server, Pin, PinOff,
    Columns2, Info, SquareTerminal, ClipboardCopy, Clock, Sparkles, UserRound,
  } from "@lucide/svelte";
  import { basename, size } from "../fmt";
  import { activeTab, FORYOU, HOME, nav, openTab, RECENT, refreshDrives, saveSettings, settings, toast, ui } from "../store.svelte";
  import { showMenu, togglePin } from "../actions";
  import { api } from "../api";
  import FileIcon from "./FileIcon.svelte";

  const placeIcons: Record<string, any> = {
    home: UserRound,
    desktop: Monitor,
    downloads: Download,
    documents: FileText,
    pictures: Image,
    music: Music,
    videos: Video,
  };
  const pages = [
    { path: HOME, label: "Home", Icon: House },
    { path: RECENT, label: "Recent", Icon: Clock },
    { path: FORYOU, label: "Recommended", Icon: Sparkles },
  ];
  const driveIcons: Record<string, any> = { removable: Usb, optical: Disc, network: Server };

  const current = $derived(activeTab()?.path ?? "");
  const same = (a: string, b: string) => a.toLowerCase().replace(/[\\/]+$/, "") === b.toLowerCase().replace(/[\\/]+$/, "");

  function go(e: MouseEvent, path: string) {
    if (e.button === 1 || e.ctrlKey) openTab(path, !e.ctrlKey);
    else activeTab().navigate(path);
  }

  function menu(e: MouseEvent, path: string, pinned: boolean) {
    e.preventDefault();
    showMenu(e.clientX, e.clientY, [
      { label: "Open in new tab", icon: Columns2, run: () => openTab(path) },
      { label: "Open in terminal", icon: SquareTerminal, run: () => api.terminal(path).catch((x) => toast(String(x), "error")) },
      { label: "Copy path", icon: ClipboardCopy, run: () => navigator.clipboard.writeText(path) },
      "-",
      { label: pinned ? "Unpin from sidebar" : "Pin to sidebar", icon: pinned ? PinOff : Pin, run: () => togglePin(path) },
      { label: "Properties", icon: Info, run: () => (ui.properties = [path]) },
    ]);
  }

  // Reorder pinned folders by dragging.
  let dragFrom = -1;
  function pinDown(e: PointerEvent, i: number) {
    if (e.button !== 0) return;
    dragFrom = i;
    const y0 = e.clientY;
    let moved = false;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientY - y0) < 6) return;
      moved = true;
      const el = document.elementFromPoint(ev.clientX, ev.clientY)?.closest<HTMLElement>("[data-pin-index]");
      if (!el) return;
      const to = Number(el.dataset.pinIndex);
      if (to !== dragFrom) {
        const [p] = settings.pinned.splice(dragFrom, 1);
        settings.pinned.splice(to, 0, p);
        dragFrom = to;
      }
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (moved) {
        saveSettings();
        // swallow the click that follows a drag
        const swallow = (c: MouseEvent) => c.stopPropagation();
        window.addEventListener("click", swallow, { capture: true, once: true });
        setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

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

<nav class="sidebar" style:width="{settings.sidebarWidth}px" aria-label="Places">
  <div class="scroll">
    <section>
      {#each pages as { path, label, Icon } (path)}
        <button
          class="item"
          class:on={current === path}
          onclick={(e) => go(e, path)}
          onauxclick={(e) => e.button === 1 && go(e, path)}
          onmousedown={(e) => e.button === 1 && e.preventDefault()}
        >
          <Icon size={16} />
          <span>{label}</span>
        </button>
      {/each}
    </section>

    <section>
      {#each nav.places as p (p.id)}
        {@const Icon = placeIcons[p.id] ?? House}
        <button
          class="item"
          class:on={same(current, p.path)}
          data-drop-path={p.path}
          onmousedown={(e) => e.button === 1 && e.preventDefault()}
          onclick={(e) => go(e, p.path)}
          onauxclick={(e) => e.button === 1 && go(e, p.path)}
          oncontextmenu={(e) => menu(e, p.path, settings.pinned.includes(p.path))}
        >
          <Icon size={16} />
          <span>{p.id === "home" ? basename(p.path) || p.name : p.name}</span>
        </button>
      {/each}
    </section>

    {#if settings.pinned.length}
      <section>
        <h3>Pinned</h3>
        {#each settings.pinned as path, i (path)}
          <button
            class="item"
            class:on={same(current, path)}
            data-drop-path={path}
            data-pin-index={i}
            title={path}
            onpointerdown={(e) => pinDown(e, i)}
            onmousedown={(e) => e.button === 1 && e.preventDefault()}
            onclick={(e) => go(e, path)}
            onauxclick={(e) => e.button === 1 && go(e, path)}
            oncontextmenu={(e) => menu(e, path, true)}
          >
            <FileIcon name={basename(path)} dir size={16} />
            <span>{basename(path)}</span>
          </button>
        {/each}
      </section>
    {/if}

    <section>
      <h3>
        This PC
        <button class="refresh" title="Refresh drives" onclick={refreshDrives}>Refresh</button>
      </h3>
      {#each nav.drives as d (d.path)}
        {@const Icon = driveIcons[d.kind] ?? HardDrive}
        {@const used = d.total ? 1 - d.free / d.total : 0}
        <button
          class="item drive"
          class:on={same(current, d.path)}
          data-drop-path={d.path}
          title={d.ready ? `${size(d.free)} free of ${size(d.total)}${d.filesystem ? `, ${d.filesystem}` : ""}` : "Not ready"}
          onmousedown={(e) => e.button === 1 && e.preventDefault()}
          onclick={(e) => go(e, d.path)}
          onauxclick={(e) => e.button === 1 && go(e, d.path)}
          oncontextmenu={(e) => menu(e, d.path, settings.pinned.includes(d.path))}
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
    </section>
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
  section + section {
    margin-top: 14px;
  }
  h3 {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0 0 4px;
    padding: 0 10px;
    font-size: var(--t-sm);
    font-weight: 600;
    color: var(--text-3);
  }
  .refresh {
    font-size: var(--t-xs);
    font-weight: 500;
    color: var(--text-3);
    padding: 1px 6px;
    border-radius: 4px;
    opacity: 0;
  }
  h3:hover .refresh {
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
