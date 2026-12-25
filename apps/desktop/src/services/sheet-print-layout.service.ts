// Dosya Yolu: REPO_ROOT/apps/desktop/src/services/sheet-print-layout.service.ts
// Amac: Aktif Sheet snapshot'ini cell format ve canonical hesap sonuclariyla sayfalar
// Modul - FileType: Service - TypeScript
// Version: 0.13.2
// Aciklama: Sparse used range/selection, bounded IPC, immutable page projection
// Bagimli Oldugu Katman: Service -> Config -> Model -> Tool
import { SHEET_PRINT, SHEET_PRINT_GEOMETRY, SHEET_PRINT_DEFAULT_ORIENTATION, type SheetPrintOrientation } from "../config/sheet-print";
import { ERROR_CODES } from "../config/error-codes";
import type { SheetPrintCell, SheetPrintError, SheetPrintPage, SheetPrintSnapshot, SheetPrintRow } from "../models/sheet-print-model";
import type { SheetCellValueView, SheetDocumentView, SheetRangeView } from "../views/sheet-types";
import type { TauriSheetTool } from "../tools/tauri-sheet.tool";
import { SheetReferenceTool } from "../tools/sheet-reference.tool";

const REFERENCE = new SheetReferenceTool();
const EMPTY: SheetPrintCell = { text: "", format: null, numeric: false };
const FORMULA_ERRORS = new Set<string>([
  ERROR_CODES.sheetInvalidFormula, ERROR_CODES.sheetFormulaCycle, ERROR_CODES.sheetFormulaDepthExceeded,
  ERROR_CODES.sheetFormulaDivisionByZero, ERROR_CODES.sheetFormulaNonNumericReference,
  ERROR_CODES.sheetFormulaResultNotFinite, ERROR_CODES.sheetFormulaRangeNotAllowed, ERROR_CODES.sheetFormulaRangeTooLarge,
]);

export class SheetPrintLayoutError extends Error {
  public constructor(public readonly reason: SheetPrintError) { super(reason); }
}

function wrap(text: string): string {
  // Normalize line breaks without interpreting document text as markup.
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  if (Array.from(text).length > SHEET_PRINT.maxCellScalars) throw new SheetPrintLayoutError("limit");
  return lines.flatMap(line => {
    const chars = Array.from(line.replace(/\t/g, "    "));
    const result: string[] = [];
    let current = "", units = 0;
    for (const character of chars) {
      const width = character.codePointAt(0)! >= 0x2e80 ? 2 : 1;
      if (units + width > SHEET_PRINT.charsPerLine) {
        result.push(current); current = ""; units = 0;
      }
      current += character; units += width;
    }
    result.push(current);
    return result;
  }).join("\n");
}

function valueText(value: SheetCellValueView, decimals: number | null): string {
  if (value.kind === "number") return decimals === null ? String(value.value) : value.value.toFixed(decimals);
  return String(value.value);
}

export class SheetPrintLayoutService {
  public constructor(private readonly reader: Pick<TauriSheetTool, "getCellFormat" | "getEvaluatedCell">) {}

  public async layout(document: SheetDocumentView, worksheetId: string, selection: SheetRangeView | null,
    isCurrent: () => boolean, formulaErrorText: (code: string) => string,
    orientation: SheetPrintOrientation = SHEET_PRINT_DEFAULT_ORIENTATION): Promise<SheetPrintSnapshot> {
    const geometry = SHEET_PRINT_GEOMETRY[orientation];
    const worksheet = document.worksheets.find(item => item.id === worksheetId);
    if (!worksheet) throw new SheetPrintLayoutError("stale");
    // Only an explicit rectangular selection larger than one cell overrides the used area.
    const selectionOnly = selection !== null && (selection.startRow !== selection.endRow || selection.startColumn !== selection.endColumn);
    let range: SheetRangeView = { startRow: 0, endRow: 0, startColumn: 0, endColumn: 0 };
    if (selectionOnly) range = selection;
    else if (worksheet.cells.length > 0) {
      let startRow = worksheet.cells[0]!.row, endRow = startRow;
      let startColumn = worksheet.cells[0]!.column, endColumn = startColumn;
      for (const cell of worksheet.cells) {
        startRow = Math.min(startRow, cell.row); endRow = Math.max(endRow, cell.row);
        startColumn = Math.min(startColumn, cell.column); endColumn = Math.max(endColumn, cell.column);
      }
      range = { startRow, endRow, startColumn, endColumn };
    }
    const rowCount = range.endRow - range.startRow + 1, columnCount = range.endColumn - range.startColumn + 1;
    if (![range.startRow, range.startColumn, range.endRow, range.endColumn].every(v => Number.isSafeInteger(v) && v >= 0)
      || rowCount < 1 || columnCount < 1 || rowCount * columnCount > SHEET_PRINT.maxSlots) throw new SheetPrintLayoutError("limit");
    const populated = worksheet.cells.filter(cell => cell.row >= range.startRow && cell.row <= range.endRow
      && cell.column >= range.startColumn && cell.column <= range.endColumn);
    if (populated.length > SHEET_PRINT.maxPopulatedCells) throw new SheetPrintLayoutError("limit");
    const data = new Map<string, SheetPrintCell>();
    const check = () => { if (!isCurrent()) throw new SheetPrintLayoutError("stale"); };
    for (let start = 0; start < populated.length; start += SHEET_PRINT.readBatchSize) {
      check();
      const batch = populated.slice(start, start + SHEET_PRINT.readBatchSize);
      const results = await Promise.all(batch.map(async cell => {
        const reference = REFERENCE.reference(cell.row + 1, cell.column + 1);
        const input = { documentId: document.id, worksheetId, reference };
        const format = await this.reader.getCellFormat(input);
        let value = cell.value;
        let text: string;
        if (value.kind === "formula") {
          try {
            const evaluated = await this.reader.getEvaluatedCell(input);
            if (!evaluated || evaluated.value.kind === "formula") throw new SheetPrintLayoutError("read");
            value = evaluated.value;
            text = valueText(value, format.decimalPlaces);
          } catch (error) {
            const code = typeof error === "object" && error !== null && "code" in error ? String(error.code) : "";
            if (!FORMULA_ERRORS.has(code)) throw error;
            text = formulaErrorText(code);
          }
        } else text = valueText(value, format.decimalPlaces);
        return [reference, { text: wrap(text), format, numeric: value.kind === "number" }] as const;
      }));
      check();
      for (const [reference, item] of results) data.set(reference, item);
    }

    const pages: SheetPrintPage[] = [];
    const pushPage = (columns: readonly string[], rows: readonly SheetPrintRow[]) => {
      if (pages.length >= SHEET_PRINT.maxPages) throw new SheetPrintLayoutError("limit");
      pages.push({ columns, rows });
    };
    for (let first = range.startColumn; first <= range.endColumn; first += geometry.columnsPerPage) {
      const end = Math.min(first + geometry.columnsPerPage - 1, range.endColumn);
      const columns = Array.from({ length: end - first + 1 }, (_, index) => REFERENCE.columnLabel(first + index + 1));
      let rows: SheetPrintRow[] = [], units = 0;
      for (let row = range.startRow; row <= range.endRow; row++) {
        const cells = Array.from({ length: columns.length }, (_, index) =>
          data.get(REFERENCE.reference(row + 1, first + index + 1)) ?? EMPTY);
        // One extra unit accounts for row padding and border.
        const rowUnits = 1 + Math.max(...cells.map(cell => cell.text.split("\n").length));
        if (rowUnits > geometry.rowUnitsPerPage) throw new SheetPrintLayoutError("limit");
        if (rows.length && units + rowUnits > geometry.rowUnitsPerPage) {
          pushPage(columns, rows); rows = []; units = 0;
        }
        rows.push({ number: row + 1, cells }); units += rowUnits;
      }
      if (rows.length) pushPage(columns, rows);
    }
    check();
    return { documentId: document.id, revision: document.revision, worksheetId, worksheetName: worksheet.name,
      title: document.title, range, selectionOnly, orientation, pages };
  }
}
