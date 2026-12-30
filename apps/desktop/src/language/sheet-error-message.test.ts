// Dosya Yolu: REPO_ROOT/apps/desktop/src/language/sheet-error-message.test.ts
// Amac: Sheet TR/EN error coverage ve guvenli fallback regression
// Modul - Test TypeScript
// Version: 0.1.0
// Aciklama: Tum tanimli Sheet hata kodlari ve dil degisimi
// Bagimli Oldugu Katman: Language -> Config

import { describe, expect, it } from "vitest";
import { ERROR_CODES } from "../config/error-codes";
import { LanguageService } from "./language-service";
import { sheetDiagnosticCode, sheetErrorMessage } from "./sheet-error-message";

describe("Sheet localized error contract", () => {
  const codes = Object.values(ERROR_CODES).filter((code) => code.startsWith("sheet."));

  it.each(codes)("localizes %s in both supported languages", (code) => {
    const tr = new LanguageService("tr-TR");
    const en = new LanguageService("en-US");
    const turkish = sheetErrorMessage(tr, code);
    const english = sheetErrorMessage(en, code);
    expect(turkish).not.toBe(tr.text("sheetError"));
    expect(english).not.toBe(en.text("sheetError"));
    expect(turkish.length).toBeGreaterThan(0);
    expect(english.length).toBeGreaterThan(0);
    expect(turkish).not.toBe(english);
    expect(turkish).not.toContain(code);
    expect(english).not.toContain(code);
    expect(sheetDiagnosticCode(code)).toBe(code);
  });

  it("keeps formula and external change messages actionable when switching language", () => {
    const language = new LanguageService("tr-TR");
    expect(sheetErrorMessage(language, ERROR_CODES.sheetFormulaDivisionByZero)).toBe("Sıfıra bölme yapılamaz.");
    expect(sheetErrorMessage(language, ERROR_CODES.sheetExternalChangeConflict)).toContain("yeni bir konuma kaydedin");
    language.setLocale("en-US");
    expect(sheetErrorMessage(language, ERROR_CODES.sheetFormulaDivisionByZero)).toBe("Division by zero is not allowed.");
    expect(sheetErrorMessage(language, ERROR_CODES.sheetExternalChangeConflict)).toContain("Save to a new location");
  });

  it("never exposes arbitrary payloads or inherited object keys", () => {
    const language = new LanguageService("en-US");
    for (const code of ["C:/private/book.tko", "__proto__", "constructor", "sheet.future_error"]) {
      expect(sheetErrorMessage(language, code)).toBe(language.text("sheetError"));
      expect(sheetDiagnosticCode(code)).toBeUndefined();
    }
    expect(sheetErrorMessage(language, ERROR_CODES.unknown)).toBe(language.text("sheetError"));
    expect(sheetErrorMessage(language, ERROR_CODES.stateLock)).toBe(language.text("sheetErrorStateLock"));
    expect(sheetErrorMessage(language, null)).toBe("");
    expect(sheetErrorMessage(language, undefined)).toBe("");
    expect(sheetDiagnosticCode(null)).toBeUndefined();
  });
});
