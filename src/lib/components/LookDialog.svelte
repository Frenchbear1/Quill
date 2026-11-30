<script lang="ts">
  import { Check } from "@lucide/svelte";
  import { untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import FileIcon from "./FileIcon.svelte";
  import { EMOJIS, lookFor, setLook, SWATCHES } from "../looks.svelte";
  import { basename } from "../fmt";
  import { ui } from "../store.svelte";
  import { api } from "../api";

  let { paths }: { paths: string[] } = $props();

  const first = lookFor(untrack(() => paths[0]));
  let color = $state(first?.color ?? "");
  let emoji = $state(first?.emoji ?? "");
  let custom: HTMLInputElement | undefined = $state();
  let dir = $state(true);

  $effect(() => {
    api.stat(paths[0]).then((e) => (dir = e.isDir)).catch(() => {});
  });

  const close = () => (ui.looks = null);

  function apply() {
    setLook(paths, { color, emoji: [...emoji].slice(0, 2).join("") });
    close();
  }

  function reset() {
    setLook(paths, null);
    close();
  }
</script>

<Modal title={paths.length > 1 ? `Customize ${paths.length} icons` : `Customize “${basename(paths[0])}”`} width={420} onclose={close}>
  <div class="preview">
    <FileIcon name={basename(paths[0])} {dir} size={64} look={{ color, emoji }} />
  </div>

  <div class="label">Colour</div>
  <div class="swatches">
    <button class="sw none" class:on={!color} title="Default" aria-label="Default colour" onclick={() => (color = "")}>
      {#if !color}<Check size={14} />{/if}
    </button>
    {#each SWATCHES as c}
      <button class="sw" class:on={color === c} style:background={c} aria-label="Colour {c}" onclick={() => (color = c)}>
        {#if color === c}<Check size={14} color="#fff" />{/if}
      </button>
    {/each}
    <button class="sw pick" title="Any colour" aria-label="Pick any colour" onclick={() => custom?.click()}>+</button>
    <input bind:this={custom} type="color" class="hidden-input" value={color || "#6e56cf"} oninput={(e) => (color = e.currentTarget.value)} />
  </div>

  <div class="label">Badge</div>
  <div class="emojis">
    <button class="em none" class:on={!emoji} onclick={() => (emoji = "")}>None</button>
    {#each EMOJIS as em}
      <button class="em" class:on={emoji === em} onclick={() => (emoji = em)}>{em}</button>
    {/each}
    <input class="em-input" placeholder="Any emoji" maxlength="8" bind:value={emoji} aria-label="Any emoji" />
  </div>

  {#snippet footer()}
    <button class="btn" onclick={reset}>Reset</button>
    <span class="grow"></span>
    <button class="btn" onclick={close}>Cancel</button>
    <button class="btn primary" data-autofocus onclick={apply}>Apply</button>
  {/snippet}
</Modal>


<style>
  .preview {
    display: grid;
    place-items: center;
    padding: 10px 0 16px;
  }
  .label {
    font-size: var(--t-sm);
    font-weight: 600;
    color: var(--text-2);
    margin: 4px 0 8px;
  }
  .swatches,
  .emojis {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 14px;
  }
  .sw {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.12);
  }
  .sw.on {
    outline: 2px solid var(--ink);
    outline-offset: 2px;
  }
  .sw.none {
    background: var(--hover);
    color: var(--text-2);
  }
  .sw.pick {
    background: conic-gradient(#e5484d, #f5b800, #30a46c, #0090ff, #6e56cf, #d6409f, #e5484d);
    color: #fff;
    font-weight: 700;
    text-shadow: 0 0 2px #000;
  }
  .hidden-input {
    position: absolute;
    opacity: 0;
    width: 0;
    height: 0;
    pointer-events: none;
  }
  .em {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    font-size: 18px;
    background: var(--hover);
  }
  .em.none {
    width: auto;
    padding: 0 10px;
    font-size: var(--t-sm);
    color: var(--text-2);
  }
  .em.on {
    background: var(--sel);
    box-shadow: inset 0 0 0 1.5px var(--ink);
  }
  .em-input {
    width: 96px;
    height: 32px;
    padding: 0 8px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface);
  }
  .grow {
    flex: 1;
  }
</style>
