<script lang="ts">
  import { FolderOpen, RefreshCw } from "@lucide/svelte";
  import { api } from "../api";
  import { confirmDialog, refreshAll, saveSettings, settings, sys, toast, ui, type Settings } from "../store.svelte";
  import { applyTheme } from "../theme";
  import { loadPluginManifests, plugins } from "../plugins.svelte";
  import Modal from "./Modal.svelte";

  const accents = ["#5b47e6", "#2f6fd6", "#0f8b8d", "#1f8a56", "#c2571a", "#c4314b", "#a1459e"];

  function set<K extends keyof Settings>(key: K, value: Settings[K], reload = false) {
    settings[key] = value;
    saveSettings();
    applyTheme();
    if (reload) refreshAll();
    if (key === "learn" || key === "recentScope") {
      api.learningSettings(!settings.learn, settings.recentScope).catch((e) => toast(String(e), "error"));
    }
  }

  async function clearHistory() {
    const ok = await confirmDialog(
      "Clear history?",
      "Quill will forget what you've opened and the new files it noticed. Your files aren't touched.",
      "Clear history",
      true,
    );
    if (!ok) return;
    await api.clearHistory();
    refreshAll();
    toast("History cleared", "success");
  }
</script>

<Modal title="Settings" width={520} onclose={() => (ui.settings = false)}>
  <section>
    <h3>Look</h3>
    <div class="row">
      <span>Theme</span>
      <div class="seg">
        {#each [["system", "System"], ["light", "Light"], ["dark", "Dark"]] as [v, label]}
          <button class:on={settings.theme === v} onclick={() => set("theme", v as Settings["theme"])}>{label}</button>
        {/each}
      </div>
    </div>
    <div class="row">
      <span>Accent colour</span>
      <div class="swatches">
        <button class="sw system" class:on={settings.accent === "system"} title="Match Windows" aria-label="Match Windows accent" style:--c={sys.accent ?? "#5b47e6"} onclick={() => set("accent", "system")}>
          <span>Windows</span>
        </button>
        {#each accents as c}
          <button class="sw" class:on={settings.accent === c} aria-label="Accent {c}" style:--c={c} onclick={() => set("accent", c)}></button>
        {/each}
      </div>
    </div>
    <div class="row">
      <span>Spacing</span>
      <div class="seg">
        <button class:on={settings.density === "compact"} onclick={() => set("density", "compact")}>Compact</button>
        <button class:on={settings.density === "comfortable"} onclick={() => set("density", "comfortable")}>Comfortable</button>
      </div>
    </div>
    <div class="row">
      <span>Grid icon size</span>
      <input type="range" min="72" max="200" step="8" value={settings.gridSize} oninput={(e) => set("gridSize", Number(e.currentTarget.value))} />
    </div>
  </section>

  <section>
    <h3>Files</h3>
    <label class="toggle"><span>Show hidden items</span><input type="checkbox" checked={settings.showHidden} onchange={(e) => set("showHidden", e.currentTarget.checked, true)} /></label>
    <label class="toggle"><span>Show file extensions</span><input type="checkbox" checked={settings.showExtensions} onchange={(e) => set("showExtensions", e.currentTarget.checked)} /></label>
    <label class="toggle"><span>Keep folders above files</span><input type="checkbox" checked={settings.foldersFirst} onchange={(e) => set("foldersFirst", e.currentTarget.checked, true)} /></label>
    <label class="toggle"><span>Ask before moving items to the Recycle Bin</span><input type="checkbox" checked={settings.confirmDelete} onchange={(e) => set("confirmDelete", e.currentTarget.checked)} /></label>
    <label class="toggle"><span>Reopen my tabs when Quill starts</span><input type="checkbox" checked={settings.restoreTabs} onchange={(e) => set("restoreTabs", e.currentTarget.checked)} /></label>
  </section>

  <section>
    <h3>Recent and recommended</h3>
    <label class="toggle"><span>Learn from what I open</span><input type="checkbox" checked={settings.learn} onchange={(e) => set("learn", e.currentTarget.checked)} /></label>
    <div class="row">
      <span>Watch for new files in</span>
      <select class="field select" value={settings.recentScope} onchange={(e) => set("recentScope", e.currentTarget.value as Settings["recentScope"])}>
        <option value="folders">Downloads, Desktop and Documents</option>
        <option value="drives">Every drive</option>
        <option value="off">Nowhere</option>
      </select>
    </div>
    {#if sys.platform === "windows"}
      <label class="toggle"><span>Include files I open in other apps</span><input type="checkbox" checked={settings.recentFromWindows} onchange={(e) => set("recentFromWindows", e.currentTarget.checked, true)} /></label>
    {/if}
    <p class="note muted">This all stays in a small file on this computer and never goes online.</p>
    <div class="actions">
      <button class="btn" onclick={clearHistory}>Clear history</button>
    </div>
  </section>

  <section>
    <h3>Plugins</h3>
    {#if plugins.list.length}
      <ul class="plugins">
        {#each plugins.list as p}
          <li>
            <strong>{p.name}</strong>
            {#if p.version}<span class="muted">{p.version}</span>{/if}
            {#if p.description}<p class="muted">{p.description}</p>{/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">No plugins yet. Put a plugin folder in your plugins folder, then reload.</p>
    {/if}
    <div class="actions">
      <button class="btn" onclick={() => api.open(plugins.dir).catch((e) => toast(String(e), "error"))}><FolderOpen size={14} /> Open plugins folder</button>
      <button class="btn" onclick={async () => { await loadPluginManifests(); toast(`${plugins.list.length} plugins loaded`); }}><RefreshCw size={14} /> Reload plugins</button>
    </div>
  </section>

  <p class="about muted">Quill {sys.version}. Free and open source under the MIT License.</p>

  {#snippet footer()}
    <button class="btn primary" onclick={() => (ui.settings = false)}>Done</button>
  {/snippet}
</Modal>

<style>
  section + section {
    margin-top: 18px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  h3 {
    margin: 0 0 8px;
    font-size: var(--t-md);
    font-weight: 600;
  }
  .row,
  .toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 38px;
  }
  .toggle input {
    appearance: none;
    width: 38px;
    height: 20px;
    border-radius: 10px;
    background: var(--line-strong);
    position: relative;
    transition: background 0.15s;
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
  .toggle input:focus-visible {
    box-shadow: 0 0 0 2px var(--raised), 0 0 0 4px var(--ink);
  }
  .toggle input:checked {
    background: var(--ink);
  }
  .toggle input:checked::after {
    transform: translateX(18px);
  }
  .seg {
    display: flex;
    padding: 2px;
    border-radius: 8px;
    background: var(--surface-2);
    border: 1px solid var(--line);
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
  .swatches {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .sw {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--c);
    box-shadow: 0 0 0 2px var(--raised), 0 0 0 3px transparent;
  }
  .sw.on {
    box-shadow: 0 0 0 2px var(--raised), 0 0 0 4px var(--c);
  }
  .sw.system {
    width: auto;
    padding: 0 9px;
    border-radius: 11px;
    color: #fff;
    font-size: var(--t-xs);
    font-weight: 600;
  }
  input[type="range"] {
    accent-color: var(--ink);
    width: 180px;
  }
  .plugins {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .plugins p {
    margin: 2px 0 0;
    font-size: var(--t-sm);
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .actions .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .select {
    width: auto;
    max-width: 260px;
    padding: 0 6px;
  }
  .note {
    margin: 4px 0 10px;
    font-size: var(--t-sm);
  }
  .about {
    margin: 18px 0 0;
    font-size: var(--t-sm);
  }
</style>
