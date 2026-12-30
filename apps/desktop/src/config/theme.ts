// Dosya Yolu: REPO_ROOT/apps/desktop/src/config/theme.ts
// Amac: Desktop gorunum tercihleri ve merkezi theme policy kontrati
// Modul - FileType: Config - TypeScript
// Version: 0.13.1
// Aciklama: BURAK-THEME-001 v3.6.0, pin 95f9ea8361a83fe71d93b470db725437115c9476
// Bagimli Oldugu Katman: Config

export const THEME_SELECTIONS = ["auto", "light", "dark", "turkuaz"] as const;
export const THEME_METHODS = ["time", "system"] as const;
export type ThemeSelection = typeof THEME_SELECTIONS[number];
export type ThemeMethod = typeof THEME_METHODS[number];
export type ResolvedTheme = Exclude<ThemeSelection, "auto">;
export type SystemTheme = "light" | "dark" | null;
export interface ThemePreference {
  readonly selection: ThemeSelection;
  readonly method: ThemeMethod;
  readonly lightStart: string;
  readonly darkStart: string;
}
export const DEFAULT_THEME_PREFERENCE: ThemePreference = Object.freeze({
  selection: "auto", method: "time", lightStart: "07:00", darkStart: "19:00",
});
export const THEME_STORAGE_KEY = "turkuaz-office.ui-theme.v1";
export const THEME_REFRESH_INTERVAL_MS = 15_000;
export const THEME_SYSTEM_DARK_QUERY = "(prefers-color-scheme: dark)";
export const THEME_SYSTEM_LIGHT_QUERY = "(prefers-color-scheme: light)";
export function timeMinutes(value: unknown): number | null {
  if (typeof value !== "string" || !/^(?:[01]\d|2[0-3]):[0-5]\d$/.test(value)) return null;
  return Number(value.slice(0, 2)) * 60 + Number(value.slice(3));
}
export function isThemePreference(value: unknown): value is ThemePreference {
  if (typeof value !== "object" || value === null) return false;
  const p = value as Partial<ThemePreference>;
  return THEME_SELECTIONS.some(s => s === p.selection)
    && THEME_METHODS.some(m => m === p.method)
    && timeMinutes(p.lightStart) !== null && timeMinutes(p.darkStart) !== null
    && p.lightStart !== p.darkStart;
}
