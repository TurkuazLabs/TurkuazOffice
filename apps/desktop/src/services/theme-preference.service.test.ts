// Dosya Yolu: REPO_ROOT/apps/desktop/src/services/theme-preference.service.test.ts
// Amac: Merkezi resolver fixture'lari, runtime tercih ve persistence regresyonu
// Modul - FileType: Test - TypeScript
// Version: 0.13.1
// Aciklama: 18 pozitif ve 7 negatif DevStandards case, clock, system fallback, reset ve lifecycle
// Bagimli Oldugu Katman: Service -> Config -> Tool

import { describe, expect, it, vi } from "vitest";
import { DEFAULT_THEME_PREFERENCE, isThemePreference, type ThemePreference, type SystemTheme } from "../config/theme";
import cases from "../config/theme-resolution-cases.json";
import { ThemePreferenceService, resolveTheme } from "./theme-preference.service";
import type { ThemePreferenceEnvironment } from "../tools/theme-preference.tool";

describe("DevStandards theme resolver", () => {
  it.each(cases.cases)("$id", ({input, expected}) => {
    const preference = { selection: input.selection, method: input.method, lightStart: input.light_start, darkStart: input.dark_start };
    expect(isThemePreference(preference)).toBe(true);
    expect(resolveTheme(preference as ThemePreference, input.now, input.system_theme as SystemTheme)).toEqual(expected);
  });
  it.each(cases.invalid_cases)("$id is rejected", ({field, value}) => {
    const fieldMap: Readonly<Record<string,string>> = {light_start:"lightStart", dark_start:"darkStart"};
    const patch = field === "now" || field === "system_theme" ? {} : {[fieldMap[field] ?? field]: value};
    const preference = {...DEFAULT_THEME_PREFERENCE, ...patch};
    expect(() => resolveTheme(preference, field === "now" ? value : "12:00", field === "system_theme" ? value as SystemTheme : null)).toThrow();
  });
});

describe("ThemePreferenceService", () => {
  it("updates at clock/focus/system events, persists manual selections, rejects invalid input and resets only theme", () => {
    let now = new Date(2026, 0, 1, 6, 59);
    let systemTheme: SystemTheme = null;
    let callback: (() => void) | undefined;
    const stop = vi.fn();
    const apply = vi.fn();
    const save = vi.fn().mockReturnValue(true);
    const env: ThemePreferenceEnvironment = {
      load: () => DEFAULT_THEME_PREFERENCE, save, now: () => now,
      systemTheme: () => systemTheme, apply,
      observe: fn => { callback = fn; return stop; },
    };
    const service = new ThemePreferenceService(env);
    const cleanup = service.start();
    expect(service.resolution().theme).toBe("dark");
    now = new Date(2026, 0, 1, 7, 0);
    callback?.();
    expect(service.resolution().theme).toBe("light");
    expect(service.update({...DEFAULT_THEME_PREFERENCE, method:"system"})).toBe(true);
    expect(service.resolution()).toEqual({theme:"light", fallback:true});
    expect(service.systemAvailable()).toBe(false);
    systemTheme = "dark";
    callback?.();
    expect(service.resolution()).toEqual({theme:"dark", fallback:false});
    expect(service.systemAvailable()).toBe(true);
    expect(service.update({...DEFAULT_THEME_PREFERENCE, selection:"turkuaz"})).toBe(true);
    now = new Date(2026, 0, 1, 23, 0);
    callback?.();
    expect(service.resolution().theme).toBe("turkuaz");
    expect(apply).toHaveBeenLastCalledWith("turkuaz");
    expect(save).toHaveBeenLastCalledWith({...DEFAULT_THEME_PREFERENCE, selection:"turkuaz"});
    expect(service.update({...DEFAULT_THEME_PREFERENCE, darkStart:"07:00"})).toBe(false);
    expect(service.preference().selection).toBe("turkuaz");
    service.reset();
    expect(service.preference()).toEqual(DEFAULT_THEME_PREFERENCE);
    expect(service.resolution().theme).toBe("dark");
    cleanup();
    expect(stop).toHaveBeenCalledOnce();
  });
  it("retains runtime preference but reports persistence failure", () => {
    const env: ThemePreferenceEnvironment = {
      load: () => DEFAULT_THEME_PREFERENCE, save: () => false, now: () => new Date(2026, 0, 1, 12),
      systemTheme: () => null, apply: vi.fn(), observe: () => () => {},
    };
    const service = new ThemePreferenceService(env);
    expect(service.update({...DEFAULT_THEME_PREFERENCE, selection: "dark"})).toBe(true);
    expect(service.persisted()).toBe(false);
    expect(service.resolution().theme).toBe("dark");
  });
});
