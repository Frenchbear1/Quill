<script lang="ts">
  // One button for Back, Forward, Up and Refresh. Tap it to slide them out
  // (tap again or anywhere else to tuck them away), or press, slide onto one
  // and let go to use it straight away.
  import { ArrowLeft, ArrowRight, ArrowUp, RotateCw, LoaderCircle, ArrowLeftRight } from "@lucide/svelte";
  import { dirname } from "../fmt";
  import { type Tab } from "../store.svelte";
  import { goUp } from "../actions";

  let { tab }: { tab: Tab } = $props();

  let open = $state(false);
  let hot = $state(-1); // the action under the finger while sliding
  let wrap: HTMLDivElement | undefined = $state();
  let idle: ReturnType<typeof setTimeout> | undefined;

  const actions = $derived([
    { label: "Back", keys: "Alt+Left", Icon: ArrowLeft, ok: tab.back.length > 0, run: () => tab.goBack() },
    { label: "Forward", keys: "Alt+Right", Icon: ArrowRight, ok: tab.forward.length > 0, run: () => tab.goForward() },
    { label: "Up", keys: "Alt+Up", Icon: ArrowUp, ok: !tab.virtual && !!(tab.search || dirname(tab.path)), run: () => goUp(tab) },
    { label: "Refresh", keys: "F5", Icon: RotateCw, ok: true, run: () => tab.load() },
  ]);

  // Tuck the buttons away a few seconds after you stop using them.
  function keepOpen() {
    clearTimeout(idle);
    idle = setTimeout(() => (open = false), 4000);
  }

  function actionAt(x: number, y: number) {
    const el = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-nav]");
    return el ? Number(el.dataset.nav) : -1;
  }

  function onDown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const x0 = e.clientX;
    const wasOpen = open;
    let slid = false;
    open = true;
    clearTimeout(idle);
    const move = (ev: PointerEvent) => {
      if (!slid && Math.abs(ev.clientX - x0) < 8) return;
      slid = true;
      hot = actionAt(ev.clientX, ev.clientY);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (slid) {
        const a = actions[hot];
        if (a?.ok) a.run();
        hot = -1;
        open = false;
      } else if (wasOpen) {
        open = false;
      } else keepOpen();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function use(i: number) {
    const a = actions[i];
    if (a.ok) a.run();
    keepOpen();
  }

  function outside(e: PointerEvent) {
    if (open && wrap && !wrap.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onpointerdown={outside} />

<div class="navwrap" class:open bind:this={wrap}>
  <button
    class="icon-btn main"
    class:on={open}
    aria-label="Navigation"
    aria-expanded={open}
    onpointerdown={onDown}
    onkeydown={(e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        open = !open;
        if (open) keepOpen();
      }
    }}
  >
    {#if tab.loading}<span class="spin"><LoaderCircle size={16} /></span>{:else}<ArrowLeftRight size={16} />{/if}
  </button>
  <div class="tray" aria-hidden={!open}>
    {#each actions as a, i (a.label)}
      {@const I = a.Icon}
      <button
        class="icon-btn"
        class:hot={hot === i}
        data-nav={i}
        tabindex={open ? 0 : -1}
        title="{a.label} ({a.keys})"
        aria-label={a.label}
        disabled={!a.ok}
        onclick={() => use(i)}
      >
        {#if a.label === "Refresh" && tab.loading}<span class="spin"><LoaderCircle size={15} /></span>{:else}<I size={16} />{/if}
      </button>
    {/each}
  </div>
</div>

<style>
  .navwrap {
    position: relative;
    display: flex;
    align-items: center;
    flex: none;
    z-index: 5;
  }
  .tray {
    position: absolute;
    left: calc(100% + 2px);
    top: 50%;
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: var(--r-lg);
    background: var(--raised);
    box-shadow: var(--shadow-pop);
    border: 1px solid var(--line);
    transform: translate(-12px, -50%) scaleX(0.6);
    transform-origin: left center;
    opacity: 0;
    pointer-events: none;
    transition:
      transform 0.16s var(--ease),
      opacity 0.12s var(--ease);
  }
  .open .tray {
    transform: translate(0, -50%);
    opacity: 1;
    pointer-events: auto;
  }
  .tray .icon-btn.hot:not(:disabled) {
    background: var(--sel);
    color: var(--ink);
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
  @media (prefers-reduced-motion: reduce) {
    .tray {
      transition: none;
    }
  }
</style>
