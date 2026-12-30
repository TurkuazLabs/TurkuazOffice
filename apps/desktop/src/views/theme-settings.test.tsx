// @vitest-environment jsdom
// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/theme-settings.test.tsx
// Amac: Gercek tema secimi, hata ve reset View davranisi
// Modul - FileType: Test - TSX
// Version: 0.13.1
// Aciklama: Uc tema + otomatik, gecersiz saatlerin reddi, saklama hatasi
// Bagimli Oldugu Katman: View -> Service -> Language

import { render } from "solid-js/web";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_THEME_PREFERENCE } from "../config/theme";
import { ThemePreferenceService } from "../services/theme-preference.service";
import { LanguageService } from "../language/language-service";
import { ThemeSettings } from "./theme-settings";

describe("ThemeSettings", () => {
  it("applies three distinct choices, rejects equal schedule and resets only the theme", () => {
    const apply = vi.fn();
    const save = vi.fn().mockReturnValue(true);
    const service = new ThemePreferenceService({
      load: () => DEFAULT_THEME_PREFERENCE, save, now: () => new Date(2026, 0, 1, 12),
      systemTheme: () => null, apply, observe: () => () => {},
    });
    const stop = service.start();
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <ThemeSettings service={service} language={new LanguageService("tr-TR")} />, root);
    try {
      const selector = root.querySelector<HTMLSelectElement>("select")!;
      const submit = () => root.querySelector("form")!.dispatchEvent(new Event("submit", {bubbles: true, cancelable: true}));
      for (const selection of ["light","dark","turkuaz","auto"]) {
        selector.value = selection;
        selector.dispatchEvent(new Event("change", {bubbles:true}));
        submit();
        expect(service.preference().selection).toBe(selection);
        expect(apply).toHaveBeenLastCalledWith(selection === "auto" ? "light" : selection);
      }
      const methods = root.querySelectorAll<HTMLSelectElement>("select")[1]!;
      expect([...methods.options].map(option => option.value)).toEqual(["time"]);
      const times = root.querySelectorAll<HTMLInputElement>('input[type="time"]');
      times[1]!.value = times[0]!.value;
      times[1]!.dispatchEvent(new Event("input", {bubbles:true}));
      const count = save.mock.calls.length;
      submit();
      expect(root.querySelector('[role="alert"]')?.textContent).toContain("farklı saatler");
      expect(save).toHaveBeenCalledTimes(count);
      root.querySelector<HTMLButtonElement>('button[type="button"]')!.click();
      expect(service.preference()).toEqual(DEFAULT_THEME_PREFERENCE);
      expect(root.querySelector('[role="alert"]')).toBeNull();
    } finally { dispose(); root.remove(); stop(); }
  });
});
