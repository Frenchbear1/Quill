<script lang="ts">
  import { onMount, tick } from "svelte";
  import { api } from "../api";
  import { settings, toast } from "../store.svelte";
  import { toggleTerminal, type Session } from "../term/terms.svelte";
  import type { Live } from "../term/xterm";

  let { session, active, visible }: { session: Session; active: boolean; visible: boolean } = $props();

  let el: HTMLDivElement | undefined = $state();
  let live: Live | null = null;
  let size = { cols: 0, rows: 0 };
  let started = false;

  function fit() {
    if (!live || !el || !el.offsetWidth) return;
    try {
      live.fit.fit();
    } catch {
      return;
    }
    const { cols, rows } = live.term;
    if (cols !== size.cols || rows !== size.rows) {
      size = { cols, rows };
      if (started) api.termResize(session.id, cols, rows).catch(() => {});
    }
  }

  async function start() {
    if (!live) return;
    fit();
    session.exited = false;
    try {
      const shellId = await api.termSpawn(
        session.id,
        session.shell,
        session.cwd,
        session.command,
        live.term.cols || 80,
        live.term.rows || 24,
        (m) => {
          if (!live) return;
          if (m.kind === "data") live.term.write(m.data);
          else {
            session.exited = true;
            live.term.write("\r\n\x1b[2m[Finished. Press Enter to start a new shell here.]\x1b[0m\r\n");
          }
        },
      );
      session.shellId = shellId;
      started = true;
    } catch (e) {
      session.exited = true;
      live.term.write(`\x1b[31m${e}\x1b[0m\r\n`);
      toast(String(e), "error");
    }
  }

  onMount(() => {
    let disposed = false;
    let ro: ResizeObserver | null = null;
    let mo: MutationObserver | null = null;
    (async () => {
      const { createTerminal } = await import("../term/xterm");
      if (disposed || !el) return;
      live = createTerminal(el, $state.snapshot(settings.term), {
        onOpenLink: (url) => api.open(url).catch(() => {}),
        onToggle: toggleTerminal,
      });
      live.term.onData((d) => {
        if (session.exited) {
          if (d === "\r") {
            session.command = null; // don't re-run a preset's command on restart
            live?.term.write("\r\n");
            start();
          }
          return;
        }
        api.termWrite(session.id, d).catch(() => {});
      });
      let raf = 0;
      ro = new ResizeObserver(() => {
        cancelAnimationFrame(raf);
        raf = requestAnimationFrame(fit);
      });
      ro.observe(el);
      // Follow the app's light/dark switch.
      mo = new MutationObserver(() => live?.apply($state.snapshot(settings.term)));
      mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "style"] });
      await tick();
      await start();
      if (active && visible) live.term.focus();
    })();
    return () => {
      disposed = true;
      ro?.disconnect();
      mo?.disconnect();
      live?.dispose();
      live = null;
    };
  });

  // Settings changed (theme, font, cursor…)
  $effect(() => {
    const s = JSON.stringify(settings.term);
    if (live) live.apply(JSON.parse(s));
  });

  // Became the visible tab: size it and give it the keyboard.
  $effect(() => {
    if (active && visible) {
      tick().then(() => {
        requestAnimationFrame(() => {
          fit();
          live?.term.focus();
        });
      });
    }
  });
</script>

<div class="host" class:hidden={!active} bind:this={el}></div>

<style>
  .host {
    position: absolute;
    inset: 0;
    padding: 8px 4px 4px 10px;
  }
  .host.hidden {
    visibility: hidden;
    pointer-events: none;
  }
  .host :global(.xterm) {
    height: 100%;
  }
  .host :global(.xterm-viewport) {
    background-color: transparent !important;
  }
  .host :global(.xterm-viewport::-webkit-scrollbar) {
    width: 10px;
  }
</style>
