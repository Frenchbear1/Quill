<script lang="ts">
  import { api, isWindows, nextId, type PathInfo } from "../api";
  import { basename, count, dirname, fullDate, size } from "../fmt";
  import { typeName } from "../filetypes";
  import { toast, ui } from "../store.svelte";
  import Modal from "./Modal.svelte";
  import FileIcon from "./FileIcon.svelte";

  let { paths }: { paths: string[] } = $props();

  let infos = $state<PathInfo[]>([]);
  let bytes = $state(0);
  let files = $state(0);
  let folders = $state(0);
  let done = $state(false);

  $effect(() => {
    const ids: number[] = [];
    let cancelled = false;
    (async () => {
      infos = await Promise.all(paths.map((p) => api.stat(p)));
      let b = 0, f = 0, d = 0;
      for (const info of infos) {
        if (cancelled) return;
        if (info.isDir) {
          d++;
          const id = nextId();
          ids.push(id);
          const base = { b, f, d };
          const r = await api.dirSize(id, info.path, (t) => {
            bytes = base.b + t.bytes;
            files = base.f + t.files;
            folders = base.d + t.folders;
          });
          b += r.bytes;
          f += r.files;
          d += r.folders;
        } else {
          f++;
          b += info.size;
        }
        bytes = b;
        files = f;
        folders = d;
      }
      done = true;
    })();
    return () => {
      cancelled = true;
      ids.forEach((id) => api.cancel(id).catch(() => {}));
    };
  });

  const one = $derived(infos.length === 1 ? infos[0] : null);
  const name = $derived(paths.length === 1 ? basename(paths[0]) : count(paths.length, "item"));
</script>

<Modal title="Properties" width={460} onclose={() => (ui.properties = null)}>
  <div class="head">
    <FileIcon name={name} dir={one ? one.isDir : true} path={paths[0]} size={48} thumb />
    <div>
      <h3>{name}</h3>
      <p class="muted">{one ? typeName({ n: name, d: one.isDir }) : "Multiple items"}</p>
    </div>
  </div>
  <dl>
    {#if paths.length === 1}
      <dt>Location</dt>
      <dd class="path">{dirname(paths[0]) ?? paths[0]}</dd>
    {/if}
    <dt>Size</dt>
    <dd class="num">{size(bytes)} <span class="muted">({bytes.toLocaleString()} bytes){done ? "" : "…"}</span></dd>
    {#if !one || one.isDir}
      <dt>Contains</dt>
      <dd class="num">{count(files, "file")}, {count(folders - (one?.isDir ? 1 : 0) < 0 ? 0 : folders - (one?.isDir ? 1 : 0), "folder")}{done ? "" : "…"}</dd>
    {/if}
    {#if one}
      <dt>Created</dt>
      <dd>{fullDate(one.created)}</dd>
      <dt>Modified</dt>
      <dd>{fullDate(one.modified)}</dd>
      <dt>Accessed</dt>
      <dd>{fullDate(one.accessed)}</dd>
      <dt>Attributes</dt>
      <dd>{one.readonly ? "Read-only" : "Normal"}</dd>
    {/if}
  </dl>
  {#snippet footer()}
    {#if isWindows && paths.length === 1}
      <button class="btn" onclick={() => api.nativeProperties(paths[0]).catch((e) => toast(String(e), "error"))}>Windows properties…</button>
    {/if}
    <button class="btn primary" onclick={() => (ui.properties = null)}>Done</button>
  {/snippet}
</Modal>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
    padding-bottom: 14px;
    margin-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }
  h3 {
    margin: 0;
    font-size: var(--t-lg);
    font-weight: 600;
    word-break: break-word;
    user-select: text;
    -webkit-user-select: text;
  }
  .head p {
    margin: 2px 0 0;
    font-size: var(--t-sm);
  }
  dl {
    display: grid;
    grid-template-columns: 96px 1fr;
    gap: 8px 12px;
    margin: 0;
  }
  dt {
    color: var(--text-3);
  }
  dd {
    margin: 0;
    user-select: text;
    -webkit-user-select: text;
  }
  .path {
    word-break: break-all;
  }
</style>
