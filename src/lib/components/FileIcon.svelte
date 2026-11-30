<script lang="ts">
  import { isWindows, iconUrl, thumbUrl } from "../api";
  import { kindColor, kindOf, nativeIconExts, thumbExts } from "../filetypes";
  import { extOf } from "../fmt";
  import { lookFor } from "../looks.svelte";
  import { settings } from "../store.svelte";

  let {
    name,
    dir = false,
    path = "",
    modified = 0,
    size = 20,
    thumb = false,
    link = false,
    look: forced = undefined,
  }: {
    name: string;
    dir?: boolean;
    path?: string;
    modified?: number;
    size?: number;
    thumb?: boolean;
    link?: boolean;
    /** show this look instead of the saved one (for previews) */
    look?: { color?: string; emoji?: string };
  } = $props();

  const ext = $derived(dir ? "" : extOf(name));
  const kind = $derived(kindOf({ n: name, d: dir }));
  const look = $derived(forced ?? lookFor(path));
  const style = $derived(settings.iconStyle ?? "quill");
  const color = $derived(look?.color ?? (style === "simple" ? "var(--text-2)" : kindColor[kind]));
  // Folder colour: the item's own, else the one chosen in Settings, else the theme's.
  const folder = $derived(look?.color ?? (settings.folderColor || ""));
  const native = $derived(
    isWindows && !!path && !look?.color && (style === "windows" ? true : !dir && nativeIconExts.has(ext)),
  );
  const wantsThumb = $derived(thumb && !dir && path && thumbExts.has(ext));
  let failed = $state(false);
  let thumbFailed = $state(false);
  const label = $derived(ext.length <= 4 ? ext.toUpperCase() : ext.slice(0, 4).toUpperCase());
</script>

<span class="fi" style:width="{size}px" style:height="{size}px">
{#if wantsThumb && !thumbFailed}
  <img
    class="thumb"
    src={thumbUrl(path, Math.min(256, size * 2), modified)}
    alt=""
    width={size}
    height={size}
    loading="lazy"
    decoding="async"
    draggable="false"
    onerror={() => (thumbFailed = true)}
  />
{:else if native && !failed}
  <img
    class="native"
    src={iconUrl(path, size > 32 ? 64 : 32, modified)}
    alt=""
    width={size}
    height={size}
    decoding="async"
    draggable="false"
    onerror={() => (failed = true)}
  />
{:else if dir && style === "simple"}
  <svg class="ic" width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
    <path d="M4 9.2a2 2 0 0 1 2-2h6.4c.5 0 1 .2 1.4.6l1.9 1.9H26a2 2 0 0 1 2 2v13.1a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z" fill="none" stroke={folder || "var(--text-2)"} stroke-width="1.8" stroke-linejoin="round" />
    <path d="M4 13.5h24" stroke={folder || "var(--text-2)"} stroke-width="1.8" />
  </svg>
{:else if dir}
  <svg class="ic" width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
    <path d="M3 8.6a2.1 2.1 0 0 1 2.1-2.1h6.8c.6 0 1.1.2 1.5.6l2 2h11.5a2.1 2.1 0 0 1 2.1 2.1v14.2a2.1 2.1 0 0 1-2.1 2.1H5.1A2.1 2.1 0 0 1 3 25.4z" fill={folder ? `color-mix(in srgb, ${folder} 62%, #000 0%)` : "var(--folder-back)"} opacity={folder ? 0.72 : 1} />
    <path d="M3 13.1a2.1 2.1 0 0 1 2.1-2.1h21.8a2.1 2.1 0 0 1 2.1 2.1v12.3a2.1 2.1 0 0 1-2.1 2.1H5.1A2.1 2.1 0 0 1 3 25.4z" fill={folder || "var(--folder)"} />
    <path d="M3 13.1a2.1 2.1 0 0 1 2.1-2.1h21.8a2.1 2.1 0 0 1 2.1 2.1v.9H3z" fill="#fff" opacity=".18" />
    {#if link}
      <circle cx="9" cy="23" r="5" fill="var(--surface)" />
      <path d="M7 24.5l4-4m-2.6 0H11v2.6" fill="none" stroke="var(--text)" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    {/if}
  </svg>
{:else}
  <svg class="ic" width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
    <path d="M7.5 2.5h11.3c.4 0 .8.2 1.1.4l6.6 6.6c.3.3.4.7.4 1.1v17.9a1.5 1.5 0 0 1-1.5 1.5h-17.9A1.5 1.5 0 0 1 6 28.5v-24.5a1.5 1.5 0 0 1 1.5-1.5z" fill="var(--surface)" stroke={color} stroke-opacity=".55" />
    <path d="M18.6 2.6v5.9c0 .8.7 1.5 1.5 1.5h5.9" fill="none" stroke={color} stroke-opacity=".55" />
    {#if size >= 40 && label}
      <rect x="3" y="17" width="20" height="9" rx="2" fill={color} />
      <text x="13" y="23.6" text-anchor="middle" font-size={label.length > 3 ? 5.2 : 6} font-weight="700" fill="#fff" font-family="Segoe UI, system-ui, sans-serif">{label}</text>
    {:else}
      <rect x="9.5" y="16" width="13" height="2.2" rx="1.1" fill={color} />
      <rect x="9.5" y="20.5" width="9" height="2.2" rx="1.1" fill={color} opacity=".45" />
    {/if}
  </svg>
{/if}
{#if look?.emoji}
  <span class="badge" style:font-size="{Math.max(9, Math.round(size * 0.4))}px">{look.emoji}</span>
{/if}
</span>

<style>
  .fi {
    position: relative;
    display: inline-grid;
    place-items: center;
    flex: none;
  }
  .badge {
    position: absolute;
    right: -3px;
    bottom: -3px;
    line-height: 1;
    filter: drop-shadow(0 0 1px var(--surface)) drop-shadow(0 0 1px var(--surface));
    pointer-events: none;
  }
  img,
  svg {
    display: block;
    flex: none;
  }
  .thumb {
    object-fit: contain;
    border-radius: 3px;
  }
  .native {
    object-fit: contain;
  }
</style>
