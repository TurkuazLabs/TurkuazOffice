// @vitest-environment jsdom
// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/theme-preference.tool.test.ts
// Amac: Kalici tema tercihi ve runtime root token binding testi
// Modul - FileType: Test - TypeScript
// Version: 0.13.1
// Aciklama: Bozuk storage fallback, tercih kaydi ve dataset, dokuman DOM korunumu
// Bagimli Oldugu Katman: Tool -> Config

import { afterEach, describe, expect, it } from "vitest";
import { ThemePreferenceTool } from "./theme-preference.tool";
import { DEFAULT_THEME_PREFERENCE, THEME_STORAGE_KEY } from "../config/theme";
afterEach(() => { localStorage.removeItem(THEME_STORAGE_KEY); delete document.documentElement.dataset.officeTheme; });
describe("ThemePreferenceTool", () => {
  it("loads safe defaults, persists valid preferences and rejects malformed stored input", () => {
    const tool = new ThemePreferenceTool();
    expect(tool.load()).toEqual(DEFAULT_THEME_PREFERENCE);
    const p = {...DEFAULT_THEME_PREFERENCE, selection:"turkuaz" as const};
    expect(tool.save(p)).toBe(true);
    expect(new ThemePreferenceTool().load()).toEqual(p);
    localStorage.setItem(THEME_STORAGE_KEY, "{bad");
    expect(tool.load()).toEqual(DEFAULT_THEME_PREFERENCE);
    localStorage.setItem(THEME_STORAGE_KEY, JSON.stringify({...p, darkStart:"07:00"}));
    expect(tool.load()).toEqual(DEFAULT_THEME_PREFERENCE);
  });
  it("changes only the root theme attribute without replacing focused document input", () => {
    const input = document.createElement("input");
    input.value = "draft";
    document.body.append(input);
    input.focus();
    try {
      const tool = new ThemePreferenceTool();
      tool.apply("turkuaz");
      expect(document.documentElement.dataset.officeTheme).toBe("turkuaz");
      tool.apply("dark");
      expect(document.documentElement.dataset.officeTheme).toBe("dark");
      expect(document.activeElement).toBe(input);
      expect(input.value).toBe("draft");
    } finally { input.remove(); }
  });
});
