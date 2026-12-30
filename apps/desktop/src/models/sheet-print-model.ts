// Dosya Yolu: REPO_ROOT/apps/desktop/src/models/sheet-print-model.ts
// Amac: Sheet canonical read-only baski snapshot ve sayfa kontrati
// Modul - FileType: Model - TypeScript
// Version: 0.13.2
// Aciklama: Belgeden bagimsiz immutable preview projection; edit state degismez
// Bagimli Oldugu Katman: Model -> View types
import type { SheetPrintOrientation } from "../config/sheet-print";
import type { SheetCellFormatView, SheetRangeView } from "../views/sheet-types";

export interface SheetPrintCell {
  readonly text: string;
  readonly format: SheetCellFormatView | null;
  readonly numeric: boolean;
}
export interface SheetPrintRow {
  readonly number: number;
  readonly cells: readonly SheetPrintCell[];
}
export interface SheetPrintPage {
  readonly columns: readonly string[];
  readonly rows: readonly SheetPrintRow[];
}
export interface SheetPrintSnapshot {
  readonly documentId: string;
  readonly revision: number;
  readonly worksheetId: string;
  readonly worksheetName: string;
  readonly title: string;
  readonly range: SheetRangeView;
  readonly selectionOnly: boolean;
  readonly orientation: SheetPrintOrientation;
  readonly pages: readonly SheetPrintPage[];
}
export type SheetPrintError = "busy" | "limit" | "read" | "stale" | "unavailable";
export type SheetPrintMode = "preview" | "print" | "pdf";
