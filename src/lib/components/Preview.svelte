<script lang="ts">
  import { ExternalLink, Pencil, Save, Maximize2, Minimize2, X } from "@lucide/svelte";
  import { api, fileUrl, nextId, type DirSize, type Entry } from "../api";
  import { count, fullDate, size } from "../fmt";
  import { hljsLanguage, previewKind, typeName } from "../filetypes";
  import { closeEditor, editor, entryPath, openEditor, ui, type Tab } from "../store.svelte";
  import { tick } from "svelte";
  import Editor from "./Editor.svelte";
  import FileIcon from "./FileIcon.svelte";
  import { openEntry } from "../actions";

  let { tab }: { tab: Tab } = $props();

  const selection = $derived(tab.selectedEntries());
  const entry: Entry | undefined = $derived(
    selection.length === 1 ? selection[0] : selection.length === 0 ? undefined : tab.focusedEntry(),
  );
  const path = $derived(entry ? entryPath(tab, entry) : "");
  const kind = $derived(entry && !entry.d ? previewKind(entry.n) : "none");

  let text = $state<{ html: string; truncated: boolean } | null>(null);
  let textState = $state<"idle" | "loading" | "binary" | "error">("idle");
  let folder = $state<DirSize | null>(null);
  let selTotal = $state<number | null>(null);

  function markTerms(html: string, terms: string[]) {
    const parts = terms
      .map((t) => t.trim())
      .filter((t) => t.length > 0)
      .map((t) =>
        t
          .split(/\s+/)
          .map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&").replace(/\\\*/g, "\\w*"))
          .join("\\s+"),
      );
    if (!parts.length) return html;
    try {
      const re = new RegExp(`(${parts.join("|")})`, "giu");
      return html.replace(re, "<mark>$1</mark>");
    } catch {
      return html;
    }
  }

  function escape(s: string) {
    return s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!);
  }

  // Text and code: read a slice of the file, highlight lazily (highlight.js
  // is only downloaded the first time you preview code).
  $effect(() => {
    const p = path;
    const k = kind;
    const name = entry?.n ?? "";
    text = null;
    textState = "idle";
    if (k !== "text" || !p) return;
    if ((entry?.s ?? 0) > 50 * 1024 * 1024) return;
    let cancelled = false;
    textState = "loading";
    const t = setTimeout(async () => {
      try {
        const r = await api.readText(p, 192 * 1024);
        if (cancelled) return;
        if (r.binary) {
          textState = "binary";
          return;
        }
        const lang = hljsLanguage(name);
        let html = escape(r.text);
        const marks = tab.search?.kind === "contents" ? ui.highlight : [];
        if (marks.length) {
          // After a search inside files: show where the words are.
          html = markTerms(html, marks);
        } else if (lang && r.text.length < 160_000) {
          const hljs = (await import("highlight.js/lib/common")).default;
          if (cancelled) return;
          try {
            html = hljs.getLanguage(lang) ? hljs.highlight(r.text, { language: lang, ignoreIllegals: true }).value : html;
          } catch {
            /* plain text is fine */
          }
        }
        text = { html, truncated: r.truncated };
        textState = "idle";
        if (marks.length) tick().then(() => document.querySelector(".preview .code mark")?.scrollIntoView({ block: "center" }));
      } catch {
        if (!cancelled) textState = "error";
      }
    }, 60);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  });

  // Folder size, computed in the background and cancelled when you move on.
  $effect(() => {
    const p = path;
    const isDir = entry?.d;
    folder = null;
    if (!p || !isDir) return;
    const id = nextId();
    const t = setTimeout(() => {
      api
        .dirSize(id, p, (d) => (folder = d))
        .then((d) => (folder = d))
        .catch(() => {});
    }, 250);
    return () => {
      clearTimeout(t);
      api.cancel(id).catch(() => {});
    };
  });

  $effect(() => {
    selTotal = selection.length > 1 ? selection.reduce((a, e) => a + (e.d ? 0 : e.s), 0) : null;
  });

</script>

<div class="preview" aria-label="Preview">
  {#if editor.path}
    <div class="edit-bar">
      <span class="edit-name" title={editor.path}>
        {editor.name}{#if editor.dirty}<span class="dot" title="Unsaved changes"></span>{/if}
      </span>
      <button class="icon-btn" title="Save (Ctrl+S)" aria-label="Save" disabled={!editor.dirty} onclick={() => editor.save?.()}><Save size={15} /></button>
      <button class="icon-btn" title={editor.expanded ? "Back to the side pane" : "Fill the window"} aria-label="Expand" onclick={() => (editor.expanded = !editor.expanded)}>
        {#if editor.expanded}<Minimize2 size={15} />{:else}<Maximize2 size={15} />{/if}
      </button>
      <button class="icon-btn" title="Stop editing" aria-label="Stop editing" onclick={() => closeEditor()}><X size={16} /></button>
    </div>
    {#key editor.path}
      <Editor path={editor.path} name={editor.name} />
    {/key}
  {:else if selection.length > 1}
    <div class="center">
      <div class="stack">
        {#each selection.slice(0, 3) as e, i (e.n + i)}
          <div class="stacked" style:transform="rotate({(i - 1) * 7}deg) translateY({i * -2}px)">
            <FileIcon name={e.n} dir={e.d} size={64} />
          </div>
        {/each}
      </div>
      <h2>{count(selection.length, "item")} selected</h2>
      {#if selTotal}<p class="muted">{size(selTotal)} in files</p>{/if}
    </div>
  {:else if entry}
    <div class="stage" class:media={kind === "image" || kind === "video" || kind === "pdf"}>
      {#if kind === "image"}
        <img src={fileUrl(path)} alt={entry.n} draggable="false" />
      {:else if kind === "video"}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video src={fileUrl(path)} controls preload="metadata"></video>
      {:else if kind === "audio"}
        <div class="audio">
          <FileIcon name={entry.n} {path} size={96} thumb />
          <audio src={fileUrl(path)} controls preload="metadata"></audio>
        </div>
      {:else if kind === "pdf"}
        <iframe src={fileUrl(path) + (entry.g ? `#page=${entry.g}` : "")} title={entry.n}></iframe>
      {:else if kind === "text" && text}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <pre class="code" class:wrap={/\.(txt|md|markdown|log|rst|nfo|srt|vtt)$/i.test(entry.n)} title="Double-click to edit" ondblclick={() => openEditor(path)}><code>{@html text.html}</code>{#if text.truncated}<span class="more">Preview shows the first 192 KB.</span>{/if}</pre>
      {:else}
        <div class="big-icon">
          <FileIcon name={entry.n} dir={entry.d} {path} modified={entry.m} size={112} thumb />
          {#if textState === "binary"}<p class="muted">No text preview for this file.</p>{/if}
        </div>
      {/if}
    </div>

    <div class="info">
      <h2 title={entry.n}>{entry.n}</h2>
      <p class="type">{typeName(entry)}</p>
      <dl>
        {#if entry.d}
          <dt>Contains</dt>
          <dd class="num">
            {#if folder}
              {count(folder.files, "file")}, {count(folder.folders, "folder")}{folder.done ? "" : "…"}
            {:else}Counting…{/if}
          </dd>
          <dt>Size</dt>
          <dd class="num">{folder ? size(folder.bytes) + (folder.done ? "" : "…") : "…"}</dd>
        {:else}
          <dt>Size</dt>
          <dd class="num">{size(entry.s)} <span class="muted">({entry.s.toLocaleString()} bytes)</span></dd>
        {/if}
        <dt>Modified</dt>
        <dd>{fullDate(entry.m)}</dd>
        <dt>Created</dt>
        <dd>{fullDate(entry.c)}</dd>
        <dt>Location</dt>
        <dd class="path" title={entry.p ?? tab.path}>{entry.p ?? tab.path}</dd>
      </dl>
      <div class="actions">
        <button class="btn open" onclick={() => openEntry(tab, entry)}>
          <ExternalLink size={14} />
          {entry.d ? "Open folder" : "Open"}
        </button>
        {#if kind === "text" && textState !== "binary"}
          <button class="btn open primary" onclick={() => openEditor(path)}>
            <Pencil size={14} /> Edit
          </button>
        {/if}
      </div>
    </div>
  {:else}
    <div class="center muted">
      <p>Select a file to preview it.</p>
    </div>
  {/if}
</div>

<style>
  .preview {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    background: var(--surface);
    overflow: hidden;
  }
  .edit-bar {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 42px;
    padding: 0 6px 0 14px;
    border-bottom: 1px solid var(--line);
    flex: none;
  }
  .edit-name {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ink);
    flex: none;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .stage {
    flex: 1 1 50%;
    min-height: 160px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    background: var(--surface-2);
    border-bottom: 1px solid var(--line);
  }
  .stage img,
  .stage video {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .stage img {
    padding: 12px;
    background-image: conic-gradient(var(--hover) 25%, transparent 0 50%, var(--hover) 0 75%, transparent 0);
    background-size: 16px 16px;
    background-clip: content-box;
  }
  .stage iframe {
    width: 100%;
    height: 100%;
    border: 0;
    background: #fff;
  }
  .audio {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    width: 100%;
    padding: 16px;
  }
  .audio audio {
    width: 100%;
  }
  .big-icon {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 24px;
    text-align: center;
  }
  .code {
    align-self: stretch;
    width: 100%;
    margin: 0;
    padding: 12px 14px;
    overflow: auto;
    font-family: var(--mono);
    font-size: 12px;
    line-height: 1.55;
    tab-size: 4;
    user-select: text;
    -webkit-user-select: text;
    white-space: pre;
  }
  .code :global(mark) {
    background: color-mix(in srgb, var(--ink) 28%, transparent);
    color: inherit;
    border-radius: 2px;
  }
  .code.wrap {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .more {
    display: block;
    margin-top: 12px;
    color: var(--text-3);
    font-family: var(--font);
  }
  .info {
    flex: 0 1 auto;
    padding: 14px 16px 16px;
    overflow-y: auto;
  }
  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--t-lg);
    font-weight: 600;
    word-break: break-word;
    user-select: text;
    -webkit-user-select: text;
  }
  .type {
    margin: 2px 0 12px;
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 14px;
    margin: 0 0 14px;
    font-size: var(--t-sm);
  }
  dt {
    color: var(--text-3);
  }
  dd {
    margin: 0;
    min-width: 0;
    user-select: text;
    -webkit-user-select: text;
  }
  .path {
    word-break: break-all;
  }
  .open {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .center {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 24px;
    text-align: center;
  }
  .center h2 {
    margin-top: 18px;
  }
  .stack {
    position: relative;
    width: 80px;
    height: 80px;
  }
  .stacked {
    position: absolute;
    inset: 8px;
    display: grid;
    place-items: center;
  }

  /* highlight.js theme in Quill's palette */
  .code :global(.hljs-keyword),
  .code :global(.hljs-selector-tag),
  .code :global(.hljs-built_in) {
    color: var(--ink);
    font-weight: 600;
  }
  .code :global(.hljs-string),
  .code :global(.hljs-attr),
  .code :global(.hljs-template-tag) {
    color: var(--hl-string);
  }
  :global([data-theme="dark"]) .code :global(.hljs-string),
  :global([data-theme="dark"]) .code :global(.hljs-attr) {
    color: #7ad8a4;
  }
  .code :global(.hljs-number),
  .code :global(.hljs-literal) {
    color: #c2571a;
  }
  :global([data-theme="dark"]) .code :global(.hljs-number),
  :global([data-theme="dark"]) .code :global(.hljs-literal) {
    color: #f2a66b;
  }
  .code :global(.hljs-comment),
  .code :global(.hljs-quote) {
    color: var(--text-3);
    font-style: italic;
  }
  .code :global(.hljs-title),
  .code :global(.hljs-section),
  .code :global(.hljs-name) {
    color: #2f6fd6;
  }
  :global([data-theme="dark"]) .code :global(.hljs-title),
  :global([data-theme="dark"]) .code :global(.hljs-section),
  :global([data-theme="dark"]) .code :global(.hljs-name) {
    color: #8cb8ff;
  }
  .code :global(.hljs-meta),
  .code :global(.hljs-type) {
    color: #a1459e;
  }
  :global([data-theme="dark"]) .code :global(.hljs-meta),
  :global([data-theme="dark"]) .code :global(.hljs-type) {
    color: #e39ae0;
  }
</style>
