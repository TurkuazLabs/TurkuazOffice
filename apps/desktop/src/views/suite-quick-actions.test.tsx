// @vitest-environment jsdom

// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/suite-quick-actions.test.tsx
// Amac: Ortak sol hizli islem paneli callback ve erisilebilirlik kontratini dogrular
// Modul - FileType: Test - TSX
// Version: 0.13.0
// Aciklama: Baskiya dogrudan gecis/önizleme ayrimi, reaktif disabled ve UTF-8 dil degisimi
// Bagimli Oldugu Katman: View -> Language

import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { describe, expect, it, vi } from "vitest";

import { LanguageService } from "../language/language-service";
import { SuiteQuickActions } from "./suite-quick-actions";

describe("SuiteQuickActions", () => {
  it("keeps preview and print separate, supports keyboard focus and reactive localization", () => {
    const language = new LanguageService("tr-TR");
    const [busy, setBusy] = createSignal(false);
    const preview = vi.fn();
    const print = vi.fn();
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <SuiteQuickActions language={language} groups={[
      [
        { icon: "preview", label: "printPreviewTitle", disabled: busy, onAction: preview },
        { icon: "print", label: "print", disabled: busy, onAction: print },
        { icon: "pdf", label: "exportPdf", unavailableReason: "sheetPrintUnavailable" },
      ],
    ]} />, root);
    try {
      const nav = root.querySelector("nav")!;
      const get = (id: string) => root.querySelector<HTMLButtonElement>(`[data-quick-action="${id}"]`)!;
      expect(nav.getAttribute("aria-label")).toBe("Hızlı İşlemler");
      expect(get("preview").getAttribute("aria-label")).toBe("Baskı Önizleme");
      expect(get("print").getAttribute("aria-label")).toBe("Yazdır");
      get("preview").focus();
      get("preview").click();
      expect(preview).toHaveBeenCalledTimes(1);
      expect(print).not.toHaveBeenCalled();
      get("print").click();
      expect(print).toHaveBeenCalledTimes(1);
      expect(get("pdf").disabled).toBe(true);
      setBusy(true);
      expect(get("preview").disabled).toBe(true);
      get("preview").click();
      expect(preview).toHaveBeenCalledTimes(1);
      setBusy(false);
      language.setLocale("en-US");
      expect(nav.getAttribute("aria-label")).toBe("Quick actions");
      expect(get("preview").getAttribute("aria-label")).toBe("Print Preview");
      expect(get("preview").disabled).toBe(false);
    } finally {
      dispose();
      root.remove();
    }
  });
});
