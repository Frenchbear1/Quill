<script lang="ts">
  import { LoaderCircle, Lock } from "@lucide/svelte";
  import { api } from "../api";
  import { confirmDialog, editor, refreshAll, toast } from "../store.svelte";
  import type { EditorHandle } from "../editor/cm";

  let { path, name }: { path: string; name: string } = $props();

  let host: HTMLDivElement | undefined = $state();
  let status = $state<"loading" | "ready" | "error">("loading");
  let errorText = $state("");
  let readonly = $state<string | null>(null);
  let meta = $state({ encoding: "utf8", eol: "lf", modified: 0 });
  let handle: EditorHandle | null = null;

  async function save(): Promise<boolean> {
    if (!handle || readonly) return false;
    const text = handle.getText();
    const write = (force: boolean) => api.saveText(path, text, meta.encoding, meta.eol, meta.modified, force);
    try {
      meta.modified = await write(false);
    } catch (e) {
      if (String(e) !== "changed-on-disk") {
        toast(`Couldn't save ${name}: ${e}`, "error");
        return false;
      }
      const ok = await confirmDialog(
        "This file changed on disk",
        `Another app changed "${name}" after you opened it here. Save your version anyway, replacing those changes?`,
        "Save my version",
        true,
      );
      if (!ok) return false;
      try {
        meta.modified = await write(true);
      } catch (e2) {
        toast(`Couldn't save ${name}: ${e2}`, "error");
        return false;
      }
    }
    handle.markSaved();
    toast(`Saved ${name}`, "success");
    refreshAll();
    return true;
  }

  $effect(() => {
    const p = path;
    const n = name;
    let cancelled = false;
    status = "loading";
    readonly = null;
    (async () => {
      try {
        const doc = await api.readForEdit(p);
        if (cancelled) return;
        meta = { encoding: doc.encoding, eol: doc.eol, modified: doc.modified };
        readonly = doc.readonly;
        if (doc.readonly && !doc.text) {
          status = "ready";
          return;
        }
        const { createEditor } = await import("../editor/cm");
        if (cancelled || !host) return;
        handle = await createEditor(host, {
          text: doc.text,
          fileName: n,
          readOnly: !!doc.readonly,
          onDirty: (d) => (editor.dirty = d),
          onSave: () => void save(),
        });
        editor.save = save;
        status = "ready";
        handle.focus();
      } catch (e) {
        if (cancelled) return;
        status = "error";
        errorText = String(e);
      }
    })();
    return () => {
      cancelled = true;
      handle?.destroy();
      handle = null;
      if (editor.save === save) editor.save = null;
    };
  });
</script>

<div class="editor">
  {#if readonly}
    <div class="ro"><Lock size={13} /> {readonly}</div>
  {/if}
  <div class="host" bind:this={host}></div>
  {#if status === "loading"}
    <div class="overlay"><span class="spin"><LoaderCircle size={18} /></span></div>
  {:else if status === "error"}
    <div class="overlay"><p>Couldn't open {name}: {errorText}</p></div>
  {/if}
  <div class="foot num">
    <span>{meta.encoding === "utf16le" ? "UTF-16" : meta.encoding === "utf8bom" ? "UTF-8 with BOM" : "UTF-8"}</span>
    <span>{meta.eol === "crlf" ? "Windows (CRLF)" : "Unix (LF)"}</span>
  </div>
</div>

<style>
  .editor {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .host {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    user-select: text;
    -webkit-user-select: text;
  }
  .host :global(.cm-editor) {
    height: 100%;
  }
  .ro {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 12px;
    font-size: var(--t-sm);
    color: var(--text-2);
    background: var(--surface-2);
    border-bottom: 1px solid var(--line);
  }
  .overlay {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text-2);
    text-align: center;
    padding: 20px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 14px;
    padding: 4px 12px;
    font-size: var(--t-xs);
    color: var(--text-3);
    border-top: 1px solid var(--line);
  }
  .spin {
    display: grid;
    animation: spin 0.8s linear infinite;
    color: var(--ink);
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
