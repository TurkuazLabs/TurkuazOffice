// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/services/sheet-keyboard-shortcut.service.test.ts
// # 📌 Amac: Sheet keyboard shortcut routing ve context kurallarini regression testiyle dogrular
// # 📌 Modul - FileType: Test - TypeScript
// Version: 0.1.1
// Aciklama: Spreadsheet kisa yollarinin Ctrl/Meta, Alt, Shift ve IME durumlarinda dogru typed action'a cozuldugunu test eder
// Bagimli Oldugu Katman: Service -> Config

import { describe, expect, it } from "vitest";

import { SHEET_SHORTCUT_ACTIONS } from "../config/keyboard";
import {
  SheetKeyboardShortcutService,
  type SheetKeyboardShortcutInput,
} from "./sheet-keyboard-shortcut.service";

function input(
  key: string,
  overrides: Partial<SheetKeyboardShortcutInput> = {},
): SheetKeyboardShortcutInput {
  return {
    key,
    ctrlKey: true,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    altGraphKey: false,
    isComposing: false,
    editingActive: false,
    ...overrides,
  };
}

describe("SheetKeyboardShortcutService", () => {
  const service = new SheetKeyboardShortcutService();

  it.each([
    ["n", SHEET_SHORTCUT_ACTIONS.newDocument],
    ["p", SHEET_SHORTCUT_ACTIONS.print],
    ["z", SHEET_SHORTCUT_ACTIONS.undo],
    ["y", SHEET_SHORTCUT_ACTIONS.redo],
    ["f", SHEET_SHORTCUT_ACTIONS.find],
    ["b", SHEET_SHORTCUT_ACTIONS.bold],
    ["i", SHEET_SHORTCUT_ACTIONS.italic],
    ["u", SHEET_SHORTCUT_ACTIONS.underline],
    ["Home", SHEET_SHORTCUT_ACTIONS.firstCell],
    ["1", SHEET_SHORTCUT_ACTIONS.toggleProperties],
  ])("maps Ctrl+%s to %s", (key, expected) => {
    expect(service.resolve(input(key))).toBe(expected);
  });

  it("maps redo alternatives and preserves active text editing", () => {
    expect(service.resolve(input("z", { shiftKey: true }))).toBe(SHEET_SHORTCUT_ACTIONS.redo);
    expect(service.resolve(input("z", { ctrlKey: false, metaKey: true }))).toBe(SHEET_SHORTCUT_ACTIONS.undo);
    expect(service.resolve(input("z", { editingActive: true }))).toBeNull();
    expect(service.resolve(input("y", { historyEditingActive: true }))).toBeNull();
    expect(service.resolve(input("z", { editingActive: true, historyEditingActive: false }))).toBe(SHEET_SHORTCUT_ACTIONS.undo);
    expect(service.resolve(input("z", { isComposing: true }))).toBeNull();
    expect(service.resolve(input("y", { shiftKey: true }))).toBeNull();
  });

  it("maps Ctrl+Shift+P without intercepting IME or AltGr", () => {
    expect(service.resolve(input("p", { shiftKey: true }))).toBe(SHEET_SHORTCUT_ACTIONS.printPreview);
    expect(service.resolve(input("p", { isComposing: true }))).toBeNull();
    expect(service.resolve(input("p", { altGraphKey: true }))).toBeNull();
  });

  it("maps Ctrl+Shift+L to the filter and sort panel", () => {
    expect(service.resolve(input("l", { shiftKey: true }))).toBe(
      SHEET_SHORTCUT_ACTIONS.toggleQuery,
    );
  });

  it("maps F2, Escape and Alt+= without Ctrl", () => {
    expect(
      service.resolve(
        input("F2", {
          ctrlKey: false,
        }),
      ),
    ).toBe(SHEET_SHORTCUT_ACTIONS.editCell);
    expect(
      service.resolve(
        input("Escape", {
          ctrlKey: false,
          editingActive: true,
        }),
      ),
    ).toBe(SHEET_SHORTCUT_ACTIONS.cancelEdit);
    expect(
      service.resolve(
        input("=", {
          ctrlKey: false,
          altKey: true,
        }),
      ),
    ).toBe(SHEET_SHORTCUT_ACTIONS.insertSum);
  });

  it("preserves AltGr character entry without dispatching commands", () => {
    expect(service.resolve(input("b", { altKey: true }))).toBeNull();
    expect(service.resolve(input("n", { altGraphKey: true }))).toBeNull();
    expect(service.resolve(input("=", { ctrlKey: false, altKey: true, altGraphKey: true }))).toBeNull();
    expect(service.resolve(input("=", { altKey: true }))).toBeNull();
  });

  it("accepts Meta as the platform modifier", () => {
    expect(
      service.resolve(input("b", { ctrlKey: false, metaKey: true })),
    ).toBe(SHEET_SHORTCUT_ACTIONS.bold);
  });

  it("blocks shortcuts during IME composition and unknown combinations", () => {
    expect(service.resolve(input("b", { isComposing: true }))).toBeNull();
    expect(
      service.resolve(input("Escape", { ctrlKey: false, editingActive: false })),
    ).toBeNull();
    expect(service.resolve(input("q"))).toBeNull();
    expect(service.resolve(input("f", { shiftKey: true }))).toBeNull();
    expect(
      service.resolve(input("=", { ctrlKey: false, altKey: false })),
    ).toBeNull();
  });
});
