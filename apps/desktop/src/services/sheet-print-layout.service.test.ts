// Dosya Yolu: REPO_ROOT/apps/desktop/src/services/sheet-print-layout.service.test.ts
// Amac: Sheet print projection, canonical evaluation, limit ve stale snapshot regresyonu
// Modul - FileType: Test - TypeScript
// Version: 0.13.2
// Aciklama: Bounded sayfalama, selection, format, formuller ve cancel
// Bagimli Oldugu Katman: Test -> Service
import { describe, expect, it, vi } from "vitest";
import { ERROR_CODES } from "../config/error-codes";
import { SHEET_PRINT } from "../config/sheet-print";
import type { SheetCellFormatView, SheetCellView, SheetDocumentView } from "../views/sheet-types";
import { SheetPrintLayoutService } from "./sheet-print-layout.service";

const FORMAT: SheetCellFormatView = { bold: true, italic: true, underline: true, horizontalAlignment: "right", decimalPlaces: 2 };
const cell = (row: number, column: number, value: SheetCellView["value"]): SheetCellView => ({ row, column, value });
function documentWith(cells: readonly SheetCellView[]): SheetDocumentView {
  return { id: "book", title: "Bütçe", revision: 4, worksheets: [{ id: "sheet", name: "Sayfa 1", cells, cellCount: cells.length }],
    conditionalFormats: [], tables: [], charts: [], chartCount: 0 };
}
const reader = () => ({
  getCellFormat: vi.fn(async () => FORMAT),
  getEvaluatedCell: vi.fn(async () => cell(1, 2, { kind: "number", value: 10.75 })),
});
describe("SheetPrintLayoutService", () => {
  it("prints the canonical calculation and formatting without changing the source", async () => {
    const tool = reader();
    const doc = documentWith([cell(1, 1, { kind: "text", value: "<Bütçe>" }), cell(1, 2, { kind: "formula", value: "=5+5.75" })]);
    const before = JSON.stringify(doc);
    const model = await new SheetPrintLayoutService(tool).layout(doc, "sheet", null, () => true, code => code);
    expect(model.range).toEqual({ startRow: 1, endRow: 1, startColumn: 1, endColumn: 2 });
    expect(model.pages[0]!.columns).toEqual(["B", "C"]);
    expect(model.pages[0]!.rows[0]!.cells).toEqual([
      { text: "<Bütçe>", format: FORMAT, numeric: false },
      { text: "10.75", format: FORMAT, numeric: true },
    ]);
    expect(tool.getEvaluatedCell).toHaveBeenCalledTimes(1);
    expect(JSON.stringify(doc)).toBe(before);
  });
  it("includes blank cells and only fetches occupied values within a selected range", async () => {
    const tool = reader();
    const result = await new SheetPrintLayoutService(tool).layout(
      documentWith([cell(0, 0, { kind: "text", value: "outside" }), cell(3, 4, { kind: "number", value: 7 })]),
      "sheet", { startRow: 2, endRow: 3, startColumn: 3, endColumn: 4 }, () => true, code => code);
    expect(result.selectionOnly).toBe(true);
    expect(result.pages[0]!.rows[0]!.cells.map(c => c.text)).toEqual(["", ""]);
    expect(result.pages[0]!.rows[1]!.cells[1]!.text).toBe("7.00");
    expect(tool.getCellFormat).toHaveBeenCalledTimes(1);
  });
  it("splits both columns and rows, preserves values on the last page", async () => {
    const tool = reader();
    const result = await new SheetPrintLayoutService(tool).layout(documentWith([
      cell(0, 0, { kind: "text", value: "first" }), cell(23, 7, { kind: "text", value: "last" }),
    ]), "sheet", null, () => true, code => code);
    expect(result.pages).toHaveLength(4);
    expect(result.pages.at(-1)?.columns).toEqual(["G", "H"]);
    expect(result.pages.at(-1)?.rows.at(-1)?.cells[1]?.text).toBe("last");
  });
  it("uses portrait geometry and repaginates columns instead of rotating the existing pages", async () => {
    const doc = documentWith([
      cell(0, 0, { kind: "text", value: "first" }),
      cell(0, 5, { kind: "text", value: "last" }),
    ]);
    const service = new SheetPrintLayoutService(reader());
    const landscape = await service.layout(doc, "sheet", null, () => true, code => code);
    const portrait = await service.layout(doc, "sheet", null, () => true, code => code, "portrait");
    expect(landscape.orientation).toBe("landscape");
    expect(landscape.pages).toHaveLength(1);
    expect(portrait.orientation).toBe("portrait");
    expect(portrait.pages).toHaveLength(2);
    expect(portrait.pages[1]!.columns).toEqual(["E", "F"]);
    expect(portrait.pages[1]!.rows[0]!.cells[1]!.text).toBe("last");
  });
  it("wraps wide Unicode and tabs conservatively", async () => {
    const value = "🙂".repeat(9) + "\tTürkçe";
    const result = await new SheetPrintLayoutService(reader()).layout(documentWith([
      cell(0, 0, { kind: "text", value }),
    ]), "sheet", null, () => true, code => code);
    expect(result.pages[0]!.rows[0]!.cells[0]!.text).toBe("🙂".repeat(8) + "\n🙂    Türkçe");
  });
  it("represents an empty worksheet as an empty A1 page", async () => {
    const tool = reader();
    const result = await new SheetPrintLayoutService(tool).layout(documentWith([]), "sheet", null, () => true, code => code);
    expect(result.pages).toHaveLength(1);
    expect(result.pages[0]!.rows[0]!.cells[0]!.text).toBe("");
    expect(tool.getCellFormat).not.toHaveBeenCalled();
  });
  it("fails before reading a large sparse bounding rectangle", async () => {
    const tool = reader();
    await expect(new SheetPrintLayoutService(tool).layout(
      documentWith([cell(0, 0, { kind: "number", value: 1 }), cell(1000000, 10000, { kind: "number", value: 2 })]),
      "sheet", null, () => true, code => code)).rejects.toMatchObject({ reason: "limit" });
    expect(tool.getCellFormat).not.toHaveBeenCalled();
  });
  it("does not silently truncate long text", async () => {
    await expect(new SheetPrintLayoutService(reader()).layout(documentWith([
      cell(0, 0, { kind: "text", value: "x".repeat(SHEET_PRINT.maxCellScalars + 1) }),
    ]), "sheet", null, () => true, code => code)).rejects.toMatchObject({ reason: "limit" });
  });
  it("wraps text including line breaks and shows known formula errors, never raw formulas", async () => {
    const tool = reader();
    tool.getEvaluatedCell.mockRejectedValue({ code: ERROR_CODES.sheetFormulaDivisionByZero });
    const result = await new SheetPrintLayoutService(tool).layout(documentWith([
      cell(0, 0, { kind: "text", value: "123456789012345678\nTürkçe" }),
      cell(0, 1, { kind: "formula", value: "=1/0" }),
    ]), "sheet", null, () => true, () => "Division by zero");
    expect(result.pages[0]!.rows[0]!.cells.map(c => c.text)).toEqual(["1234567890123456\n78\nTürkçe", "Division by zero"]);
    tool.getEvaluatedCell.mockRejectedValue({ code: ERROR_CODES.stateLock });
    await expect(new SheetPrintLayoutService(tool).layout(documentWith([
      cell(0, 0, { kind: "formula", value: "=1/0" }),
    ]), "sheet", null, () => true, code => code)).rejects.toEqual({ code: ERROR_CODES.stateLock });
  });
  it("stops stale/cancelled reads rather than returning mixed revisions", async () => {
    const tool = reader();
    let current = true;
    tool.getCellFormat.mockImplementation(async () => { current = false; return FORMAT; });
    await expect(new SheetPrintLayoutService(tool).layout(documentWith([
      cell(0, 0, { kind: "text", value: "data" }),
    ]), "sheet", null, () => current, code => code)).rejects.toMatchObject({ reason: "stale" });
  });
});
