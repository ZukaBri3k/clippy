import { getCurrentWindow } from "@tauri-apps/api/window";

/** `system` follows the appearance of macOS. */
export type Theme = "system" | "light" | "dark";

const KEY = "theme";
const systemIsDark = window.matchMedia("(prefers-color-scheme: dark)");

export function savedTheme(): Theme {
  const saved = localStorage.getItem(KEY);
  return saved === "light" || saved === "dark" ? saved : "system";
}

export function applyTheme(theme: Theme) {
  const dark = theme === "dark" || (theme === "system" && systemIsDark.matches);
  document.documentElement.classList.toggle("dark", dark);
}

/** The title bar belongs to macOS: without its answer, only the page changes. */
const applyToWindow = (theme: Theme) =>
  void getCurrentWindow()
    .setTheme(theme === "system" ? null : theme)
    .catch(() => {});

export function saveTheme(theme: Theme) {
  localStorage.setItem(KEY, theme);
  applyTheme(theme);
  applyToWindow(theme);
}

/** To be called before the first display, which then has the right colours. */
export function startTheme() {
  applyTheme(savedTheme());
  applyToWindow(savedTheme());
  systemIsDark.addEventListener("change", () => applyTheme(savedTheme()));
}
