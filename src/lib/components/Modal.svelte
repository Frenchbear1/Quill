<script lang="ts">
  import { X } from "@lucide/svelte";
  import type { Snippet } from "svelte";

  let {
    title,
    width = 440,
    onclose,
    children,
    footer,
  }: {
    title: string;
    width?: number;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
  } = $props();

  let box: HTMLDivElement | undefined = $state();

  $effect(() => {
    const prev = document.activeElement as HTMLElement | null;
    // In order of preference: a marked element, a text box you can see without
    // scrolling, the main button, then anything (not the close button first).
    const body = box?.querySelector<HTMLElement>(".body");
    const bottom = body?.getBoundingClientRect().bottom ?? 0;
    const field = [...(body?.querySelectorAll<HTMLElement>("input:not([type]), input[type=text], input[type=search], textarea") ?? [])].find(
      (el) => el.getBoundingClientRect().bottom <= bottom,
    );
    const first =
      box?.querySelector<HTMLElement>("[data-autofocus]") ?? field ?? box?.querySelector<HTMLElement>(".btn.primary") ?? box?.querySelector<HTMLElement>("button");
    first?.focus();
    return () => prev?.focus?.();
  });

  function onKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      onclose();
    }
    if (e.key === "Tab" && box) {
      const f = [...box.querySelectorAll<HTMLElement>("button, input, select, textarea, [tabindex]:not([tabindex='-1'])")].filter((n) => !(n as HTMLButtonElement).disabled);
      if (!f.length) return;
      const i = f.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey && i <= 0) {
        e.preventDefault();
        f[f.length - 1].focus();
      } else if (!e.shiftKey && i === f.length - 1) {
        e.preventDefault();
        f[0].focus();
      }
    }
  }
</script>

<div class="scrim" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" style:width="{width}px" bind:this={box} onkeydown={onKey}>
    <header>
      <h2>{title}</h2>
      <button class="icon-btn" aria-label="Close" onclick={onclose}><X size={16} /></button>
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 80;
    display: grid;
    place-items: center;
    background: var(--scrim);
    animation: fade 0.12s;
  }
  .dialog {
    max-width: calc(100vw - 32px);
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: var(--shadow-pop);
    animation: rise 0.16s var(--ease);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 12px 4px 20px;
  }
  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 600;
    letter-spacing: -0.01em;
  }
  .body {
    padding: 8px 20px 16px;
    overflow-y: auto;
    min-height: 0;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 14px 20px;
    background: var(--surface-2);
    border-top: 1px solid var(--line);
    border-radius: 0 0 12px 12px;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.99);
    }
  }
</style>
