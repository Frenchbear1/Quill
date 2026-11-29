<script lang="ts">
  import { dialogs } from "../store.svelte";
  import { count, fullDate, size } from "../fmt";
  import Modal from "./Modal.svelte";
  import FileIcon from "./FileIcon.svelte";

  const d = $derived(dialogs.current);

  function close<T>(value: T) {
    const cur = dialogs.current;
    dialogs.current = null;
    // @ts-expect-error resolve's type depends on the dialog kind
    cur?.resolve(value);
  }

  let promptValue = $state("");
  $effect(() => {
    if (d?.kind === "prompt") promptValue = d.value;
  });
</script>

{#if d?.kind === "confirm"}
  <Modal title={d.title} onclose={() => close(false)}>
    <p class="msg">{d.message}</p>
    {#snippet footer()}
      <button class="btn" onclick={() => close(false)}>Cancel</button>
      <button class={d.danger ? "btn danger" : "btn primary"} data-autofocus onclick={() => close(true)}>{d.confirm}</button>
    {/snippet}
  </Modal>
{:else if d?.kind === "conflict"}
  {@const one = d.conflicts.length === 1 ? d.conflicts[0] : null}
  <Modal title={one ? `"${one.name}" is already there` : `${count(d.conflicts.length, "item")} already exist`} width={500} onclose={() => close(null)}>
    {#if one}
      <div class="compare">
        <div class="side">
          <FileIcon name={one.name} dir={one.srcDir} size={36} />
          <div>
            <strong>Incoming</strong>
            <span class="muted">{one.srcDir ? "Folder" : size(one.srcSize)}, {fullDate(one.srcModified)}</span>
          </div>
        </div>
        <div class="side">
          <FileIcon name={one.name} dir={one.destDir} size={36} />
          <div>
            <strong>Already here</strong>
            <span class="muted">{one.destDir ? "Folder" : size(one.destSize)}, {fullDate(one.destModified)}</span>
          </div>
        </div>
      </div>
    {:else}
      <ul class="names">
        {#each d.conflicts.slice(0, 8) as c}<li>{c.name}</li>{/each}
        {#if d.conflicts.length > 8}<li class="muted">and {d.conflicts.length - 8} more</li>{/if}
      </ul>
    {/if}
    <div class="choices">
      <button class="choice" data-autofocus onclick={() => close("replace")}>
        <strong>Replace</strong>
        <span>{one?.destDir && one?.srcDir ? "Merge the folders, replacing files with the same name" : "Overwrite what's already here"}</span>
      </button>
      <button class="choice" onclick={() => close("keepBoth")}>
        <strong>Keep both</strong>
        <span>Add a number to the incoming {d.conflicts.length === 1 ? "item's" : "items'"} name</span>
      </button>
      <button class="choice" onclick={() => close("skip")}>
        <strong>Skip</strong>
        <span>Leave {d.conflicts.length === 1 ? "this item" : "these items"} where they are</span>
      </button>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => close(null)}>Cancel {d.mode === "copy" ? "copy" : "move"}</button>
    {/snippet}
  </Modal>
{:else if d?.kind === "choice"}
  <Modal title={d.title} onclose={() => close(null)}>
    <p class="msg">{d.message}</p>
    {#snippet footer()}
      {#each d.choices as c}
        <button class={c.style === "primary" ? "btn primary" : c.style === "danger" ? "btn danger" : "btn"} data-autofocus={c.style === "primary" ? "" : undefined} onclick={() => close(c.value)}>{c.label}</button>
      {/each}
    {/snippet}
  </Modal>
{:else if d?.kind === "prompt"}
  <Modal title={d.title} onclose={() => close(null)}>
    <label class="lbl">
      {d.label}
      <input class="field" bind:value={promptValue} onkeydown={(e) => e.key === "Enter" && close(promptValue)} />
    </label>
    {#snippet footer()}
      <button class="btn" onclick={() => close(null)}>Cancel</button>
      <button class="btn primary" onclick={() => close(promptValue)}>{d.confirm}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .msg {
    margin: 4px 0 0;
    color: var(--text-2);
    line-height: 1.5;
  }
  .compare {
    display: grid;
    gap: 8px;
    margin: 6px 0 14px;
  }
  .side {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .side div {
    display: flex;
    flex-direction: column;
  }
  .names {
    margin: 4px 0 14px;
    padding-left: 18px;
    color: var(--text-2);
  }
  .choices {
    display: grid;
    gap: 6px;
  }
  .choice {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 10px 14px;
    border-radius: var(--r-md);
    border: 1px solid var(--line);
    text-align: left;
  }
  .choice:hover,
  .choice:focus-visible {
    border-color: var(--ink);
    background: var(--sel);
    outline: none;
  }
  .choice span {
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  .lbl {
    display: grid;
    gap: 6px;
    color: var(--text-2);
  }
</style>
