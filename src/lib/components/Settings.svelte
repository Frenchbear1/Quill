<script lang="ts">
  import { FolderOpen, RefreshCw } from "@lucide/svelte";
  import { api } from "../api";
  import { applyViewEverywhere, groupFor, viewFor } from "../store.svelte";
  import { SWATCHES } from "../looks.svelte";
  import { resetSide } from "../sidebar.svelte";
  import { isWindows } from "../api";
  import { activeTab, confirmDialog, refreshAll, saveSettings, settings, sys, toast, ui, type Settings, type TermSettings } from "../store.svelte";
  import { loadShells, terms } from "../term/terms.svelte";
  import { size as fmtSize } from "../fmt";
  import { applyTheme } from "../theme";
  import { loadPluginManifests, plugins } from "../plugins.svelte";
  import Modal from "./Modal.svelte";
  import Shortcuts from "./Shortcuts.svelte";
  import { proj, saveConfig, loadConfig as loadProjects } from "../projects/store.svelte";
  loadProjects();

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

  loadShells();

  let defaultApp = $state({ supported: false, enabled: false });
  api.defaultAppStatus().then((d) => (defaultApp = d)).catch(() => {});
  async function setDefault(on: boolean) {
    try {
      await api.setDefaultApp(on);
      defaultApp.enabled = on;
      toast(on ? "Folders will now open in Quill" : "Folders will open in File Explorer again", "success");
    } catch (e) {
      toast(String(e), "error");
      defaultApp = await api.defaultAppStatus();
    }
  }

  function setTerm<K extends keyof TermSettings>(key: K, value: TermSettings[K]) {
    settings.term[key] = value;
    saveSettings();
  }

  async function reindex(enabled = settings.contentSearch) {
    settings.contentSearch = enabled;
    saveSettings();
    try {
      ui.index.roots = await api.indexConfigure(settings.contentSearch, settings.searchFolders);
    } catch (e) {
      toast(String(e), "error");
    }
  }

  function addSearchFolder() {
    const t = activeTab();
    if (!t || t.virtual || t.search) {
      toast("Open the folder you want to add first, then come back here.");
      return;
    }
    if (!settings.searchFolders.includes(t.path)) settings.searchFolders.push(t.path);
    reindex();
  }

  function removeSearchFolder(path: string) {
    settings.searchFolders = settings.searchFolders.filter((p) => p !== path);
    reindex();
  }

  const termThemes: [TermSettings["theme"], string, string][] = [
    ["quill", "Quill", "linear-gradient(135deg, #ffffff 50%, #1b1a23 50%)"],
    ["midnight", "Midnight", "#0e0f16"],
    ["ocean", "Ocean", "#0b1d2a"],
    ["ember", "Ember", "#1b1412"],
    ["paper", "Paper", "#ffffff"],
  ];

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
      <div class="spacing">
        <span class="end">Super slim</span>
        <input
          type="range"
          min="0"
          max="100"
          step="1"
          value={settings.spacing ?? 75}
          aria-label="Spacing"
          oninput={(e) => { settings.spacing = Number(e.currentTarget.value); applyTheme(); }}
          onchange={() => saveSettings()}
          ondblclick={() => { set("spacing", 75); applyTheme(); }}
          title="Double-click for the default"
        />
        <span class="end">Roomy</span>
      </div>
    </div>
    <div class="row">
      <span>Back, forward, up, refresh</span>
      <div class="seg">
        <button class:on={(settings.navStyle ?? "one") === "one"} onclick={() => set("navStyle", "one")}>One button</button>
        <button class:on={settings.navStyle === "all"} onclick={() => set("navStyle", "all")}>Always show</button>
      </div>
    </div>
    <div class="row">
      <span>Icons</span>
      <div class="seg">
        <button class:on={(settings.iconStyle ?? "quill") === "quill"} onclick={() => set("iconStyle", "quill")}>Quill</button>
        {#if isWindows}<button class:on={settings.iconStyle === "windows"} onclick={() => set("iconStyle", "windows")}>Windows</button>{/if}
        <button class:on={settings.iconStyle === "simple"} onclick={() => set("iconStyle", "simple")}>Simple</button>
      </div>
    </div>
    <div class="row">
      <span>Folder colour</span>
      <div class="swatches">
        <button class="sw def" class:on={!settings.folderColor} title="Theme colour" aria-label="Theme colour" onclick={() => set("folderColor", "")}></button>
        {#each SWATCHES as c}
          <button class="sw" class:on={settings.folderColor === c} style:background={c} aria-label="Folder colour {c}" onclick={() => set("folderColor", c)}></button>
        {/each}
      </div>
    </div>
    <p class="note muted">To colour one file or folder or give it a badge, right-click it and choose Customize icon.</p>
    <div class="row">
      <span>Sidebar</span>
      <button class="btn" onclick={resetSide}>Reset the sidebar</button>
    </div>
    <p class="note muted">Right-click the sidebar to add groups or bring back hidden items. Drag items and group headings to rearrange them, and click a heading to fold it.</p>
    <div class="row">
      <span>Views</span>
      <button class="btn" onclick={() => { applyViewEverywhere(viewFor(activeTab().path), groupFor(activeTab().path)); toast("Every folder now uses this view"); }}>Use this view in every folder</button>
    </div>
    <p class="note muted">Each folder remembers its own view and grouping. This makes the current folder's the default and resets the rest.</p>
  </section>

  <section>
    <h3>Files</h3>
    <label class="toggle"><span>Show hidden items</span><input type="checkbox" checked={settings.showHidden} onchange={(e) => set("showHidden", e.currentTarget.checked, true)} /></label>
    <label class="toggle"><span>Show file extensions</span><input type="checkbox" checked={settings.showExtensions} onchange={(e) => set("showExtensions", e.currentTarget.checked)} /></label>
    <label class="toggle"><span>Keep folders above files</span><input type="checkbox" checked={settings.foldersFirst} onchange={(e) => set("foldersFirst", e.currentTarget.checked, true)} /></label>
    <label class="toggle"><span>Ask before moving items to the Recycle Bin</span><input type="checkbox" checked={settings.confirmDelete} onchange={(e) => set("confirmDelete", e.currentTarget.checked)} /></label>
    <label class="toggle"><span>Reopen my tabs when Quill starts</span><input type="checkbox" checked={settings.restoreTabs} onchange={(e) => set("restoreTabs", e.currentTarget.checked)} /></label>
  </section>

  {#if defaultApp.supported}
    <section>
      <h3>Default file manager</h3>
      <label class="toggle"><span>Open folders in Quill instead of File Explorer</span><input type="checkbox" checked={defaultApp.enabled} onchange={(e) => setDefault(e.currentTarget.checked)} /></label>
      <p class="note muted">
        Folders and drives you double-click, Win+E and the File Explorer button will open in Quill. Special places like
        Control Panel and the Recycle Bin still open in Explorer, and Windows' own save and open boxes don't change.
        Turn this off any time; uninstalling Quill turns it off too. If you use the portable version, turn it off before
        moving or deleting Quill.
      </p>
    </section>
  {/if}

  <section>
    <h3>Search inside files</h3>
    <label class="toggle"><span>Let search look inside documents</span><input type="checkbox" checked={settings.contentSearch} onchange={(e) => reindex(e.currentTarget.checked)} /></label>
    {#if settings.contentSearch}
      <p class="note muted">
        {#if ui.index.state === "ready"}{ui.index.docs.toLocaleString()} files ready to search{ui.index.bytes ? `, using ${fmtSize(ui.index.bytes)} on disk` : ""}.
        {:else if ui.index.total}Reading files: {ui.index.done.toLocaleString()} of {ui.index.total.toLocaleString()}. You can keep working.
        {:else}Getting ready…{/if}
        PDFs, Word, Excel, PowerPoint, text and code are included.
      </p>
      <ul class="folders">
        {#each ui.index.roots as r}
          <li>
            <span title={r}>{r}</span>
            {#if settings.searchFolders.includes(r)}
              <button class="link" onclick={() => removeSearchFolder(r)}>Remove</button>
            {:else}
              <span class="muted small">Included</span>
            {/if}
          </li>
        {/each}
      </ul>
      <div class="actions">
        <button class="btn" onclick={addSearchFolder}>Add the folder I'm in</button>
        <button class="btn" onclick={() => { api.indexRebuild(); toast("Rebuilding the search index in the background"); }}>Rebuild index</button>
      </div>
    {/if}
  </section>

  <section>
    <h3>Terminal</h3>
    <div class="row">
      <span>Colours</span>
      <div class="swatches">
        {#each termThemes as [v, label, bg]}
          <button class="tsw" class:on={settings.term.theme === v} title={label} aria-label={label} style:--bg={bg} onclick={() => setTerm("theme", v)}></button>
        {/each}
      </div>
    </div>
    <div class="row">
      <span>Font</span>
      <select class="field select" value={settings.term.fontFamily} onchange={(e) => setTerm("fontFamily", e.currentTarget.value)}>
        {#each ["Cascadia Mono", "Cascadia Code", "Consolas", "JetBrains Mono", "Fira Code", "Lucida Console"] as f}<option value={f}>{f}</option>{/each}
      </select>
    </div>
    <div class="row">
      <span>Text size</span>
      <input type="range" min="10" max="22" step="1" value={settings.term.fontSize} oninput={(e) => setTerm("fontSize", Number(e.currentTarget.value))} />
    </div>
    <div class="row">
      <span>Cursor</span>
      <div class="seg">
        {#each [["bar", "Bar"], ["block", "Block"], ["underline", "Underline"]] as [v, label]}
          <button class:on={settings.term.cursor === v} onclick={() => setTerm("cursor", v as TermSettings["cursor"])}>{label}</button>
        {/each}
      </div>
    </div>
    <label class="toggle"><span>Blinking cursor</span><input type="checkbox" checked={settings.term.blink} onchange={(e) => setTerm("blink", e.currentTarget.checked)} /></label>
    <div class="row">
      <span>See-through background</span>
      <input type="range" min="0" max="40" step="5" value={Math.round((1 - settings.term.opacity) * 100)} oninput={(e) => setTerm("opacity", 1 - Number(e.currentTarget.value) / 100)} />
    </div>
    <div class="row">
      <span>Default shell</span>
      <select class="field select" value={settings.term.shell} onchange={(e) => setTerm("shell", e.currentTarget.value)}>
        <option value="">Automatic ({terms.shells[0]?.name ?? "best available"})</option>
        {#each terms.shells as sh}<option value={sh.id}>{sh.name}</option>{/each}
      </select>
    </div>
    <p class="note muted">Right-click a preset button to edit it. Ctrl+` opens the terminal right where you are.</p>
  </section>

  <section>
    <h3>Projects (Streamline)</h3>
    <div class="row">
      <span>GitHub projects folder</span>
      <div class="pick">
        <input class="field text" value={proj.config?.root ?? ""} placeholder="Not set" onchange={(e) => saveConfig({ root: e.currentTarget.value.trim() })} aria-label="GitHub projects folder" />
        <button class="btn" onclick={() => { const t = activeTab(); if (t && !t.virtual) saveConfig({ root: t.path }); }}>Use this folder</button>
      </div>
    </div>
    <p class="note muted">Opening this folder shows your projects with Play, status and Update Local GitHub. Quill brought over Streamline's settings and Play setups the first time.</p>
    <div class="row">
      <span>Account to update</span>
      <input class="field text" value={proj.config?.owner ?? ""} placeholder="Whoever is signed in" onchange={(e) => saveConfig({ owner: e.currentTarget.value.trim() })} aria-label="Account to update" />
    </div>
    <div class="row">
      <span>Skip these repositories</span>
      <input class="field text" value={(proj.config?.excluded ?? []).join(", ")} placeholder="name, name" onchange={(e) => saveConfig({ excluded: e.currentTarget.value.split(",").map((x) => x.trim()).filter(Boolean) })} aria-label="Repositories to skip" />
    </div>
    <div class="row">
      <span>Update this many at once</span>
      <input class="field text num-in" type="number" min="1" max="16" value={proj.config?.parallel ?? 8} onchange={(e) => saveConfig({ parallel: Math.max(1, Math.min(16, Number(e.currentTarget.value) || 8)) })} aria-label="Projects to update at once" />
    </div>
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
    <h3>Keyboard shortcuts</h3>
    <Shortcuts />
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
  .folders {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--r-md);
  }
  .folders li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 10px;
    font-size: var(--t-sm);
  }
  .folders li + li {
    border-top: 1px solid var(--line);
  }
  .folders li > span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .small {
    font-size: var(--t-xs);
    flex: none;
  }
  .link {
    color: var(--ink);
    font-weight: 600;
    font-size: var(--t-sm);
    flex: none;
  }
  .tsw {
    width: 26px;
    height: 26px;
    border-radius: 7px;
    background: var(--bg);
    border: 1px solid var(--line-strong);
  }
  .tsw.on {
    box-shadow: 0 0 0 2px var(--raised), 0 0 0 4px var(--ink);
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
  .swatches {
    display: flex;
    gap: 5px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .sw {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.12);
  }
  .sw.def {
    background: var(--folder);
  }
  .sw.on {
    outline: 2px solid var(--ink);
    outline-offset: 2px;
  }
  .spacing {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacing input {
    width: 170px;
    accent-color: var(--ink);
  }
  .spacing .end {
    font-size: var(--t-xs);
    color: var(--text-3);
  }
  .pick {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .field.text {
    height: 30px;
    padding: 0 8px;
    border-radius: var(--r-md);
    border: 1px solid var(--line);
    background: var(--surface);
    width: 230px;
    user-select: text;
    -webkit-user-select: text;
  }
  .field.num-in {
    width: 70px;
  }
</style>
