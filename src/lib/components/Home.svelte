<script lang="ts">
  import { onMount } from "svelte";
  import { ExternalLink, EyeOff, FolderOpen, Pencil, Sparkles, Clock } from "@lucide/svelte";
  import { api, type Entry } from "../api";
  import { ago, join } from "../fmt";
  import { previewKind } from "../filetypes";
  import { FORYOU, openEditor, RECENT, settings, toast, type Tab } from "../store.svelte";
  import { showMenu } from "../actions";
  import FileIcon from "./FileIcon.svelte";

  let { tab }: { tab: Tab } = $props();

  let recs: Entry[] = $state([]);
  let recent: Entry[] = $state([]);
  let loaded = $state(false);

  async function refresh() {
    const [r1, r2] = await Promise.all([
      api.recommended(8).catch(() => []),
      api.recent(12, settings.recentFromWindows).catch(() => []),
    ]);
    recs = r1;
    recent = r2;
    loaded = true;
  }

  onMount(() => {
    refresh();
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });

  const full = (e: Entry) => join(e.p ?? "", e.n);

  async function open(e: Entry) {
    const path = full(e);
    if (e.d) {
      tab.navigate(path);
      return;
    }
    api.track(path, false);
    try {
      await api.open(path);
    } catch (err) {
      toast(String(err), "error");
    }
    setTimeout(refresh, 400);
  }

  function menu(ev: MouseEvent, e: Entry, from: "recs" | "recent") {
    ev.preventDefault();
    const path = full(e);
    showMenu(ev.clientX, ev.clientY, [
      { label: e.d ? "Open folder" : "Open", bold: true, icon: e.d ? FolderOpen : ExternalLink, run: () => open(e) },
      ...(!e.d && previewKind(e.n) === "text" ? [{ label: "Edit", icon: Pencil, run: () => openEditor(path) }] : []),
      {
        label: "Open file location",
        icon: FolderOpen,
        run: () => tab.navigate(e.p!).then(() => tab.select([e.n], e.n)),
      },
      "-",
      {
        label: from === "recs" ? "Don't recommend this" : "Remove from Recent",
        icon: EyeOff,
        run: async () => {
          await api.forgetItem(path);
          refresh();
        },
      },
    ]);
  }
</script>

<div class="home">
  <div class="inner">
    <section>
      <header>
        <h2><Sparkles size={16} /> Jump back in</h2>
        {#if recs.length}<button class="more" onclick={() => tab.navigate(FORYOU)}>See all</button>{/if}
      </header>
      {#if recs.length}
        <div class="cards">
          {#each recs as e (full(e))}
            <button class="card" onclick={() => open(e)} oncontextmenu={(ev) => menu(ev, e, "recs")} title={full(e)}>
              <FileIcon name={e.n} dir={e.d} path={full(e)} modified={e.m} size={36} thumb />
              <span class="card-text">
                <span class="name">{e.n}</span>
                <span class="why">{e.r}</span>
              </span>
            </button>
          {/each}
        </div>
      {:else if loaded}
        <p class="empty">
          {settings.learn
            ? "As you open files and folders, Quill learns what you use and puts it here. The more you use it, the better it gets."
            : "Learning is paused. Turn it back on in Settings to see recommendations here."}
        </p>
      {/if}
    </section>

    <section>
      <header>
        <h2><Clock size={16} /> Recent</h2>
        {#if recent.length}<button class="more" onclick={() => tab.navigate(RECENT)}>See all</button>{/if}
      </header>
      {#if recent.length}
        <div class="list">
          {#each recent as e (full(e))}
            <button class="row" onclick={() => open(e)} oncontextmenu={(ev) => menu(ev, e, "recent")} title={full(e)}>
              <FileIcon name={e.n} path={full(e)} modified={e.m} size={20} />
              <span class="name">{e.n}</span>
              {#if e.r === "New"}<span class="pill">New</span>{/if}
              <span class="where">{e.p}</span>
              <span class="when num">{ago(e.t ?? e.m)}</span>
            </button>
          {/each}
        </div>
      {:else if loaded}
        <p class="empty">
          {settings.recentScope === "off"
            ? "Watching for new files is off. You can turn it on in Settings."
            : "New downloads and files you open will show up here."}
        </p>
      {/if}
    </section>
  </div>
</div>

<style>
  .home {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    background: var(--surface);
  }
  .inner {
    max-width: 980px;
    margin: 0 auto;
    padding: 26px 32px 40px;
  }
  section + section {
    margin-top: 30px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 12px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--t-lg);
    font-weight: 600;
  }
  h2 :global(svg) {
    color: var(--ink);
  }
  .more {
    color: var(--ink);
    font-weight: 600;
    font-size: var(--t-sm);
    padding: 4px 8px;
    border-radius: 6px;
  }
  .more:hover {
    background: var(--sel);
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 8px;
  }
  .card {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 12px 14px;
    border-radius: var(--r-lg);
    border: 1px solid var(--line);
    background: var(--surface-2);
    text-align: left;
    transition: border-color 0.12s, background 0.12s;
  }
  .card:hover {
    border-color: var(--sel-line);
    background: var(--sel);
  }
  .card-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .why {
    font-size: var(--t-sm);
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .list {
    display: flex;
    flex-direction: column;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 38px;
    padding: 0 10px;
    border-radius: var(--r-md);
    text-align: left;
    min-width: 0;
  }
  .row:hover {
    background: var(--hover);
  }
  .row .name {
    font-weight: 500;
    flex: 0 1 auto;
    max-width: 45%;
  }
  .where {
    flex: 1;
    min-width: 0;
    color: var(--text-3);
    font-size: var(--t-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .when {
    color: var(--text-2);
    font-size: var(--t-sm);
    flex: none;
  }
  .pill {
    flex: none;
    padding: 1px 7px;
    border-radius: 9px;
    background: var(--sel);
    color: var(--ink);
    font-size: var(--t-xs);
    font-weight: 700;
  }
  .empty {
    margin: 0;
    padding: 16px 18px;
    border-radius: var(--r-lg);
    border: 1px dashed var(--line-strong);
    color: var(--text-2);
    max-width: 620px;
    line-height: 1.5;
  }
</style>
