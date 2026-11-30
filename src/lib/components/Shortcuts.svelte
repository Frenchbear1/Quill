<script lang="ts">
  import { Plus, RotateCcw, X } from "@lucide/svelte";
  import { bindable, comboLabel, comboOf, commands, defaultKeys } from "../commands";
  import { saveSettings, settings, toast } from "../store.svelte";

  let filter = $state("");
  let recording = $state<string | null>(null);

  const list = $derived.by(() => {
    void settings.keymap;
    const live = new Map(commands().map((c) => [c.id, c.keys ?? []]));
    const q = filter.trim().toLowerCase();
    return bindable()
      .filter((c) => !q || c.title.toLowerCase().includes(q) || (live.get(c.id) ?? []).some((k) => comboLabel(k).toLowerCase().includes(q)))
      .map((c) => ({ id: c.id, title: c.title, keys: live.get(c.id) ?? [], changed: !!settings.keymap?.[c.id] }));
  });

  function setKeys(id: string, keys: string[]) {
    const map = { ...(settings.keymap ?? {}) };
    const def = defaultKeys(id);
    if (keys.length === def.length && keys.every((k, i) => k === def[i])) delete map[id];
    else map[id] = keys;
    settings.keymap = map;
    saveSettings();
  }

  function remove(id: string, key: string) {
    setKeys(
      id,
      (commands().find((c) => c.id === id)?.keys ?? []).filter((k) => k !== key),
    );
  }

  const modifierOnly = new Set(["control", "shift", "alt", "meta", "os"]);

  function capture(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (modifierOnly.has(e.key.toLowerCase())) return;
    const id = recording;
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      recording = null;
      return;
    }
    const combo = comboOf(e);
    // Plain letters would fire while you type to jump to a file; ask for a modifier.
    if (/^[a-z0-9]$/.test(combo) || combo === "space" || combo === "enter" || combo === "backspace") {
      toast("Add Ctrl or Alt to that key, so it doesn't clash with typing.");
      return;
    }
    // Take the combo away from any other command that had it.
    for (const c of commands()) {
      if (c.id !== id && c.keys?.includes(combo)) {
        setKeys(c.id, c.keys.filter((k) => k !== combo));
        toast(`${comboLabel(combo)} was moved from “${c.title}”`);
      }
    }
    const mine = commands().find((c) => c.id === id)?.keys ?? [];
    if (!mine.includes(combo)) setKeys(id, [...mine, combo]);
    recording = null;
  }

  function resetAll() {
    settings.keymap = {};
    saveSettings();
  }
</script>

<svelte:window onkeydowncapture={capture} />

<div class="bar">
  <input class="find" placeholder="Find a command or key" bind:value={filter} aria-label="Find a shortcut" />
  {#if Object.keys(settings.keymap ?? {}).length}
    <button class="btn" onclick={resetAll}><RotateCcw size={13} /> Reset all</button>
  {/if}
</div>

<div class="list">
  {#each list as c (c.id)}
    <div class="cmd" class:rec={recording === c.id}>
      <span class="title">{c.title}</span>
      <span class="keys">
        {#each c.keys as k (k)}
          <span class="key">
            {comboLabel(k)}
            <button class="x" aria-label="Remove {comboLabel(k)}" onclick={() => remove(c.id, k)}><X size={11} /></button>
          </span>
        {/each}
        {#if recording === c.id}
          <span class="key listening">Press keys… (Esc to stop)</span>
        {:else}
          <button class="add" title="Add a shortcut" aria-label="Add a shortcut for {c.title}" onclick={() => (recording = c.id)}><Plus size={13} /></button>
        {/if}
        {#if c.changed}
          <button class="add" title="Back to the default" aria-label="Reset {c.title}" onclick={() => setKeys(c.id, defaultKeys(c.id))}><RotateCcw size={12} /></button>
        {/if}
      </span>
    </div>
  {/each}
</div>

<style>
  .bar {
    display: flex;
    gap: 8px;
    margin-bottom: 8px;
  }
  .find {
    flex: 1;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--line);
    background: var(--surface);
  }
  .list {
    max-height: 340px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--r-md);
  }
  .cmd {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 34px;
    padding: 3px 8px 3px 12px;
  }
  .cmd + .cmd {
    border-top: 1px solid var(--line);
  }
  .cmd.rec {
    background: var(--sel);
  }
  .title {
    flex: 1;
    min-width: 0;
    font-size: var(--t-sm);
  }
  .keys {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 4px;
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 22px;
    padding: 0 3px 0 7px;
    border-radius: 5px;
    background: var(--hover);
    box-shadow: inset 0 -1px 0 var(--line);
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--text);
  }
  .key.listening {
    padding: 0 8px;
    color: var(--ink);
    background: var(--surface);
    box-shadow: inset 0 0 0 1.5px var(--ink);
  }
  .x,
  .add {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 4px;
    color: var(--text-3);
  }
  .add {
    width: 22px;
    height: 22px;
  }
  .x:hover,
  .add:hover {
    background: var(--sel);
    color: var(--text);
  }
</style>
