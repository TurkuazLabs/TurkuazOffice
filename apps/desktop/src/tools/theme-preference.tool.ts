// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/theme-preference.tool.ts
// Amac: Desktop gorunum tercihi kaliciligi ve sistem/yerel saat adapteri
// Modul - FileType: Tool - TypeScript
// Version: 0.13.1
// Aciklama: LocalStorage, media query, focus, resume ve saat polling sinirlarini View'dan ayirir
// Bagimli Oldugu Katman: Tool -> Config

import {
  DEFAULT_THEME_PREFERENCE, isThemePreference, THEME_REFRESH_INTERVAL_MS, THEME_STORAGE_KEY,
  THEME_SYSTEM_DARK_QUERY, THEME_SYSTEM_LIGHT_QUERY,
  type ResolvedTheme, type SystemTheme, type ThemePreference,
} from "../config/theme";

export interface ThemePreferenceEnvironment {
  load(): ThemePreference;
  save(preference: ThemePreference): boolean;
  now(): Date;
  systemTheme(): SystemTheme;
  apply(theme: ResolvedTheme): void;
  observe(onChange: () => void): () => void;
}
export class ThemePreferenceTool implements ThemePreferenceEnvironment {
  public load(): ThemePreference {
    try {
      const raw = window.localStorage.getItem(THEME_STORAGE_KEY);
      const value: unknown = raw === null ? null : JSON.parse(raw);
      return isThemePreference(value) ? value : DEFAULT_THEME_PREFERENCE;
    } catch {
      return DEFAULT_THEME_PREFERENCE;
    }
  }
  public save(preference: ThemePreference): boolean {
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, JSON.stringify(preference));
      return true;
    } catch {
      return false;
    }
  }
  public now(): Date { return new Date(); }
  public systemTheme(): SystemTheme {
    try {
      if (window.matchMedia(THEME_SYSTEM_DARK_QUERY).matches) return "dark";
      if (window.matchMedia(THEME_SYSTEM_LIGHT_QUERY).matches) return "light";
    } catch {
      // Time resolver remains usable if the operating-system query is absent.
    }
    return null;
  }
  public apply(theme: ResolvedTheme): void {
    document.documentElement.dataset.officeTheme = theme;
  }
  public observe(onChange: () => void): () => void {
    const queries: MediaQueryList[] = [];
    try {
      for (const query of [THEME_SYSTEM_DARK_QUERY, THEME_SYSTEM_LIGHT_QUERY]) {
        const media = window.matchMedia(query);
        if (typeof media.addEventListener === "function") {
          media.addEventListener("change", onChange);
          queries.push(media);
        }
      }
    } catch {
      // Focus, resume and clock polling still re-evaluate time preferences.
    }
    window.addEventListener("focus", onChange);
    document.addEventListener("visibilitychange", onChange);
    const timer = window.setInterval(onChange, THEME_REFRESH_INTERVAL_MS);
    return () => {
      queries.forEach(media => media.removeEventListener("change", onChange));
      window.removeEventListener("focus", onChange);
      document.removeEventListener("visibilitychange", onChange);
      window.clearInterval(timer);
    };
  }
}
