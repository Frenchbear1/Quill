<script lang="ts">
  import { CornerDownLeft, File, Folder, Zap } from "@lucide/svelte";
  import { basename } from "../fmt";
  import { activeTab, nav, settings, ui } from "../store.svelte";
  import { api, type Entry } from "../api";
  import { join } from "../fmt";
  import { commands } from "../commands";
  import { pluginPaletteItems } from "../plugins.svelte";
  import { tick } from "svelte";

  type Item = { id: string; title: string; hint?: string; shortcut?: string; kind: "command" | "folder" | "file"; run: () => void };

  let query = $state("");
  let index = $state(0);
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLDivElement | undefined = $state();

  $effect(() => {
    tick().then(() => input?.focus());
  });

  // Suggestions Quill has learned go first.
  let learned: Entry[] = $state([]);
  api.recommended(12).then((r) => (learned = r)).catch(() => {});

  const all: Item[] = $derived.by(() => {
    const tab = activeTab();
    const cmds: Item[] = [...commands(), ...pluginPaletteItems()].map((c) => ({ ...c, kind: "command" as const }));
    const seen = new Set<string>();
    const folders: Item[] = [];
    const suggested: Item[] = learned.map((e) => {
      const path = join(e.p ?? "", e.n);
      seen.add(path.toLowerCase());
      return {
        id: `rec:${path}`,
        title: e.n,
        hint: e.r,
        kind: e.d ? ("folder" as const) : ("file" as const),
        run: () => {
          if (e.d) tab.navigate(path);
          else {
            api.track(path, false);
            api.open(path).catch(() => {});
          }
        },
      };
    });
    const addFolder = (path: string, hint: string) => {
      const key = path.toLowerCase();
      if (seen.has(key) || !path) return;
      seen.add(key);
      folders.push({ id: `go:${path}`, title: basename(path) || path, hint: hint || path, kind: "folder", run: () => tab.navigate(path) });
    };
    for (const p of nav.places) addFolder(p.path, p.path);
    for (const p of settings.pinned) addFolder(p, p);
    for (const d of nav.drives) addFolder(d.path, d.label || d.path);
    for (const r of nav.recent) addFolder(r, r);
    return [...suggested, ...cmds, ...folders];
  });

  function score(text: string, q: string): number {
    const t = text.toLowerCase();
    if (!q) return 1;
    const at = t.indexOf(q);
    if (at === 0) return 100 - t.length * 0.01;
    if (at > 0) return 60 - at * 0.1;
    // subsequence
    let ti = 0;
    let gaps = 0;
    for (const ch of q) {
      const f = t.indexOf(ch, ti);
      if (f < 0) return 0;
      gaps += f - ti;
      ti = f + 1;
    }
    return 30 - gaps * 0.5;
  }

  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const looksLikePath = /^([a-z]:|\\\\|\/|~)/i.test(query.trim());
    const out = all
      .map((it) => ({ it, s: Math.max(score(it.title, q), score(it.hint ?? "", q) * 0.6) }))
      .filter((r) => r.s > 0)
      .sort((a, b) => b.s - a.s)
      .slice(0, 60)
      .map((r) => r.it);
    if (looksLikePath) {
      const p = query.trim();
      out.unshift({ id: "typed", title: `Go to ${p}`, kind: "folder", run: () => activeTab().navigate(p) });
    }
    return out;
  });

  $effect(() => {
    void query;
    index = 0;
  });

  function run(item: Item | undefined) {
    if (!item) return;
    ui.palette = false;
    item.run();
  }

  function onKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      ui.palette = false;
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      index = Math.min(results.length - 1, index + 1);
      scroll();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      index = Math.max(0, index - 1);
      scroll();
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(results[index]);
    }
  }

  function scroll() {
    tick().then(() => list?.querySelector(".on")?.scrollIntoView({ block: "nearest" }));
  }
</script>

<div class="scrim" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && (ui.palette = false)}>
  <div class="palette" role="dialog" aria-label="Command palette">
    <input bind:this={input} bind:value={query} placeholder="Type a command or a folder…" spellcheck="false" onkeydown={onKey} />
    <div class="list" bind:this={list} role="listbox">
      {#each results as r, i (r.id)}
        <button class="row" class:on={i === index} role="option" aria-selected={i === index} onmouseenter={() => (index = i)} onclick={() => run(r)}>
          <span class="kind">{#if r.kind === "folder"}<Folder size={15} />{:else if r.kind === "file"}<File size={15} />{:else}<Zap size={15} />{/if}</span>
          <span class="title">{r.title}</span>
          {#if r.hint && r.kind !== "command"}<span class="hint">{r.hint}</span>{/if}
          {#if r.shortcut}<kbd>{r.shortcut}</kbd>{/if}
          {#if i === index}<CornerDownLeft size={13} class="enter" />{/if}
        </button>
      {:else}
        <p class="none">No matches. Type a full path like C:\Users to jump there.</p>
      {/each}
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: var(--scrim);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 12vh;
    animation: fade 0.1s;
  }
  .palette {
    width: min(620px, calc(100vw - 32px));
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    animation: rise 0.14s var(--ease);
  }
  input {
    width: 100%;
    height: 52px;
    border: 0;
    border-bottom: 1px solid var(--line);
    padding: 0 18px;
    font-size: var(--t-lg);
    background: transparent;
    user-select: text;
    -webkit-user-select: text;
  }
  .list {
    max-height: 380px;
    overflow-y: auto;
    padding: 6px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 36px;
    padding: 0 10px;
    border-radius: var(--r-md);
    text-align: left;
  }
  .row.on {
    background: var(--sel);
  }
  .kind {
    color: var(--text-3);
    display: grid;
  }
  .row.on .kind {
    color: var(--ink);
  }
  .title {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hint {
    flex: 1;
    min-width: 0;
    color: var(--text-3);
    font-size: var(--t-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  kbd {
    margin-left: auto;
    font-family: var(--font-small);
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--hover);
    color: var(--text-2);
  }
  .row :global(.enter) {
    color: var(--text-3);
    margin-left: 6px;
    flex: none;
  }
  .row:not(:has(kbd)) .title {
    flex: none;
  }
  .none {
    margin: 0;
    padding: 18px;
    color: var(--text-3);
    text-align: center;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(-6px);
    }
  }
</style>
