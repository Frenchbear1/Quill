// xterm.js setup. Loaded only when you first open a terminal.

import { Terminal, type ITheme } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import "@xterm/xterm/css/xterm.css";
import type { TermSettings } from "../store.svelte";

type Palette = Omit<ITheme, "background"> & { background: string };

const ansiDark = {
  black: "#1d1b2c",
  red: "#ff6b81",
  green: "#5fd38d",
  yellow: "#f2c94c",
  blue: "#7aa2ff",
  magenta: "#c792ea",
  cyan: "#5ccfe6",
  white: "#d9d7e6",
  brightBlack: "#6b6880",
  brightRed: "#ff8a9b",
  brightGreen: "#7ee2a8",
  brightYellow: "#ffd97a",
  brightBlue: "#9dbaff",
  brightMagenta: "#dcb0ff",
  brightCyan: "#8be4f2",
  brightWhite: "#ffffff",
};

const ansiLight = {
  black: "#1d1b2c",
  red: "#c4314b",
  green: "#1f8a56",
  yellow: "#a86b00",
  blue: "#2f5fd6",
  magenta: "#9b3fb0",
  cyan: "#0f7a8a",
  white: "#7c7a8e",
  brightBlack: "#5f5c74",
  brightRed: "#d9465f",
  brightGreen: "#25a466",
  brightYellow: "#c28100",
  brightBlue: "#4677f0",
  brightMagenta: "#b452c9",
  brightCyan: "#1592a3",
  brightWhite: "#1d1b2c",
};

function css(name: string, fallback: string) {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return v || fallback;
}

/** Resolve a CSS colour (including color-mix and variables) to rgb. */
function resolve(color: string): string {
  const probe = document.createElement("span");
  probe.style.color = color;
  probe.style.display = "none";
  document.body.appendChild(probe);
  const out = getComputedStyle(probe).color;
  probe.remove();
  return out || color;
}

export function palette(name: TermSettings["theme"]): Palette {
  const dark = document.documentElement.dataset.theme === "dark";
  switch (name) {
    case "midnight":
      return { ...ansiDark, background: "#0e0f16", foreground: "#e6e4f2", cursor: "#9d8cff", selectionBackground: "#3a3366" };
    case "ocean":
      return { ...ansiDark, background: "#0b1d2a", foreground: "#d5e6f2", cursor: "#5ccfe6", selectionBackground: "#1f4a63", blue: "#6cb6ff" };
    case "ember":
      return { ...ansiDark, background: "#1b1412", foreground: "#f1e2d8", cursor: "#ff9d5c", selectionBackground: "#5a3424", yellow: "#ffb86b" };
    case "paper":
      return { ...ansiLight, background: "#ffffff", foreground: "#1d1b2c", cursor: "#5b47e6", selectionBackground: "#d9d3ff" };
    default: {
      const ink = resolve(css("--ink", "#5b47e6"));
      return {
        ...(dark ? ansiDark : ansiLight),
        background: resolve(dark ? "#1b1a23" : "#ffffff"),
        foreground: resolve(css("--text", dark ? "#ecebf4" : "#1d1b2c")),
        cursor: ink,
        cursorAccent: dark ? "#1b1a23" : "#ffffff",
        selectionBackground: resolve(`color-mix(in srgb, ${ink} 30%, transparent)`),
      };
    }
  }
}

function withAlpha(rgb: string, alpha: number): string {
  if (alpha >= 1) return rgb;
  const m = rgb.match(/\d+(\.\d+)?/g);
  if (!m || m.length < 3) return rgb;
  return `rgba(${m[0]}, ${m[1]}, ${m[2]}, ${alpha})`;
}

export function themeFor(s: TermSettings): ITheme {
  const p = palette(s.theme);
  const bg = resolve(p.background);
  return { ...p, background: withAlpha(bg, s.opacity) };
}

export type Live = {
  term: Terminal;
  fit: FitAddon;
  apply: (s: TermSettings) => void;
  dispose: () => void;
};

export function createTerminal(
  el: HTMLElement,
  s: TermSettings,
  handlers: { onOpenLink: (url: string) => void; onToggle: () => void },
): Live {
  const term = new Terminal({
    fontFamily: `"${s.fontFamily}", "Cascadia Mono", "Cascadia Code", Consolas, monospace`,
    fontSize: s.fontSize,
    lineHeight: 1.15,
    cursorStyle: s.cursor,
    cursorBlink: s.blink,
    cursorInactiveStyle: "outline",
    allowTransparency: s.opacity < 1,
    theme: themeFor(s),
    scrollback: 5000,
    smoothScrollDuration: 0,
    macOptionIsMeta: true,
    rightClickSelectsWord: false,
    drawBoldTextInBrightColors: true,
    // Windows shells run on ConPTY, which reflows lines itself.
    ...(navigator.userAgent.includes("Windows") ? { windowsPty: { backend: "conpty" as const } } : {}),
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  // Paint the padding around the text in the terminal's own colour.
  el.style.backgroundColor = themeFor(s).background ?? "";
  term.loadAddon(new WebLinksAddon((_e, uri) => handlers.onOpenLink(uri)));
  term.open(el);

  // GPU rendering when it works; the built-in renderer otherwise.
  import("@xterm/addon-webgl")
    .then(({ WebglAddon }) => {
      try {
        const gl = new WebglAddon();
        gl.onContextLoss(() => gl.dispose());
        term.loadAddon(gl);
      } catch {
        /* fall back silently */
      }
    })
    .catch(() => {});

  // Windows Terminal-style clipboard: Ctrl+C copies when text is selected
  // (otherwise it's the usual "stop"), Ctrl+V pastes.
  term.attachCustomKeyEventHandler((e) => {
    if (e.type !== "keydown") return true;
    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (ctrl && key === "c" && term.hasSelection()) {
      navigator.clipboard.writeText(term.getSelection()).catch(() => {});
      term.clearSelection();
      return false;
    }
    if (ctrl && e.shiftKey && key === "c") {
      if (term.hasSelection()) navigator.clipboard.writeText(term.getSelection()).catch(() => {});
      return false;
    }
    if (ctrl && key === "v") {
      e.preventDefault();
      navigator.clipboard
        .readText()
        .then((t) => t && term.paste(t))
        .catch(() => {});
      return false;
    }
    if (ctrl && key === "`") {
      handlers.onToggle();
      return false;
    }
    // Let Quill handle tab switching.
    if (ctrl && key === "tab") return false;
    return true;
  });

  // Right-click: copy the selection, or paste when nothing is selected.
  const onContext = (e: MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (term.hasSelection()) {
      navigator.clipboard.writeText(term.getSelection()).catch(() => {});
      term.clearSelection();
    } else {
      navigator.clipboard
        .readText()
        .then((t) => t && term.paste(t))
        .catch(() => {});
    }
  };
  el.addEventListener("contextmenu", onContext);

  return {
    term,
    fit,
    apply(s2: TermSettings) {
      term.options.fontFamily = `"${s2.fontFamily}", "Cascadia Mono", "Cascadia Code", Consolas, monospace`;
      term.options.fontSize = s2.fontSize;
      term.options.cursorStyle = s2.cursor;
      term.options.cursorBlink = s2.blink;
      term.options.allowTransparency = s2.opacity < 1;
      const theme = themeFor(s2);
      term.options.theme = theme;
      el.style.backgroundColor = theme.background ?? "";
      try {
        fit.fit();
      } catch {
        /* hidden */
      }
    },
    dispose() {
      el.removeEventListener("contextmenu", onContext);
      term.dispose();
    },
  };
}
