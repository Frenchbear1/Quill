<script lang="ts">
  import { Eye, SquareTerminal } from "@lucide/svelte";
  import { editor, HOME, saveSettings, settings, ui, type Tab } from "../store.svelte";
  import { showTerminal, terms } from "../term/terms.svelte";
  import Preview from "./Preview.svelte";
  import TerminalPanel from "./TerminalPanel.svelte";

  let { tab }: { tab: Tab } = $props();

  const hasTerminal = $derived(terms.sessions.length > 0);
  const view = $derived(hasTerminal && ui.terminalOpen ? ui.rightView : "preview");
  const previewOn = $derived(!!editor.path || (settings.preview && tab.path !== HOME));
  const visible = $derived(view === "terminal" ? ui.terminalOpen : previewOn);
  const expanded = $derived(view === "terminal" ? ui.terminalExpanded : !!editor.path && editor.expanded);

  function resize(e: PointerEvent) {
    const x0 = e.clientX;
    const w0 = settings.previewWidth;
    const move = (ev: PointerEvent) => (settings.previewWidth = Math.max(260, Math.min(1100, w0 - (ev.clientX - x0))));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      saveSettings();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function showPreview() {
    ui.rightView = "preview";
    if (!settings.preview) {
      settings.preview = true;
      saveSettings();
    }
  }
</script>

<!-- Stays mounted while terminals exist, so shells keep running when hidden. -->
<aside class="right" class:hidden={!visible} class:expanded style:width="{settings.previewWidth}px" aria-label="Side pane">
  <div class="grip" role="separator" aria-orientation="vertical" onpointerdown={resize}></div>
  {#if hasTerminal && ui.terminalOpen}
    <div class="switch" role="tablist">
      <button role="tab" aria-selected={view === "preview"} class:on={view === "preview"} onclick={showPreview}><Eye size={14} /> Preview</button>
      <button role="tab" aria-selected={view === "terminal"} class:on={view === "terminal"} onclick={showTerminal}><SquareTerminal size={14} /> Terminal</button>
    </div>
  {/if}
  <div class="views">
    {#if previewOn || view === "preview"}
      <div class="view" class:gone={view !== "preview"}><Preview {tab} /></div>
    {/if}
    {#if hasTerminal}
      <div class="view" class:gone={view !== "terminal"}><TerminalPanel visible={visible && view === "terminal"} /></div>
    {/if}
  </div>
</aside>

<style>
  .right {
    position: relative;
    flex: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface);
    border-left: 1px solid var(--line);
  }
  .right.hidden {
    display: none;
  }
  .right.expanded {
    position: absolute;
    inset: 0;
    width: auto !important;
    z-index: 6;
    border-left: 0;
  }
  .grip {
    position: absolute;
    left: -3px;
    top: 0;
    bottom: 0;
    width: 6px;
    cursor: col-resize;
    z-index: 3;
  }
  .expanded .grip {
    display: none;
  }
  .switch {
    display: flex;
    gap: 2px;
    padding: 6px 8px 0;
    flex: none;
  }
  .switch button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border-radius: 7px 7px 0 0;
    color: var(--text-2);
    font-size: var(--t-sm);
    font-weight: 600;
  }
  .switch button:hover {
    color: var(--text);
  }
  .switch button.on {
    color: var(--ink);
    box-shadow: inset 0 -2px 0 var(--ink);
  }
  .views {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .view {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .view.gone {
    display: none;
  }
</style>
