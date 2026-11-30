<script lang="ts">
  // Tap: opens the view picker. Press and slide up or down: changes the view
  // live, and lets go when you release.
  import { Square, Grid2x2, LayoutGrid, Grid3x3, List, LayoutList, Rows3, ScrollText, Check } from "@lucide/svelte";
  import { groupFor, viewFor, type Tab } from "../store.svelte";
  import { setGroup, setView } from "../actions";
  import { GROUPS, VIEWS, type ViewMode } from "../views";

  let { tab }: { tab: Tab } = $props();

  const icons: Record<ViewMode, typeof List> = {
    xl: Square,
    large: Grid2x2,
    medium: LayoutGrid,
    small: Grid3x3,
    list: List,
    details: Rows3,
    tiles: LayoutList,
    content: ScrollText,
  };

  const current = $derived(viewFor(tab.path));
  const group = $derived(groupFor(tab.path));
  const Icon = $derived(icons[current]);

  let open = $state(false);
  let sliding = $state(false);
  let btn: HTMLButtonElement | undefined = $state();
  let track: HTMLDivElement | undefined = $state();
  let pos = $state({ left: 0, top: 0 });

  const STOP = 34;

  function place() {
    if (!btn) return;
    const r = btn.getBoundingClientRect();
    const w = 236;
    pos = { left: Math.max(8, Math.min(window.innerWidth - w - 8, r.right - w)), top: r.bottom + 6 };
  }

  function indexAt(clientY: number) {
    if (!track) return -1;
    const r = track.getBoundingClientRect();
    return Math.max(0, Math.min(VIEWS.length - 1, Math.floor((clientY - r.top) / STOP)));
  }

  function pick(i: number) {
    const v = VIEWS[i]?.id;
    if (v && v !== current) setView(v);
  }

  function onButtonDown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const y0 = e.clientY;
    const t0 = performance.now();
    let moved = false;
    const wasOpen = open;
    place();
    open = true;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientY - y0) < 6) return;
      moved = true;
      sliding = true;
      pick(indexAt(ev.clientY));
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (moved) {
        // A slide: the choice is made, close.
        sliding = false;
        open = false;
      } else if (wasOpen && performance.now() - t0 < 400) {
        open = false; // tapping again closes
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  // Inside the open picker, drag along the track too.
  function onTrackDown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    pick(indexAt(e.clientY));
    sliding = true;
    const move = (ev: PointerEvent) => pick(indexAt(ev.clientY));
    const up = () => {
      sliding = false;
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function onKey(e: KeyboardEvent) {
    if (!open) return;
    const i = VIEWS.findIndex((v) => v.id === current);
    if (e.key === "Escape" || e.key === "Enter") {
      e.preventDefault();
      open = false;
      btn?.focus();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      pick(i + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      pick(i - 1);
    }
  }

  function outside(e: PointerEvent) {
    if (!open) return;
    const t = e.target as HTMLElement;
    if (t.closest(".view-pop") || t.closest(".view-btn")) return;
    open = false;
  }

  const thumbIndex = $derived(Math.max(0, VIEWS.findIndex((v) => v.id === current)));
</script>

<svelte:window onpointerdown={outside} onkeydown={onKey} onresize={() => (open = false)} />

<button
  bind:this={btn}
  class="icon-btn view-btn"
  class:on={open}
  title={open ? undefined : `View: ${VIEWS[thumbIndex].label} (tap, or press and slide)`}
  aria-label="Change view"
  aria-haspopup="true"
  aria-expanded={open}
  onpointerdown={onButtonDown}
  onkeydown={(e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      place();
      open = !open;
    }
  }}
>
  <Icon size={16} />
</button>

{#if open}
  <div class="view-pop" class:sliding style:left="{pos.left}px" style:top="{pos.top}px" role="dialog" aria-label="View">
    <div class="track" bind:this={track} onpointerdown={onTrackDown} role="radiogroup" aria-label="Views" tabindex="-1">
      <span class="rail" style:height="{STOP * (VIEWS.length - 1)}px" style:top="{STOP / 2}px"></span>
      <span class="thumb" style:transform="translateY({thumbIndex * STOP}px)"></span>
      {#each VIEWS as v, i (v.id)}
        {@const I = icons[v.id]}
        <div class="stop" class:on={v.id === current} style:height="{STOP}px" role="radio" aria-checked={v.id === current} tabindex="-1">
          <span class="dot"></span>
          <I size={15} />
          <span class="name">{v.label}</span>
          <kbd>⌃⇧{i + 1}</kbd>
        </div>
      {/each}
    </div>
    <div class="sep"></div>
    <div class="glabel">Group by</div>
    <div class="groups">
      {#each GROUPS as g (g.id)}
        <button class="chip" class:on={group === g.id} onclick={() => setGroup(g.id)}>
          {#if group === g.id}<Check size={12} />{/if}{g.label}
        </button>
      {/each}
    </div>
    <div class="foot">Remembered for this folder. Ctrl + mouse wheel also changes the view.</div>
  </div>
{/if}

<style>
  .view-pop {
    position: fixed;
    z-index: 60;
    width: 236px;
    padding: 6px;
    border-radius: var(--r-lg);
    background: var(--raised);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-pop);
    animation: pop 0.12s var(--ease);
    user-select: none;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
  .track {
    position: relative;
    cursor: ns-resize;
    touch-action: none;
  }
  .rail {
    position: absolute;
    left: 15px;
    width: 2px;
    border-radius: 1px;
    background: var(--line);
  }
  .thumb {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 34px;
    border-radius: var(--r-md);
    background: var(--sel);
    transition: transform 0.14s var(--ease);
  }
  .sliding .thumb {
    transition-duration: 0.06s;
  }
  .stop {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 8px 0 11px;
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  .stop.on {
    color: var(--text);
    font-weight: 600;
  }
  .stop:hover:not(.on) {
    color: var(--text);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--raised);
    border: 2px solid var(--line-strong, var(--text-3));
    flex: none;
  }
  .stop.on .dot {
    background: var(--ink);
    border-color: var(--ink);
  }
  .stop.on :global(svg) {
    color: var(--ink);
  }
  .name {
    flex: 1;
  }
  kbd {
    font-family: inherit;
    font-size: var(--t-xs);
    color: var(--text-3);
    font-weight: 400;
  }
  .sep {
    height: 1px;
    background: var(--line);
    margin: 6px 2px;
  }
  .glabel {
    font-size: var(--t-xs);
    color: var(--text-3);
    font-weight: 600;
    padding: 2px 6px 6px;
  }
  .groups {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 0 4px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 9px;
    border-radius: 12px;
    font-size: var(--t-sm);
    color: var(--text-2);
    background: var(--hover);
  }
  .chip:hover {
    color: var(--text);
  }
  .chip.on {
    background: var(--sel);
    color: var(--ink);
    font-weight: 600;
  }
  .foot {
    font-size: var(--t-xs);
    color: var(--text-3);
    padding: 8px 6px 2px;
    line-height: 1.35;
  }
</style>
