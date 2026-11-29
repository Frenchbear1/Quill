<script lang="ts">
  import { api } from "../api";
  import { basename, extOf, stem } from "../fmt";
  import { pushUndo, refreshAll, toast, ui } from "../store.svelte";
  import Modal from "./Modal.svelte";

  let { paths }: { paths: string[] } = $props();

  let find = $state("");
  let replace = $state("");
  let regex = $state(false);
  let matchCase = $state(false);
  let template = $state("");
  let start = $state(1);
  let casing = $state<"keep" | "lower" | "upper" | "title">("keep");
  let busy = $state(false);

  const names = $derived(paths.map(basename));

  function apply(name: string, i: number): string {
    const ext = extOf(name);
    let base = ext ? stem(name) : name;
    if (find) {
      try {
        const flags = matchCase ? "g" : "gi";
        const re = regex ? new RegExp(find, flags) : new RegExp(find.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), flags);
        base = base.replace(re, replace);
      } catch {
        /* invalid regex: leave unchanged */
      }
    }
    if (template.trim()) {
      const n = start + i;
      const width = String(start + paths.length - 1).length;
      base = template
        .replaceAll("{name}", base)
        .replace(/\{n+\}/g, (m) => String(n).padStart(Math.max(m.length - 2, width), "0"))
        .replaceAll("{n}", String(n));
    }
    if (casing === "lower") base = base.toLowerCase();
    if (casing === "upper") base = base.toUpperCase();
    if (casing === "title") base = base.toLowerCase().replace(/(^|[\s_-])(\p{L})/gu, (_, a, b) => a + b.toUpperCase());
    return ext ? `${base}.${ext}` : base;
  }

  const preview = $derived(names.map((n, i) => ({ from: n, to: apply(n, i) })));
  const changed = $derived(preview.filter((p) => p.from !== p.to).length);
  const dupes = $derived(new Set(preview.map((p) => p.to.toLowerCase())).size !== preview.length);

  async function run() {
    busy = true;
    const pairs = paths.map((p, i) => [p, preview[i].to] as [string, string]).filter(([, to], i) => to !== names[i]);
    const res = await api.bulkRename(pairs);
    busy = false;
    if (res.done.length) {
      const done = res.done;
      pushUndo("rename", async () => {
        await api.bulkRename(done.map(([from, to]) => [to, basename(from)]));
      });
    }
    if (res.errors.length) toast(res.errors.slice(0, 3).join("\n"), "error");
    else toast(`Renamed ${res.done.length} items`, "success");
    ui.bulkRename = null;
    refreshAll();
  }
</script>

<Modal title="Rename {paths.length} items" width={620} onclose={() => (ui.bulkRename = null)}>
  <div class="form">
    <label>Find <input class="field" bind:value={find} placeholder="Text to replace" spellcheck="false" /></label>
    <label>Replace with <input class="field" bind:value={replace} spellcheck="false" /></label>
    <div class="row">
      <label class="check"><input type="checkbox" bind:checked={regex} /> Regular expression</label>
      <label class="check"><input type="checkbox" bind:checked={matchCase} /> Match case</label>
    </div>
    <label>
      New name pattern
      <input class="field" bind:value={template} placeholder="e.g. Trip {'{nnn}'} or {'{name}'} - edited" spellcheck="false" />
      <span class="help">Use {"{name}"} for the current name and {"{n}"} or {"{nnn}"} for a number.</span>
    </label>
    <div class="row">
      <label>Start at <input class="field small" type="number" bind:value={start} /></label>
      <label>
        Letter case
        <select class="field" bind:value={casing}>
          <option value="keep">Keep as is</option>
          <option value="lower">lowercase</option>
          <option value="upper">UPPERCASE</option>
          <option value="title">Title Case</option>
        </select>
      </label>
    </div>
  </div>

  <div class="table" role="table">
    {#each preview as p}
      <div class="tr" class:same={p.from === p.to} role="row">
        <span title={p.from}>{p.from}</span>
        <span class="to" title={p.to}>{p.to}</span>
      </div>
    {/each}
  </div>
  {#if dupes}<p class="warn">Some new names are the same. Add {"{n}"} to the pattern to number them.</p>{/if}

  {#snippet footer()}
    <button class="btn" onclick={() => (ui.bulkRename = null)}>Cancel</button>
    <button class="btn primary" disabled={!changed || dupes || busy} onclick={run}>
      {busy ? "Renaming…" : `Rename ${changed} ${changed === 1 ? "item" : "items"}`}
    </button>
  {/snippet}
</Modal>

<style>
  .form {
    display: grid;
    gap: 10px;
  }
  label {
    display: grid;
    gap: 4px;
    color: var(--text-2);
    font-size: var(--t-sm);
    flex: 1;
  }
  .row {
    display: flex;
    gap: 12px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .small {
    width: 90px;
  }
  .help {
    color: var(--text-3);
  }
  .table {
    margin-top: 14px;
    max-height: 220px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--r-md);
  }
  .tr {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    padding: 5px 10px;
    font-size: var(--t-sm);
  }
  .tr + .tr {
    border-top: 1px solid var(--line);
  }
  .tr span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .to {
    color: var(--ink);
    font-weight: 600;
  }
  .same .to {
    color: var(--text-3);
    font-weight: 400;
  }
  .warn {
    color: var(--danger);
    font-size: var(--t-sm);
    margin: 8px 0 0;
  }
  select.field {
    padding: 0 6px;
  }
</style>
