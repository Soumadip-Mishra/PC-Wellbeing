// Light or dark, from the theme setting or the system preference. The
// choice is also kept in localStorage so the first paint already matches,
// before the settings load from Rust.

import type { Theme } from "./api";

const KEY = "pcw-theme";
const DARK = "(prefers-color-scheme: dark)";

function stored(): Theme {
  const value = localStorage.getItem(KEY);
  return value === "light" || value === "dark" ? value : "system";
}

let current: Theme = "system";

/** The colors `theme` shows with the system set to dark or not. */
export function resolveTheme(theme: Theme, systemDark: boolean): "light" | "dark" {
  if (theme === "system") return systemDark ? "dark" : "light";
  return theme;
}

function paint() {
  document.documentElement.dataset.theme = resolveTheme(current, window.matchMedia(DARK).matches);
}

/** Paints the remembered theme and follows system changes. Call once before rendering. */
export function initTheme() {
  current = stored();
  paint();
  window.matchMedia(DARK).addEventListener("change", paint);
}

export function applyTheme(theme: Theme) {
  current = theme;
  localStorage.setItem(KEY, theme);
  paint();
}
