// Pointer-based drag and drop between the file view, sidebar, breadcrumbs
// and tabs. (HTML5 drag-and-drop is reserved by Windows for files dropped in
// from other apps, which Tauri hands us separately.)

import { defaultDropMode, transfer } from "./actions";
import { basename, dirname } from "./fmt";
import { app, ui } from "./store.svelte";

const THRESHOLD = 6;

function samePath(a: string, b: string) {
  return a.toLowerCase().replace(/[\\/]+$/, "") === b.toLowerCase().replace(/[\\/]+$/, "");
}

function validTarget(target: string, sources: string[]): boolean {
  return !sources.some((s) => {
    if (samePath(s, target)) return true; // onto itself
    const parent = dirname(s);
    if (parent && samePath(parent, target)) return true; // where it already is
    const t = target.toLowerCase();
    const sl = s.toLowerCase().replace(/[\\/]+$/, "");
    return t.startsWith(sl + "\\") || t.startsWith(sl + "/"); // into its own child
  });
}

let lastOver: HTMLElement | null = null;
function highlight(el: HTMLElement | null) {
  if (lastOver === el) return;
  lastOver?.classList.remove("drop-over");
  el?.classList.add("drop-over");
  lastOver = el;
}

/** Call from pointerdown on a selected item. Resolves once the drag ends (or never starts). */
export function beginItemDrag(start: PointerEvent, sources: string[], onClickInstead: () => void) {
  const x0 = start.clientX;
  const y0 = start.clientY;
  let dragging = false;
  let hoverTab = -1;
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;

  const move = (e: PointerEvent) => {
    if (!dragging) {
      if (Math.hypot(e.clientX - x0, e.clientY - y0) < THRESHOLD) return;
      dragging = true;
      document.body.classList.add("dragging");
      ui.dragging = {
        count: sources.length,
        label: sources.length === 1 ? basename(sources[0]) : `${sources.length} items`,
        x: e.clientX,
        y: e.clientY,
        target: null,
        copy: false,
      };
    }
    const el = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-drop-path]") ?? null;
    const target = el?.dataset.dropPath ?? null;
    const ok = target && validTarget(target, sources) ? target : null;
    highlight(ok ? el : null);
    const copy = e.ctrlKey || (!e.shiftKey && ok ? defaultDropMode(sources, ok) === "copy" : false);
    if (ui.dragging) {
      ui.dragging.x = e.clientX;
      ui.dragging.y = e.clientY;
      ui.dragging.target = ok ? basename(ok) : null;
      ui.dragging.copy = copy;
    }
    // Hovering a tab switches to it, like a browser.
    const tabIndex = el?.dataset.tabIndex !== undefined ? Number(el.dataset.tabIndex) : -1;
    if (tabIndex !== hoverTab) {
      hoverTab = tabIndex;
      clearTimeout(hoverTimer);
      if (tabIndex >= 0) hoverTimer = setTimeout(() => (app.active = tabIndex), 550);
    }
  };

  const end = (e: PointerEvent | KeyboardEvent, cancelled: boolean) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("keydown", key, true);
    clearTimeout(hoverTimer);
    document.body.classList.remove("dragging");
    const target = lastOver?.dataset.dropPath ?? null;
    highlight(null);
    const wasDragging = dragging;
    ui.dragging = null;
    if (!wasDragging) {
      if (!cancelled) onClickInstead();
      return;
    }
    // Swallow the click that follows the drop.
    const swallow = (c: MouseEvent) => c.stopPropagation();
    window.addEventListener("click", swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);
    if (cancelled || !target) return;
    const mode = e.ctrlKey ? "copy" : e.shiftKey ? "move" : defaultDropMode(sources, target);
    transfer(sources, target, mode);
  };

  const up = (e: PointerEvent) => end(e, false);
  const key = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      end(e, true);
    }
  };

  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("keydown", key, true);
}
