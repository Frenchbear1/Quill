<script lang="ts">
  import { X, EyeOff } from "@lucide/svelte";
  import { api } from "../api";
  import { count, size } from "../fmt";
  import { jobs, settings, type Tab } from "../store.svelte";
  import { toggleHidden } from "../actions";

  let { tab }: { tab: Tab } = $props();

  const sel = $derived(tab.selectedEntries());
  const selBytes = $derived(sel.reduce((a, e) => a + (e.d ? 0 : e.s), 0));
  const shown = $derived(tab.visible.length);
  const total = $derived(tab.entries.length);
</script>

<footer class="status">
  <div class="left num">
    {#if tab.path === "quill:home" && !tab.search}
      <span></span>
    {:else if tab.search}
      <span>{count(total, "result")}{tab.search.running ? ` so far, ${tab.search.scanned.toLocaleString()} items checked` : ""}</span>
    {:else if tab.filter && shown !== total}
      <span>{shown.toLocaleString()} of {count(total, "item")}</span>
    {:else}
      <span>{count(total, "item")}</span>
    {/if}
    {#if sel.length}
      <span class="sep"></span>
      <span>{count(sel.length, "item")} selected{selBytes ? `, ${size(selBytes)}` : ""}</span>
    {/if}
  </div>

  <div class="right">
    {#each jobs as job (job.id)}
      <div class="job" title={job.current}>
        <span class="job-label">{job.phase === "scan" ? "Preparing…" : job.label}</span>
        <span class="meter"><span style:width="{job.total ? (job.done / job.total) * 100 : 0}%"></span></span>
        {#if job.total}<span class="num muted">{size(job.done)} of {size(job.total)}</span>{/if}
        <button class="cancel" aria-label="Cancel" title="Cancel" onclick={() => api.cancel(job.id)}><X size={12} /></button>
      </div>
    {/each}
    {#if settings.showHidden}
      <button class="pill" onclick={toggleHidden} title="Hidden items are showing. Click to hide them (Ctrl+H).">
        <EyeOff size={12} /> Hidden items shown
      </button>
    {/if}
  </div>
</footer>

<style>
  .status {
    height: 28px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 12px;
    font-size: var(--t-sm);
    color: var(--text-2);
    background: var(--surface);
    border-top: 1px solid var(--line);
    flex: none;
  }
  .left,
  .right {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    white-space: nowrap;
  }
  .sep {
    width: 1px;
    height: 12px;
    background: var(--line-strong);
  }
  .job {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .job-label {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meter {
    width: 120px;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .meter span {
    display: block;
    height: 100%;
    background: var(--ink);
    transition: width 0.15s linear;
  }
  .cancel {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 4px;
  }
  .cancel:hover {
    background: var(--hover);
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border-radius: 10px;
    color: var(--text-2);
  }
  .pill:hover {
    background: var(--hover);
  }
</style>
