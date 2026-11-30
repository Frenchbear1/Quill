import { getCurrentWindow } from "@tauri-apps/api/window";
import { settings, sys } from "./store.svelte";

const media = typeof window !== "undefined" ? window.matchMedia("(prefers-color-scheme: dark)") : null;

export function resolvedTheme(): "light" | "dark" {
  if (settings.theme !== "system") return settings.theme;
  return media?.matches ? "dark" : "light";
}

let lastWindowTheme: string | null = null;

export function applyTheme() {
  const root = document.documentElement;
  const theme = resolvedTheme();
  root.dataset.theme = theme;
  const sp = Math.max(0, Math.min(100, settings.spacing ?? 75)) / 100;
  root.dataset.density = sp < 0.5 ? "compact" : "comfortable";
  // Row height used across the app (sidebar, menus, lists): 22 px … 36 px.
  root.style.setProperty("--row", `${Math.round(22 + 14 * sp)}px`);
  root.classList.toggle("mica", sys.mica);

  const accent = settings.accent === "system" ? sys.accent : settings.accent;
  if (accent) {
    // Keep the ink readable: lift it in dark mode, deepen it in light mode.
    root.style.setProperty(
      "--ink",
      theme === "dark" ? `color-mix(in srgb, ${accent} 72%, white)` : `color-mix(in srgb, ${accent} 92%, black)`,
    );
    root.style.setProperty(
      "--ink-strong",
      theme === "dark" ? `color-mix(in srgb, ${accent} 60%, white)` : `color-mix(in srgb, ${accent} 78%, black)`,
    );
  } else {
    root.style.removeProperty("--ink");
    root.style.removeProperty("--ink-strong");
  }

  // Mica tints itself from the window theme.
  const wanted = settings.theme === "system" ? "system" : theme;
  if (wanted !== lastWindowTheme) {
    lastWindowTheme = wanted;
    getCurrentWindow()
      .setTheme(settings.theme === "system" ? null : theme)
      .catch(() => {});
  }
}

media?.addEventListener("change", () => applyTheme());
