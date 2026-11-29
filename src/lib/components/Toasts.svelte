<script lang="ts">
  import { X, CircleCheck, CircleAlert, Info } from "@lucide/svelte";
  import { dismissToast, toasts } from "../store.svelte";
</script>

<div class="toasts" aria-live="polite">
  {#each toasts as t (t.id)}
    <div class="toast {t.kind}" role={t.kind === "error" ? "alert" : "status"}>
      <span class="ic">
        {#if t.kind === "success"}<CircleCheck size={16} />{:else if t.kind === "error"}<CircleAlert size={16} />{:else}<Info size={16} />{/if}
      </span>
      <span class="text">{t.text}</span>
      {#if t.action}
        <button class="act" onclick={() => { t.action?.run(); dismissToast(t.id); }}>{t.action.label}</button>
      {/if}
      <button class="x" aria-label="Dismiss" onclick={() => dismissToast(t.id)}><X size={13} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 40px;
    z-index: 95;
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-end;
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    max-width: 420px;
    padding: 10px 8px 10px 12px;
    border-radius: 10px;
    background: var(--raised);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-pop);
    animation: slide 0.18s var(--ease);
  }
  .ic {
    display: grid;
    margin-top: 1px;
    color: var(--text-2);
  }
  .success .ic {
    color: var(--ok);
  }
  .error .ic {
    color: var(--danger);
  }
  .text {
    flex: 1;
    white-space: pre-line;
    line-height: 1.4;
    padding-top: 1px;
  }
  .act {
    font-weight: 600;
    color: var(--ink);
    padding: 2px 8px;
    border-radius: 5px;
  }
  .act:hover {
    background: var(--sel);
  }
  .x {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 5px;
    color: var(--text-3);
  }
  .x:hover {
    background: var(--hover);
    color: var(--text);
  }
  @keyframes slide {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
