// Dosya Yolu: REPO_ROOT/apps/desktop/src/config/sheet-print.ts
// Amac: Sheet A4 baski layout ve kaynak limitlerini merkezi tutar
// Modul - FileType: Config - TypeScript
// Version: 0.13.2
// Aciklama: Sinirli, yatay/dikey A4, satir ve sutun sayfalama kontrati
// Bagimli Oldugu Katman: Config
import { TWIPS_PER_INCH } from "./layout";

export const SHEET_PRINT = {
  marginMm: 10,
  rowHeaderWidthPx: 70,
  columnWidthPx: 156,
  charsPerLine: 16,
  maxCellScalars: 320,
  maxSlots: 12000,
  maxPopulatedCells: 2000,
  maxPages: 80,
  readBatchSize: 16,
} as const;
export const SHEET_PRINT_GEOMETRY = {
  landscape: { widthMm: 297, heightMm: 210, columnsPerPage: 6, rowUnitsPerPage: 32 },
  portrait: { widthMm: 210, heightMm: 297, columnsPerPage: 4, rowUnitsPerPage: 44 },
} as const;
export type SheetPrintOrientation = keyof typeof SHEET_PRINT_GEOMETRY;
export const SHEET_PRINT_DEFAULT_ORIENTATION: SheetPrintOrientation = "landscape";

export function sheetPrintPageSettings(orientation: SheetPrintOrientation) {
  const geometry = SHEET_PRINT_GEOMETRY[orientation];
  return {
    widthTwips: Math.round(geometry.widthMm * TWIPS_PER_INCH / 25.4),
    heightTwips: Math.round(geometry.heightMm * TWIPS_PER_INCH / 25.4),
  };
}
