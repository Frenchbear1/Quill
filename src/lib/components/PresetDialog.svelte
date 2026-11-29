<script lang="ts">
  import { saveSettings, settings, ui, type TermPresetDraft } from "../store.svelte";
  import { hereFolder, loadShells, runPreset, terms } from "../term/terms.svelte";
  import Modal from "./Modal.svelte";

  let { draft }: { draft: TermPresetDraft } = $props();

  // svelte-ignore state_referenced_locally
  let p = $state({ ...draft });
  // svelte-ignore state_referenced_locally
  let fixed = $state(!!draft.folder);
  loadShells();

  const valid = $derived(p.name.trim() || p.command.trim());

  function save(run = false) {
    const out = {
      id: p.id,
      name: p.name.trim() || p.command.trim().split(/\s+/)[0],
      command: p.command.trim(),
      shell: p.shell,
      folder: fixed ? p.folder.trim() : "",
      admin: p.admin,
    };
    const i = settings.termPresets.findIndex((x) => x.id === out.id);
    if (i >= 0) settings.termPresets[i] = out;
    else settings.termPresets.push(out);
    saveSettings();
    ui.presetEdit = null;
    if (run) runPreset(out);
  }

  function remove() {
    settings.termPresets = settings.termPresets.filter((x) => x.id !== p.id);
    saveSettings();
    ui.presetEdit = null;
  }
</script>

<Modal title={draft.isNew ? "New preset" : "Edit preset"} width={480} onclose={() => (ui.presetEdit = null)}>
  <div class="form">
    <label>
      Command to run
      <input class="field mono" bind:value={p.command} placeholder="claude" spellcheck="false" data-autofocus onkeydown={(e) => e.key === "Enter" && valid && save()} />
      <span class="help">Leave empty to just open a shell.</span>
    </label>
    <label>
      Button name
      <input class="field" bind:value={p.name} placeholder={p.command.trim().split(/\s+/)[0] || "Claude"} spellcheck="false" />
    </label>
    <div class="row">
      <span class="lbl">Opens in</span>
      <div class="seg">
        <button class:on={!fixed} onclick={() => (fixed = false)}>The folder I'm in</button>
        <button class:on={fixed} onclick={() => { fixed = true; if (!p.folder) p.folder = hereFolder(); }}>Always the same folder</button>
      </div>
    </div>
    {#if fixed}
      <div class="folder">
        <input class="field mono" bind:value={p.folder} spellcheck="false" />
        <button class="btn" onclick={() => (p.folder = hereFolder())}>Use this folder</button>
      </div>
    {/if}
    <label>
      Shell
      <select class="field" bind:value={p.shell}>
        <option value="">Default ({terms.shells.find((s) => s.id === settings.term.shell)?.name ?? terms.shells[0]?.name ?? "automatic"})</option>
        {#each terms.shells as s}<option value={s.id}>{s.name}</option>{/each}
      </select>
    </label>
    <label class="toggle">
      <span>
        Run as administrator
        <span class="help">Opens in its own window after Windows asks for permission.</span>
      </span>
      <input type="checkbox" bind:checked={p.admin} />
    </label>
  </div>
  {#snippet footer()}
    {#if !draft.isNew}<button class="btn danger left" onclick={remove}>Delete</button>{/if}
    <button class="btn" onclick={() => (ui.presetEdit = null)}>Cancel</button>
    <button class="btn" disabled={!valid} onclick={() => save(true)}>Save and run</button>
    <button class="btn primary" disabled={!valid} onclick={() => save()}>Save</button>
  {/snippet}
</Modal>

<style>
  .form {
    display: grid;
    gap: 14px;
  }
  label {
    display: grid;
    gap: 5px;
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  .mono {
    font-family: var(--mono);
  }
  .help {
    display: block;
    color: var(--text-3);
    font-size: var(--t-xs);
  }
  .row {
    display: grid;
    gap: 6px;
  }
  .lbl {
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  .seg {
    display: flex;
    padding: 2px;
    border-radius: 8px;
    background: var(--surface-2);
    border: 1px solid var(--line);
    width: max-content;
  }
  .seg button {
    padding: 4px 12px;
    border-radius: 6px;
    color: var(--text-2);
  }
  .seg button.on {
    background: var(--raised);
    color: var(--text);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.12);
    font-weight: 600;
  }
  .folder {
    display: flex;
    gap: 8px;
  }
  .toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    color: var(--text);
    font-size: var(--t-md);
  }
  .toggle input {
    appearance: none;
    width: 38px;
    height: 20px;
    border-radius: 10px;
    background: var(--line-strong);
    position: relative;
    flex: none;
  }
  .toggle input::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #fff;
    transition: transform 0.15s var(--ease);
  }
  .toggle input:checked {
    background: var(--danger);
  }
  .toggle input:checked::after {
    transform: translateX(18px);
  }
  .left {
    margin-right: auto;
  }
</style>
