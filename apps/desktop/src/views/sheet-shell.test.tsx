// @vitest-environment jsdom

// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/views/sheet-shell.test.tsx
// # 📌 Amac: Sheet grid ve formula bar aktif draft'larinin async read-model guncellemelerinde korunmasini dogrular
// # 📌 Modul - FileType: Test - TSX
// Version: 0.7.1
// Aciklama: Aktif draft, table header/filter, conditional formatting, range query, freeze ve yeni Sheet query-reset davranislarini jsdom regression testleriyle sabitler
// Bagimli Oldugu Katman: View -> Controller -> Repo

import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { KEYBOARD_MODIFIER_STATES } from "../config/keyboard";
import type { SheetController } from "../controllers/sheet.controller";
import { ERROR_CODES } from "../config/error-codes";
import { LanguageService } from "../language/language-service";
import { SheetSessionRepository } from "../repositories/sheet-session.repository";
import { SheetKeyboardShortcutService } from "../services/sheet-keyboard-shortcut.service";
import { findSheetMatches } from "../tools/sheet-find.tool";
import type { SheetDocumentView } from "./sheet-types";
import { SheetShell } from "./sheet-shell";

const DOCUMENT: SheetDocumentView = {
  id: "sheet-document-1",
  title: "Sheet",
  revision: 1,
  worksheets: [
    {
      id: "worksheet-1",
      name: "Sheet1",
      cellCount: 1,
      cells: [
        {
          row: 0,
          column: 0,
          value: { kind: "number", value: 12.34 },
        },
      ],
    },
  ],
  conditionalFormats: [],
  tables: [],
  charts: [],
  chartCount: 0,
};

function controllerStub(): SheetController {
  return {
    resolveKeyboardShortcut: () => null,
    initializeSession: async () => undefined,
    createDocument: async () => true,
    selectCell: async () => undefined,
    extendSelection: async () => undefined,
    createTableFromSelection: async () => undefined,
    removeTableAtSelection: async () => undefined,
    applyConditionalFormat: async () => undefined,
    removeConditionalFormatAtSelection: async () => undefined,
    freezeAtSelection: () => undefined,
    freezeTopRow: () => undefined,
    freezeFirstColumn: () => undefined,
    unfreezePanes: () => undefined,
    toggleBold: async () => undefined,
    toggleItalic: async () => undefined,
    toggleUnderline: async () => undefined,
    setHorizontalAlignment: async () => undefined,
    setDecimalPlaces: async () => undefined,
    applyRowQuery: async () => undefined,
    clearRowQuery: () => undefined,
    commitCell: async () => undefined,
  } as unknown as SheetController;
}

function mount(
  repository: SheetSessionRepository,
  controller: SheetController = controllerStub(),
  onHome?: () => void,
): HTMLElement {
  const root = document.createElement("div");
  document.body.append(root);
  dispose = render(
    () => (
      <SheetShell
        controller={controller}
        repository={repository}
        language={new LanguageService("en-US")}
        onHome={onHome}
      />
    ),
    root,
  );
  return root;
}

let dispose: (() => void) | null = null;

afterEach(() => {
  dispose?.();
  dispose = null;
  document.body.innerHTML = "";
});

describe("SheetShell active drafts", () => {
  it("resets local query controls when a new Sheet is created", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const root = mount(repository);

    const showQuery = Array.from(root.querySelectorAll("button")).find(
      (button) => button.textContent?.trim().startsWith("Show filter and sort") === true,
    );
    expect(showQuery).not.toBeUndefined();
    showQuery!.click();
    await Promise.resolve();

    const filter = root.querySelector<HTMLSelectElement>('select[aria-label="Filter"]');
    const sort = root.querySelector<HTMLSelectElement>('select[aria-label="Sort"]');
    expect(filter).not.toBeNull();
    expect(sort).not.toBeNull();

    filter!.value = "nonEmpty";
    filter!.dispatchEvent(new Event("change", { bubbles: true }));
    sort!.value = "ascending";
    sort!.dispatchEvent(new Event("change", { bubbles: true }));

    expect(filter!.value).toBe("nonEmpty");
    expect(sort!.value).toBe("ascending");

    const newSheet = Array.from(root.querySelectorAll("button")).find(
      (button) => button.textContent?.trim().startsWith("New Sheet") === true,
    );
    expect(newSheet).not.toBeUndefined();
    newSheet!.click();
    await Promise.resolve();

    expect(filter!.value).toBe("none");
    expect(sort!.value).toBe("none");
  });

  it("keeps uncommitted grid input when async format cache updates", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const root = mount(repository);

    const input = root.querySelector<HTMLInputElement>('input[aria-label="A1"]');
    expect(input).not.toBeNull();
    input!.focus();
    input!.value = "123";
    input!.dispatchEvent(new Event("input", { bubbles: true }));

    repository.setCellFormat("worksheet-1", "A1", {
      bold: false,
      italic: false,
      underline: false,
      horizontalAlignment: "general",
      decimalPlaces: 2,
    });
    await Promise.resolve();

    expect(input!.value).toBe("123");
  });

  it("renders automatic filter controls on canonical table headers", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument({
      ...DOCUMENT,
      tables: [
        {
          id: "table-1",
          worksheetId: "worksheet-1",
          name: "Table1",
          startRow: 0,
          endRow: 3,
          startColumn: 0,
          endColumn: 1,
        },
      ],
    });

    const root = mount(repository);
    expect(root.querySelector('button[aria-label="Table filter A1"]')).not.toBeNull();
    expect(root.querySelector('button[aria-label="Table filter B1"]')).not.toBeNull();
    expect(root.querySelector('button[aria-label="Table filter A2"]')).toBeNull();
    expect(root.textContent).toContain("Tables: 1");
  });

  it("keeps rows outside a table query range visible", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setRowQuery({
      column: 0,
      range: {
        startRow: 1,
        endRow: 3,
        startColumn: 0,
        endColumn: 1,
      },
      filterMode: "nonEmpty",
      filterValue: "",
      sortDirection: "none",
      rows: [2],
    });

    const root = mount(repository);
    expect(root.querySelector('input[aria-label="A1"]')).not.toBeNull();
    expect(root.querySelector('input[aria-label="A2"]')).toBeNull();
    expect(root.querySelector('input[aria-label="A3"]')).not.toBeNull();
    expect(root.querySelector('input[aria-label="A4"]')).toBeNull();
    expect(root.querySelector('input[aria-label="A5"]')).not.toBeNull();
  });

  it("preserves backend sort order inside a scoped table query", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setRowQuery({
      column: 0,
      range: {
        startRow: 1,
        endRow: 3,
        startColumn: 0,
        endColumn: 1,
      },
      filterMode: "none",
      filterValue: "",
      sortDirection: "descending",
      rows: [3, 1],
    });

    const root = mount(repository);
    const firstRows = Array.from(root.querySelectorAll(".sheet-grid__row-header"))
      .slice(0, 4)
      .map((header) => header.textContent?.trim());

    expect(firstRows).toEqual(["1", "4", "2", "5"]);
  });

  it("renders frozen row and column cells with sticky offsets", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setFreezeState({ rows: 1, columns: 1 });

    const root = mount(repository);
    const a1 = root.querySelector<HTMLInputElement>('input[aria-label="A1"]');
    const cell = a1?.closest<HTMLTableCellElement>("td");
    expect(cell?.style.position).toBe("sticky");
    expect(cell?.style.top).toBe("24px");
    expect(cell?.style.left).toBe("36px");
    expect(cell?.classList.contains("sheet-grid__cell--freeze-row-edge")).toBe(true);
    expect(cell?.classList.contains("sheet-grid__cell--freeze-column-edge")).toBe(true);
  });

  it("renders backend conditional format matches as semantic grid highlights", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument({
      ...DOCUMENT,
      conditionalFormats: [
        {
          id: "conditional-format-1",
          worksheetId: "worksheet-1",
          startRow: 0,
          endRow: 1,
          startColumn: 0,
          endColumn: 0,
          condition: { kind: "numberGreaterThan", value: 10 },
          style: "warning",
          priority: 1,
        },
      ],
    });
    repository.setConditionalFormatMatches([
      { row: 0, column: 0, style: "warning" },
    ]);

    const root = mount(repository);
    const a1 = root.querySelector<HTMLInputElement>('input[aria-label="A1"]');
    expect(
      a1?.closest("td")?.classList.contains("sheet-grid__cell--conditional-warning"),
    ).toBe(true);
    expect(root.textContent).toContain("Conditional rules: 1");
  });

  it("renders range selection and Excel-style status aggregates", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setSelection({
      reference: "A1",
      row: 0,
      column: 0,
      rawValue: "12.34",
      evaluatedValue: { kind: "number", value: 12.34 },
      evaluationErrorCode: null,
      format: null,
    });
    repository.setSelectionRange({
      startRow: 0,
      endRow: 1,
      startColumn: 0,
      endColumn: 1,
    });
    repository.setRangeSummary({
      count: 4,
      numericCount: 3,
      sum: 30,
      average: 10,
    });

    const root = mount(repository);
    const b2 = root.querySelector<HTMLInputElement>('input[aria-label="B2"]');
    expect(b2?.closest("td")?.classList.contains("sheet-grid__cell--range")).toBe(true);
    expect(root.textContent).toContain("Count: 4");
    expect(root.textContent).toContain("Sum: 30");
    expect(root.textContent).toContain("Average: 10");
  });

  it("keeps uncommitted formula input when selected-cell read model refreshes", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setSelection({
      reference: "A1",
      row: 0,
      column: 0,
      rawValue: "12.34",
      evaluatedValue: { kind: "number", value: 12.34 },
      evaluationErrorCode: null,
      format: {
        bold: false,
        italic: false,
        underline: false,
        horizontalAlignment: "general",
        decimalPlaces: null,
      },
    });
    const root = mount(repository);

    const formula = root.querySelector<HTMLInputElement>('.sheet-formula-bar__input');
    expect(formula).not.toBeNull();
    formula!.focus();
    formula!.value = "=1+2";
    formula!.dispatchEvent(new Event("input", { bubbles: true }));

    repository.setSelection({
      ...repository.selection()!,
      format: {
        bold: true,
        italic: false,
        underline: false,
        horizontalAlignment: "general",
        decimalPlaces: null,
      },
    });
    await Promise.resolve();

    expect(formula!.value).toBe("=1+2");
  });

  it("preserves native formula shortcuts without losing grid format shortcuts", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const toggleBold = vi.fn().mockResolvedValue(undefined);
    const createDocument = vi.fn().mockResolvedValue(true);
    const resolveKeyboardShortcut = vi.fn().mockImplementation((input: { key: string }) =>
      input.key === "n" ? "new-document" : "bold",
    );
    const controller = {
      ...controllerStub(),
      createDocument,
      resolveKeyboardShortcut,
      toggleBold,
    } as unknown as SheetController;

    const root = mount(repository, controller);
    const formula = root.querySelector<HTMLInputElement>(".sheet-formula-bar__input");
    const grid = root.querySelector<HTMLInputElement>(".sheet-grid__input");
    expect(formula).not.toBeNull();
    expect(grid).not.toBeNull();

    const nativeEvent = new KeyboardEvent("keydown", {
      key: "b",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    formula!.dispatchEvent(nativeEvent);
    expect(nativeEvent.defaultPrevented).toBe(false);
    expect(resolveKeyboardShortcut).toHaveBeenCalledTimes(1);
    expect(toggleBold).not.toHaveBeenCalled();

    const globalEvent = new KeyboardEvent("keydown", {
      key: "n",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    formula!.dispatchEvent(globalEvent);
    await Promise.resolve();
    expect(globalEvent.defaultPrevented).toBe(true);
    expect(createDocument).toHaveBeenCalledTimes(1);

    const gridEvent = new KeyboardEvent("keydown", {
      key: "b",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    grid!.dispatchEvent(gridEvent);
    await Promise.resolve();
    expect(gridEvent.defaultPrevented).toBe(true);
    expect(resolveKeyboardShortcut).toHaveBeenCalledTimes(3);
    expect(toggleBold).toHaveBeenCalledTimes(1);
  });

  it("opens real Find from Ctrl+F, selects a grid cell and leaves dirty unchanged", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const resolver = new SheetKeyboardShortcutService();
    const findMatches = vi.fn((query: string, locale: string, rows: readonly number[]) =>
      findSheetMatches(DOCUMENT, query, locale, rows),
    );
    const selectCell = vi.fn().mockResolvedValue(undefined);
    const controller = {
      ...controllerStub(),
      findMatches,
      selectCell,
      resolveKeyboardShortcut: (input: Parameters<SheetKeyboardShortcutService["resolve"]>[0]) =>
        resolver.resolve(input),
    } as unknown as SheetController;
    const root = mount(repository, controller);

    const shortcut = new KeyboardEvent("keydown", {
      key: "f", ctrlKey: true, bubbles: true, cancelable: true,
    });
    window.dispatchEvent(shortcut);
    expect(shortcut.defaultPrevented).toBe(true);
    await vi.waitFor(() => expect(root.querySelector(".sheet-find-bar__query")).not.toBeNull());

    const input = root.querySelector<HTMLInputElement>(".sheet-find-bar__query")!;
    input.value = "12";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    expect(root.textContent).toContain("0 / 1");
    expect(findMatches).toHaveBeenCalledWith("12", "en-US", expect.arrayContaining([0]));

    root.querySelector<HTMLButtonElement>('[aria-label="Next"]')!.click();
    await vi.waitFor(() => expect(selectCell).toHaveBeenCalledWith("A1", 0, 0));
    await vi.waitFor(() => expect(document.activeElement?.getAttribute("aria-label")).toBe("A1"));
    expect(repository.document()?.revision).toBe(DOCUMENT.revision);
    expect(repository.dirty()).toBe(false);

    root.querySelector<HTMLButtonElement>('[aria-label="Close"]')!.click();
    await vi.waitFor(() => expect(root.querySelector(".sheet-find-bar__query")).toBeNull());
    const menuFind = Array.from(root.querySelectorAll<HTMLButtonElement>(".sheet-menu__popup button"))
      .find((button) => button.textContent?.includes("Ctrl+F"));
    expect(menuFind).not.toBeUndefined();
    menuFind!.click();
    await vi.waitFor(() => expect(root.querySelector(".sheet-find-bar__query")).not.toBeNull());
  });

  it("routes Ctrl+B through the Sheet shortcut resolver", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setSelection({
      reference: "A1",
      row: 0,
      column: 0,
      rawValue: "12.34",
      evaluatedValue: { kind: "number", value: 12.34 },
      evaluationErrorCode: null,
      format: {
        bold: false,
        italic: false,
        underline: false,
        horizontalAlignment: "general",
        decimalPlaces: null,
      },
    });

    const toggleBold = vi.fn().mockResolvedValue(undefined);
    const controller = {
      ...controllerStub(),
      resolveKeyboardShortcut: vi.fn().mockReturnValue("bold"),
      toggleBold,
    } as unknown as SheetController;

    mount(repository, controller);
    window.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "b",
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
    await Promise.resolve();

    expect(controller.resolveKeyboardShortcut).toHaveBeenCalled();
    expect(toggleBold).toHaveBeenCalledTimes(1);
  });

  it("forwards AltGraph state to the Sheet shortcut service without consuming the key", () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const resolveKeyboardShortcut = vi.fn().mockReturnValue(null);
    const controller = {
      ...controllerStub(),
      resolveKeyboardShortcut,
    } as unknown as SheetController;

    mount(repository, controller);
    const event = new KeyboardEvent("keydown", {
      key: "b",
      ctrlKey: true,
      altKey: true,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(event, "getModifierState", {
      value: (modifier: string) => modifier === KEYBOARD_MODIFIER_STATES.altGraph,
    });
    window.dispatchEvent(event);

    expect(resolveKeyboardShortcut).toHaveBeenCalledWith(
      expect.objectContaining({ altKey: true, altGraphKey: true }),
    );
    expect(event.defaultPrevented).toBe(false);
  });

  it("toggles the properties panel with Ctrl+1", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const controller = {
      ...controllerStub(),
      resolveKeyboardShortcut: vi.fn().mockReturnValue("toggle-properties"),
    } as unknown as SheetController;

    const root = mount(repository, controller);
    expect(root.querySelector(".sheet-sidebar")).not.toBeNull();

    window.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "1",
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
    await Promise.resolve();

    expect(root.querySelector(".sheet-sidebar")).toBeNull();
  });

  it("opens a SUM formula draft with Alt+=", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setSelection({
      reference: "A1",
      row: 0,
      column: 0,
      rawValue: "12.34",
      evaluatedValue: { kind: "number", value: 12.34 },
      evaluationErrorCode: null,
      format: null,
    });
    const controller = {
      ...controllerStub(),
      resolveKeyboardShortcut: vi.fn().mockReturnValue("insert-sum"),
      functionFormulaDraft: vi.fn().mockReturnValue("=SUM("),
    } as unknown as SheetController;

    const root = mount(repository, controller);
    window.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "=",
        altKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
    await Promise.resolve();

    const formula = root.querySelector<HTMLInputElement>(".sheet-formula-bar__input");
    expect(formula?.value).toBe("=SUM(");
    expect(document.activeElement).toBe(formula);
  });

  it("commits and navigates cells with Enter, Shift+Enter, Tab and Shift+Tab", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const selectCell = vi.fn().mockResolvedValue(undefined);
    const commitCell = vi.fn().mockResolvedValue(undefined);
    const controller = {
      ...controllerStub(),
      resolveKeyboardShortcut: vi.fn().mockReturnValue(null),
      selectCell,
      commitCell,
    } as unknown as SheetController;

    const root = mount(repository, controller);
    const a1 = root.querySelector<HTMLInputElement>('input[aria-label="A1"]');
    expect(a1).not.toBeNull();
    a1!.focus();
    a1!.value = "15";

    a1!.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "Enter",
        bubbles: true,
        cancelable: true,
      }),
    );
    await vi.waitFor(() => {
      expect(commitCell).toHaveBeenCalledWith("A1", "15");
      expect(selectCell).toHaveBeenCalledWith("A2", 1, 0);
      expect(document.activeElement?.getAttribute("aria-label")).toBe("A2");
    });

    const a2 = root.querySelector<HTMLInputElement>('input[aria-label="A2"]');
    expect(a2).not.toBeNull();

    a2!.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "Enter",
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
    await vi.waitFor(() => {
      expect(selectCell).toHaveBeenCalledWith("A1", 0, 0);
      expect(document.activeElement?.getAttribute("aria-label")).toBe("A1");
    });

    a1!.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "Tab",
        bubbles: true,
        cancelable: true,
      }),
    );
    await vi.waitFor(() => {
      expect(selectCell).toHaveBeenCalledWith("B1", 0, 1);
      expect(document.activeElement?.getAttribute("aria-label")).toBe("B1");
    });

    const b1 = root.querySelector<HTMLInputElement>('input[aria-label="B1"]');
    expect(b1).not.toBeNull();
    b1!.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "Tab",
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
    await vi.waitFor(() => {
      expect(selectCell).toHaveBeenCalledWith("A1", 0, 0);
      expect(document.activeElement?.getAttribute("aria-label")).toBe("A1");
    });
  });

});


describe("Sheet worksheet tabs", () => {
  it("switches displayed cell values without changing the document revision", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument({
      ...DOCUMENT,
      worksheets: [
        ...DOCUMENT.worksheets,
        { id: "worksheet-2", name: "Sheet2", cellCount: 1, cells: [
          { row: 0, column: 0, value: { kind: "text", value: "Second page" } },
        ] },
      ],
    });
    const controller = controllerStub();
    controller.selectWorksheet = async (id) => repository.setActiveWorksheet(id);
    const root = mount(repository, controller);
    const tabs = root.querySelectorAll<HTMLButtonElement>(".sheet-worksheet-tabs button");
    expect(tabs).toHaveLength(2);
    expect(tabs[0]?.getAttribute("aria-pressed")).toBe("true");
    tabs[1]?.click();
    await vi.waitFor(() => expect(tabs[1]?.getAttribute("aria-pressed")).toBe("true"));
    expect(root.querySelector<HTMLInputElement>('input[aria-label="A1"]')?.value).toBe("Second page");
    expect(repository.document()?.revision).toBe(DOCUMENT.revision);
    expect(repository.dirty()).toBe(false);
  });
});


describe("Sheet history controls", () => {
  it("dispatches canonical history shortcuts and menu clicks only when available", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setHistory({ canUndo: true, canRedo: false });
    const resolver = new SheetKeyboardShortcutService();
    const controller = controllerStub();
    controller.resolveKeyboardShortcut = (input) => resolver.resolve(input);
    const undo = vi.fn().mockResolvedValue(true);
    const redo = vi.fn().mockResolvedValue(true);
    controller.undo = undo;
    controller.redo = redo;
    const root = mount(repository, controller);
    const undoButton = root.querySelector<HTMLButtonElement>('button[aria-keyshortcuts="Control+Z Meta+Z"]')!;
    const redoButton = root.querySelector<HTMLButtonElement>('button[aria-keyshortcuts="Control+Y Meta+Y Control+Shift+Z Meta+Shift+Z"]')!;
    expect(undoButton.disabled).toBe(false);
    expect(redoButton.disabled).toBe(true);
    undoButton.click();
    await vi.waitFor(() => expect(undo).toHaveBeenCalledTimes(1));
    repository.setHistory({ canUndo: false, canRedo: true });
    expect(undoButton.disabled).toBe(true);
    expect(redoButton.disabled).toBe(false);
    window.dispatchEvent(new KeyboardEvent("keydown", {
      key: "y", ctrlKey: true, bubbles: true, cancelable: true,
    }));
    await vi.waitFor(() => expect(redo).toHaveBeenCalledTimes(1));
  });

  it("keeps Ctrl+Z in a modified grid draft instead of undoing the workbook", () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setHistory({ canUndo: true, canRedo: false });
    const resolver = new SheetKeyboardShortcutService();
    const controller = controllerStub();
    controller.resolveKeyboardShortcut = (input) => resolver.resolve(input);
    const undo = vi.fn().mockResolvedValue(true);
    controller.undo = undo;
    const root = mount(repository, controller);
    const input = root.querySelector<HTMLInputElement>('input[aria-label="A1"]')!;
    input.focus();
    input.value = "changed draft";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    const event = new KeyboardEvent("keydown", {
      key: "z", ctrlKey: true, bubbles: true, cancelable: true,
    });
    input.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
    expect(undo).not.toHaveBeenCalled();
    expect(input.value).toBe("changed draft");
  });
});


describe("Sheet recovery panel", () => {
  it("returns to an active recovered workbook without reopening the startup recovery panel", async () => {
    const repository = new SheetSessionRepository();
    const scan = {
      candidates: [{
        snapshotId: "100-2-0", documentId: DOCUMENT.id, title: DOCUMENT.title,
        sourcePath: null, persistedRevision: 0, recoveryRevision: DOCUMENT.revision,
        createdAtUnixMs: 100, pastRetentionAge: false,
      }],
      invalidEntries: 0,
    };
    repository.setRecoveryScan(scan);
    const controller = controllerStub();
    controller.restoreRecovery = vi.fn().mockImplementation(async () => {
      repository.setDocument(DOCUMENT);
      repository.markDirty();
      return true;
    });
    const first = mount(repository, controller);
    await vi.waitFor(() => expect(first.querySelector(".sheet-recovery-panel")).not.toBeNull());
    const recover = Array.from(first.querySelectorAll("button")).find(
      (button) => button.textContent?.trim() === "Recover",
    );
    expect(recover).toBeDefined();
    recover!.click();
    await vi.waitFor(() => expect(first.querySelector(".sheet-recovery-panel")).toBeNull());
    dispose?.();
    first.remove();

    const returned = mount(repository, controller);
    await Promise.resolve();
    expect(returned.querySelector(".sheet-recovery-panel")).toBeNull();
    expect(returned.querySelector<HTMLInputElement>('input[aria-label="A1"]')?.value).toBe("12.34");
    expect(repository.document()).toEqual(DOCUMENT);
    expect(repository.dirty()).toBe(true);
    expect(repository.recoveryScan()).toEqual(scan);
    expect(controller.restoreRecovery).toHaveBeenCalledTimes(1);
  });

  it("offers startup recovery and sends only the selected snapshot identity", async () => {
    const repository = new SheetSessionRepository();
    repository.setRecoveryScan({
      candidates: [{
        snapshotId: "100-2-0", documentId: "recovered", title: "Recovered workbook",
        sourcePath: "original.tko", persistedRevision: 1, recoveryRevision: 3,
        createdAtUnixMs: 100, pastRetentionAge: true,
      }],
      invalidEntries: 1,
    });
    const controller = controllerStub();
    const restore = vi.fn().mockResolvedValue(true);
    controller.restoreRecovery = restore;
    const root = mount(repository, controller);
    await vi.waitFor(() => expect(root.querySelector(".sheet-recovery-panel")).not.toBeNull());
    expect(root.textContent).toContain("Recovered workbook");
    expect(root.textContent).toContain("Older than 7 days");
    const recover = Array.from(root.querySelectorAll("button")).find((button) => button.textContent?.trim() === "Recover");
    expect(recover).toBeDefined();
    recover!.click();
    await vi.waitFor(() => expect(restore).toHaveBeenCalledWith("100-2-0"));
    await vi.waitFor(() => expect(root.querySelector(".sheet-recovery-panel")).toBeNull());
  });
});


describe("Sheet localized errors", () => {
  it("shows a user-readable message and keeps the stable diagnostic code", () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.setError(ERROR_CODES.sheetExternalChangeConflict);
    const root = mount(repository);
    expect(root.textContent).toContain("Save to a new location");
    expect(root.textContent).not.toContain(ERROR_CODES.sheetExternalChangeConflict);
    expect(root.querySelector('[data-error-code="sheet.external_change_conflict"]')).not.toBeNull();
    repository.setError("C:/private/book.tko");
    expect(root.textContent).toContain("Sheet operation failed");
    expect(root.textContent).not.toContain("C:/private/book.tko");
    expect(root.querySelector("[data-error-code]")).toBeNull();
  });

  it("localizes autosave errors without changing the dirty state", () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    repository.markDirty();
    repository.setAutosaveError(ERROR_CODES.sheetFileWriteFailed);
    const root = mount(repository);
    expect(root.textContent).toContain("The file could not be written.");
    expect(root.querySelector('[data-error-code="sheet.file_write_failed"]')).not.toBeNull();
    expect(repository.dirty()).toBe(true);
  });
});


describe("Sheet editor draft close protection", () => {
  it("tracks a changed grid draft without changing canonical dirty state", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const controller = controllerStub();
    const resolver = new SheetKeyboardShortcutService();
    controller.resolveKeyboardShortcut = (input) => resolver.resolve(input);
    const root = mount(repository, controller);
    const input = root.querySelector<HTMLInputElement>('input[aria-label="A1"]')!;
    input.focus();
    input.value = "pending draft";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await vi.waitFor(() => expect(repository.pendingDraft()).toBe(true));
    expect(repository.dirty()).toBe(false);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await vi.waitFor(() => expect(repository.pendingDraft()).toBe(false));
  });

  it("does not leave the Sheet view when its controller vetoes the transition", () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const controller = controllerStub();
    controller.canLeaveSheetView = () => false;
    const home = vi.fn();
    const root = mount(repository, controller, home);
    const button = root.querySelector<HTMLButtonElement>(".office-titlebar__home")!;
    button.click();
    expect(home).not.toHaveBeenCalled();
    controller.canLeaveSheetView = () => true;
    button.click();
    expect(home).toHaveBeenCalledTimes(1);
  });
});


it("shows the close warning without replacing the native operation status", () => {
  const repository = new SheetSessionRepository();
  repository.setDocument(DOCUMENT);
  repository.setCloseError(ERROR_CODES.sheetCloseBusy);
  repository.setLoading();
  const root = mount(repository);
  expect(root.querySelector('[data-error-code="sheet.close_busy"]')?.textContent).toContain("A document operation");
  expect(repository.status()).toBe("loading");
  expect(repository.errorCode()).toBeNull();
});


describe("Sheet shared quick actions and exclusive menus", () => {
  it("uses the canonical file actions from the rail without overwriting an unchanged cell", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const controller = controllerStub();
    controller.openDocument = vi.fn().mockResolvedValue(true);
    controller.saveDocument = vi.fn().mockResolvedValue(true);
    controller.commitCell = vi.fn().mockResolvedValue(undefined);
    const root = mount(repository, controller);
    const rail = root.querySelector<HTMLElement>(".suite-quick-actions")!;
    const action = (id: string) => rail.querySelector<HTMLButtonElement>(`[data-quick-action="${id}"]`)!;
    expect(rail).not.toBeNull();
    expect(action("preview").disabled).toBe(false);
    expect(action("print").disabled).toBe(false);
    expect(action("pdf").disabled).toBe(false);
    expect(action("pdf").title).toContain("Print to PDF");

    const input = root.querySelector<HTMLInputElement>('input[aria-label="A1"]')!;
    input.focus();
    expect(action("save").disabled).toBe(false);
    action("save").click();
    expect(controller.saveDocument).toHaveBeenCalledWith(false);
    expect(controller.commitCell).not.toHaveBeenCalled();

    action("saveAs").click();
    expect(controller.saveDocument).toHaveBeenCalledWith(true);
    action("open").click();
    expect(controller.openDocument).toHaveBeenCalledTimes(1);

    input.focus();
    input.value = "unsaved draft";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await vi.waitFor(() => expect(repository.pendingDraft()).toBe(true));
    expect(action("open").disabled).toBe(true);
    expect(action("new").disabled).toBe(true);
    expect(action("save").disabled).toBe(true);
    expect(action("preview").disabled).toBe(true);
    expect(action("print").disabled).toBe(true);
    expect(action("pdf").disabled).toBe(true);
    expect(input.value).toBe("unsaved draft");
    expect(controller.commitCell).not.toHaveBeenCalled();
  });

  it("closes the previous menu, and dismisses on selection, outside pointer and Escape", () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const root = mount(repository);
    const summaries = Array.from(root.querySelectorAll<HTMLElement>(".sheet-menu summary"));
    const open = () => root.querySelectorAll<HTMLDetailsElement>(".sheet-menu[open]");
    for (const summary of summaries) {
      summary.click();
      expect(open()).toHaveLength(1);
      expect(open()[0]).toBe(summary.parentElement);
    }
    const last = summaries[summaries.length - 1]!;
    last.click();
    expect(open()).toHaveLength(0);
    summaries[0]!.click();
    root.querySelector<HTMLButtonElement>(".sheet-menu[open] button")!.click();
    expect(open()).toHaveLength(0);
    summaries[1]!.click();
    document.body.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    expect(open()).toHaveLength(0);
    summaries[1]!.click();
    summaries[1]!.focus();
    const composing = new KeyboardEvent("keydown", { key: "Escape", isComposing: true, bubbles: true, cancelable: true });
    summaries[1]!.dispatchEvent(composing);
    expect(open()).toHaveLength(1);
    expect(composing.defaultPrevented).toBe(false);
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    summaries[1]!.dispatchEvent(escape);
    expect(open()).toHaveLength(0);
    expect(escape.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(summaries[1]);
  });
});

describe("Sheet print preview commands", () => {
  it("renders real read-only page, closes with Escape, and calls print only on print action", async () => {
    const repository = new SheetSessionRepository();
    repository.setDocument(DOCUMENT);
    const controller = controllerStub();
    controller.openPrintPreview = vi.fn(async (orientation: "landscape" | "portrait" = "landscape") => {
      repository.setPrintPreview({ documentId: DOCUMENT.id, revision: DOCUMENT.revision, worksheetId: "worksheet-1",
        worksheetName: "Sheet1", title: "Sheet", selectionOnly: false, orientation,
        range: { startRow: 0, endRow: 0, startColumn: 0, endColumn: 0 },
        pages: [{ columns: ["A"], rows: [{ number: 1, cells: [{ text: "12.34", format: null, numeric: true }] }] }] });
      return true;
    });
    controller.closePrintPreview = vi.fn(() => repository.setPrintPreview(null));
    controller.printDocument = vi.fn(() => true);
    const root = mount(repository, controller);
    const action = (name: string) => root.querySelector<HTMLButtonElement>(`[data-quick-action="${name}"]`)!;
    action("preview").click();
    expect(root.querySelector(".sheet-print-page td")?.textContent).toBe("12.34");
    expect(root.querySelector(".sheet-print-preview [role=alert]")).toBeNull();
    expect(controller.printDocument).not.toHaveBeenCalled();
    const select = root.querySelector<HTMLSelectElement>(".sheet-print-preview__orientation select")!;
    select.value = "portrait";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    expect(controller.openPrintPreview).toHaveBeenLastCalledWith("portrait");
    expect(root.querySelector<HTMLElement>(".sheet-print-page")?.style.width).toBe("210mm");
    expect(root.querySelector<HTMLElement>(".sheet-print-page")?.style.minHeight).toBe("297mm");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(root.querySelector(".sheet-print-preview")).toBeNull();
    expect(controller.closePrintPreview).toHaveBeenCalled();
    action("pdf").click();
    expect(root.querySelector(".sheet-print-preview")?.textContent).toContain("PDF printer");
    expect(controller.printDocument).not.toHaveBeenCalled();
    root.querySelector<HTMLButtonElement>(".sheet-print-preview__actions button")!.click();
    expect(controller.printDocument).toHaveBeenCalledTimes(1);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    action("print").click();
    await vi.waitFor(() => expect(controller.printDocument).toHaveBeenCalledTimes(2));
  });
});
