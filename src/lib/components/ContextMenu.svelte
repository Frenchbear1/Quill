<script lang="ts">
  import { Check, ChevronRight, LoaderCircle } from "@lucide/svelte";
  import { ui, type MenuItem } from "../store.svelte";
  import { tick } from "svelte";
  import Self from "./ContextMenu.svelte";

  let {
    items,
    x,
    y,
    depth = 0,
    onclose,
    parentRect = null,
  }: {
    items: MenuItem[];
    x: number;
    y: number;
    depth?: number;
    onclose: () => void;
    parentRect?: DOMRect | null;
  } = $props();

  let el: HTMLDivElement | undefined = $state();
  let pos = $state({ left: 0, top: 0 });
  let active = $state(-1);
  let open = $state<{ index: number; items: MenuItem[] | null; rect: DOMRect } | null>(null);
  let hoverTimer: ReturnType<typeof setTimeout>;
  let broken = $state(new Set<number>());

  // Keep the menu on screen; flip submenus to the left when needed.
  $effect(() => {
    void items;
    tick().then(() => {
      if (!el) return;
      const r = el.getBoundingClientRect();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      let left = x;
      let top = y;
      if (parentRect) {
        left = parentRect.right - 4;
        top = parentRect.top - 5;
        if (left + r.width > vw - 4) left = parentRect.left - r.width + 4;
      } else if (left + r.width > vw - 4) left = Math.max(4, vw - r.width - 4);
      if (top + r.height > vh - 4) top = Math.max(4, vh - r.height - 4);
      pos = { left, top };
      if (depth === 0) el.focus();
    });
  });

  async function openSub(i: number, target: HTMLElement) {
    const item = items[i];
    if (item === "-" || !item.submenu) {
      open = null;
      return;
    }
    if (open?.index === i) return;
    const rect = target.getBoundingClientRect();
    if (Array.isArray(item.submenu)) open = { index: i, items: item.submenu, rect };
    else {
      open = { index: i, items: null, rect };
      const loaded = await item.submenu();
      if (open?.index === i) open = { index: i, items: loaded, rect };
    }
  }

  function enter(i: number, e: MouseEvent) {
    active = i;
    clearTimeout(hoverTimer);
    const target = e.currentTarget as HTMLElement;
    hoverTimer = setTimeout(() => openSub(i, target), 160);
  }

  function choose(i: number, e: MouseEvent | KeyboardEvent) {
    const item = items[i];
    if (item === "-" || item.disabled) return;
    if (item.submenu) {
      openSub(i, (e.currentTarget as HTMLElement) ?? el!.querySelectorAll<HTMLElement>(".mi")[i]);
      return;
    }
    onclose();
    item.run?.();
  }

  const selectable = $derived(items.map((it, i) => (it !== "-" && !it.disabled ? i : -1)).filter((i) => i >= 0));

  function onKey(e: KeyboardEvent) {
    if (open && open.items && e.key !== "Escape" && e.key !== "ArrowLeft") return;
    e.stopPropagation();
    const pos = selectable.indexOf(active);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      active = selectable[(pos + 1) % selectable.length];
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      active = selectable[(pos - 1 + selectable.length) % selectable.length];
    } else if (e.key === "ArrowRight" && active >= 0) {
      e.preventDefault();
      const node = el?.querySelector<HTMLElement>(`[data-i="${active}"]`);
      if (node) openSub(active, node);
    } else if (e.key === "ArrowLeft" && depth > 0) {
      e.preventDefault();
      onclose();
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (active >= 0) {
        const node = el?.querySelector<HTMLElement>(`[data-i="${active}"]`);
        const item = items[active];
        if (item !== "-" && item.submenu && node) openSub(active, node);
        else choose(active, e);
      }
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (open) open = null;
      else ui.menu = null;
    }
  }
</script>

<div
  class="menu"
  bind:this={el}
  role="menu"
  tabindex="-1"
  style:left="{pos.left}px"
  style:top="{pos.top}px"
  onkeydown={onKey}
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each items as item, i}
    {#if item === "-"}
      <div class="sep" role="separator"></div>
    {:else}
      <button
        class="mi"
        class:active={active === i}
        class:danger={item.danger}
        class:bold={item.bold}
        class:open={open?.index === i}
        disabled={item.disabled}
        role="menuitem"
        data-i={i}
        onmouseenter={(e) => enter(i, e)}
        onclick={(e) => choose(i, e)}
      >
        <span class="ico">
          {#if item.checked}
            <Check size={14} />
          {:else if item.iconUrl && !broken.has(i)}
            <img src={item.iconUrl} alt="" width="16" height="16" onerror={() => (broken = new Set([...broken, i]))} />
          {:else if item.icon}
            {@const Icon = item.icon}
            <Icon size={15} />
          {/if}
        </span>
        <span class="lbl">{item.label}</span>
        {#if item.shortcut}<span class="sc">{item.shortcut}</span>{/if}
        {#if item.submenu}<ChevronRight size={14} class="arrow" />{/if}
      </button>
    {/if}
  {/each}
</div>

{#if open}
  {#if open.items}
    <Self items={open.items} x={0} y={0} depth={depth + 1} parentRect={open.rect} onclose={() => { open = null; onclose(); }} />
  {:else}
    <div class="menu loading" style:left="{open.rect.right - 4}px" style:top="{open.rect.top - 5}px">
      <span class="spin"><LoaderCircle size={14} /></span> Finding apps…
    </div>
  {/if}
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 100;
    min-width: 220px;
    max-width: 360px;
    max-height: calc(100vh - 8px);
    overflow-y: auto;
    padding: 4px;
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: var(--r-lg);
    box-shadow: var(--shadow-pop);
    animation: pop 0.11s var(--ease);
    transform-origin: top left;
  }
  :global(:root.mica) .menu {
    background: color-mix(in srgb, var(--raised) 92%, transparent);
    backdrop-filter: blur(24px) saturate(1.4);
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.97) translateY(-2px);
    }
  }
  .sep {
    height: 1px;
    margin: 4px 8px;
    background: var(--line);
  }
  .mi {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 32px;
    padding: 0 10px 0 8px;
    border-radius: var(--r-md);
    text-align: left;
    white-space: nowrap;
  }
  .mi:disabled {
    color: var(--text-3);
  }
  .mi.active:not(:disabled),
  .mi.open {
    background: var(--hover);
  }
  .mi.bold .lbl {
    font-weight: 600;
  }
  .mi.danger.active {
    color: var(--danger);
  }
  .ico {
    width: 18px;
    display: grid;
    place-items: center;
    color: var(--text-2);
    flex: none;
  }
  .ico img {
    display: block;
    object-fit: contain;
  }
  .lbl {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sc {
    color: var(--text-3);
    font-size: var(--t-xs);
    margin-left: 18px;
  }
  .mi :global(.arrow) {
    color: var(--text-3);
    margin-right: -4px;
  }
  .loading {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    color: var(--text-2);
    min-width: 0;
  }
  .spin {
    display: grid;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
