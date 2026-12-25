// Dosya Yolu: REPO_ROOT/apps/desktop/src/services/theme-preference.service.ts
// Amac: Tek tema cozumleyicisi ve gecis/tercih orkestrasyonu
// Modul - FileType: Service - TypeScript
// Version: 0.13.1
// Aciklama: Manuel tercih, gece yarisi araliklari, sistem fallback, kalicilik; acik belge yeniden mount edilmez
// Bagimli Oldugu Katman: Service -> Tool -> Config

import { createSignal } from "solid-js";
import {
  DEFAULT_THEME_PREFERENCE, isThemePreference, timeMinutes,
  type ResolvedTheme, type SystemTheme, type ThemePreference,
} from "../config/theme";
import type { ThemePreferenceEnvironment } from "../tools/theme-preference.tool";

export interface ThemeResolution { readonly theme: ResolvedTheme; readonly fallback: boolean; }
export function resolveTheme(preference: ThemePreference, now: string, systemTheme: SystemTheme): ThemeResolution {
  const minute = timeMinutes(now);
  if (!isThemePreference(preference) || minute === null ||
      ![null, "light", "dark"].includes(systemTheme)) throw new RangeError("Invalid theme resolution input");
  if (preference.selection !== "auto") return { theme: preference.selection, fallback: false };
  if (preference.method === "system" && systemTheme !== null) return { theme: systemTheme, fallback: false };
  const start = timeMinutes(preference.lightStart)!;
  const end = timeMinutes(preference.darkStart)!;
  const light = start < end ? minute >= start && minute < end : minute >= start || minute < end;
  return { theme: light ? "light" : "dark", fallback: preference.method === "system" };
}
export class ThemePreferenceService {
  private readonly preferenceSignal = createSignal<ThemePreference>(DEFAULT_THEME_PREFERENCE);
  private readonly resolutionSignal = createSignal<ThemeResolution>({theme: "light", fallback: false});
  private readonly persistenceSignal = createSignal(true);
  private readonly systemAvailableSignal = createSignal(false);
  public readonly preference = this.preferenceSignal[0];
  public readonly resolution = this.resolutionSignal[0];
  public readonly persisted = this.persistenceSignal[0];
  public readonly systemAvailable = this.systemAvailableSignal[0];
  private stopObserve: (() => void) | null = null;
  public constructor(private readonly environment: ThemePreferenceEnvironment) {}
  public start(): () => void {
    if (this.stopObserve !== null) return () => undefined;
    this.preferenceSignal[1](this.environment.load());
    this.refresh();
    this.stopObserve = this.environment.observe(() => this.refresh());
    return () => {
      this.stopObserve?.();
      this.stopObserve = null;
    };
  }
  public update(value: unknown): boolean {
    if (!isThemePreference(value)) return false;
    const preference = { ...value };
    this.preferenceSignal[1](preference);
    this.persistenceSignal[1](this.environment.save(preference));
    this.refresh();
    return true;
  }
  public reset(): void { this.update(DEFAULT_THEME_PREFERENCE); }
  private refresh(): void {
    const now = this.environment.now();
    const localTime = [now.getHours(), now.getMinutes()].map(value => String(value).padStart(2, "0")).join(":");
    const systemTheme = this.environment.systemTheme();
    this.systemAvailableSignal[1](systemTheme !== null);
    const result = resolveTheme(this.preference(), localTime, systemTheme);
    const prior = this.resolution();
    if (prior.theme !== result.theme || prior.fallback !== result.fallback) this.resolutionSignal[1](result);
    this.environment.apply(result.theme);
  }
}
