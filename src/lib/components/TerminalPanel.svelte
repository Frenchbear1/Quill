<script lang="ts">
  import { Plus, X, ChevronDown, Maximize2, Minimize2, Play, Shield, CornerDownRight, Pencil, Trash2, Settings2, ShieldCheck } from "@lucide/svelte";
  import { api } from "../api";
  import { basename } from "../fmt";
  import { saveSettings, settings, toast, ui, type TermPreset } from "../store.svelte";
  import { showMenu } from "../actions";
  import {
    closeSession, goHere, hereFolder, loadShells, newPreset, newTerminal, runPreset, terms,
  } from "../term/terms.svelte";
  import TerminalHost from "./TerminalHost.svelte";

  let { visible }: { visible: boolean } = $props();

  loadShells();

  const active = $derived(terms.sessions[terms.active]);
  const here = $derived(hereFolder());
  const elsewhere = $derived(
    !!active && !active.exited && here.toLowerCase().replace(/[\\/]+$/, "") !== active.cwd.toLowerCase().replace(/[\\/]+$/, ""),
  );

  function shellMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    showMenu(r.left, r.bottom + 4, [
      ...terms.shells.map((s) => ({
        label: `New ${s.name}`,
        checked: (settings.term.shell || terms.shells[0]?.id) === s.id,
        run: () => newTerminal({ shell: s.id }),
      })),
      "-",
      {
        label: "Default shell",
        disabled: !terms.shells.length,
        submenu: terms.shells.map((s) => ({
          label: s.name,
          checked: (settings.term.shell || terms.shells[0]?.id) === s.id,
          run: () => {
            settings.term.shell = s.id;
            saveSettings();
          },
        })),
      },
      ...(terms.admin
        ? []
        : [{ label: "Restart Quill as admin", icon: Shield, run: () => api.restartAsAdmin().catch((x) => toast(String(x), "error")) }]),
      { label: "Terminal settings", icon: Settings2, run: () => (ui.settings = true) },
    ]);
  }

  function presetMenu(e: MouseEvent, p: TermPreset, i: number) {
    e.preventDefault();
    showMenu(e.clientX, e.clientY, [
      { label: "Run", bold: true, icon: Play, run: () => runPreset(p) },
      { label: "Edit", icon: Pencil, run: () => (ui.presetEdit = { ...p, isNew: false }) },
      {
        label: "Move left",
        disabled: i === 0,
        run: () => {
          const [x] = settings.termPresets.splice(i, 1);
          settings.termPresets.splice(i - 1, 0, x);
          saveSettings();
        },
      },
      {
        label: "Move right",
        disabled: i === settings.termPresets.length - 1,
        run: () => {
          const [x] = settings.termPresets.splice(i, 1);
          settings.termPresets.splice(i + 1, 0, x);
          saveSettings();
        },
      },
      "-",
      {
        label: "Delete",
        icon: Trash2,
        danger: true,
        run: () => {
          settings.termPresets.splice(i, 1);
          saveSettings();
        },
      },
    ]);
  }

  function onTabAux(e: MouseEvent, i: number) {
    if (e.button === 1) {
      e.preventDefault();
      closeSession(i);
    }
  }
</script>

<div class="panel">
  <div class="bar">
    <div class="tabs" role="tablist">
      {#each terms.sessions as s, i (s.id)}
        <div
          class="tab"
          class:on={i === terms.active}
          class:done={s.exited}
          role="tab"
          tabindex="-1"
          aria-selected={i === terms.active}
          title={s.cwd}
          onmousedown={(e) => e.button === 0 && (terms.active = i)}
          onauxclick={(e) => onTabAux(e, i)}
        >
          <span class="t">{s.title}</span>
          <button class="x" aria-label="Close terminal" onmousedown={(e) => e.stopPropagation()} onclick={() => closeSession(i)}><X size={12} /></button>
        </div>
      {/each}
    </div>
    <div class="new">
      <button class="icon-btn small" title="New terminal here" aria-label="New terminal" onclick={() => newTerminal()}><Plus size={15} /></button>
      <button class="icon-btn small chev" title="Choose a shell" aria-label="Choose a shell" onclick={shellMenu}><ChevronDown size={13} /></button>
    </div>
    <span class="grow"></span>
    {#if terms.admin}<span class="admin" title="Quill is running as administrator"><ShieldCheck size={12} /> Admin</span>{/if}
    <button class="icon-btn small" title={ui.terminalExpanded ? "Back to the side" : "Fill the window"} aria-label="Expand terminal" onclick={() => (ui.terminalExpanded = !ui.terminalExpanded)}>
      {#if ui.terminalExpanded}<Minimize2 size={14} />{:else}<Maximize2 size={14} />{/if}
    </button>
    <button class="icon-btn small" title="Hide terminal (Ctrl+`)" aria-label="Hide terminal" onclick={() => { ui.terminalOpen = false; ui.terminalExpanded = false; ui.rightView = "preview"; }}><X size={15} /></button>
  </div>

  <div class="presets">
    {#each settings.termPresets as p, i (p.id)}
      <button class="preset" title={`${p.command || "Open a shell"}${p.admin ? " (as admin)" : ""}`} onclick={() => runPreset(p)} oncontextmenu={(e) => presetMenu(e, p, i)}>
        {#if p.admin}<Shield size={12} />{:else}<Play size={11} />{/if}
        {p.name || p.command}
      </button>
    {/each}
    <button class="preset add" title="Add a preset" onclick={() => (ui.presetEdit = { ...newPreset(), isNew: true })}><Plus size={12} /> Preset</button>
    <span class="grow"></span>
    {#if elsewhere && active}
      <button class="here" title={`Type a command to go to ${here}`} onclick={() => goHere(active)}>
        <CornerDownRight size={12} /> Go to {basename(here) || here}
      </button>
    {/if}
  </div>

  <div class="screens" class:clear={settings.term.opacity < 1}>
    {#each terms.sessions as s, i (s.id)}
      <TerminalHost session={s} active={i === terms.active} {visible} />
    {/each}
  </div>
</div>

<style>
  .panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 38px;
    padding: 0 6px;
    border-bottom: 1px solid var(--line);
    flex: none;
  }
  .tabs {
    display: flex;
    gap: 2px;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tab {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 28px;
    padding: 0 4px 0 10px;
    border-radius: 6px;
    color: var(--text-2);
    max-width: 170px;
    flex: none;
  }
  .tab:hover {
    background: var(--hover);
  }
  .tab.on {
    background: var(--sel);
    color: var(--text);
  }
  .tab.done .t {
    opacity: 0.6;
  }
  .t {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--t-sm);
  }
  .x {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 4px;
    opacity: 0.5;
  }
  .tab:hover .x,
  .tab.on .x {
    opacity: 1;
  }
  .x:hover {
    background: var(--press);
  }
  .new {
    display: flex;
    margin-left: 2px;
  }
  .icon-btn.small {
    width: 28px;
    height: 28px;
  }
  .chev {
    width: 20px !important;
  }
  .grow {
    flex: 1;
  }
  .admin {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 9px;
    background: color-mix(in srgb, var(--danger) 14%, transparent);
    color: var(--danger);
    font-size: var(--t-xs);
    font-weight: 700;
    margin-right: 4px;
  }
  .presets {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--line);
    flex: none;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .preset {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border-radius: 13px;
    background: var(--surface-2);
    border: 1px solid var(--line);
    font-size: var(--t-sm);
    font-weight: 600;
    white-space: nowrap;
    flex: none;
  }
  .preset:hover {
    border-color: var(--sel-line);
    background: var(--sel);
  }
  .preset :global(svg) {
    color: var(--ink);
  }
  .preset.add {
    font-weight: 500;
    color: var(--text-2);
    background: transparent;
    border-style: dashed;
  }
  .here {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px;
    border-radius: 13px;
    color: var(--ink);
    font-size: var(--t-sm);
    font-weight: 600;
    white-space: nowrap;
    flex: none;
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .here:hover {
    background: var(--sel);
  }
  .screens {
    position: relative;
    flex: 1;
    min-height: 0;
  }
</style>
