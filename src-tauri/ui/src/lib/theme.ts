// The app-wide color theme: follow the system, or always dark or light. Kept per computer in
// localStorage, like the sidebar width, and applied through `data-theme` (see app.css).

export type Theme = "auto" | "dark" | "light";

export const THEMES: readonly { value: Theme; label: string }[] = [
  { value: "auto", label: "Auto" },
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
];

const THEME_KEY = "rcg.theme";

/** Reads a stored theme. Anything unknown follows the system. */
export const parseTheme = (raw: string | null): Theme => (raw === "dark" || raw === "light" ? raw : "auto");

export function storedTheme(): Theme {
  try {
    return parseTheme(localStorage.getItem(THEME_KEY));
  } catch {
    return "auto";
  }
}

export function storeTheme(theme: Theme): void {
  try {
    if (theme === "auto") localStorage.removeItem(THEME_KEY);
    else localStorage.setItem(THEME_KEY, theme);
  } catch {
    // Ignore storage errors in restricted webviews.
  }
}

/** Colors the page. The window frame is colored by `setWindowTheme` in api.ts. */
export function applyTheme(theme: Theme): void {
  if (theme === "auto") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}
