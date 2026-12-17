// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/views/sheet-types.ts
// # 📌 Amac: Tauri backend tarafindan gelen Sheet read-only DTO kontratlarini typed tanimlar
// # 📌 Modul - FileType: View - TypeScript
// Version: 0.11.0
// Aciklama: Sheet belge, cell/format, table, conditional formatting, chart, selection range, aggregate, row-query ve stabil desktop error read-model tiplerini tasir
// Bagimli Oldugu Katman: View

import type { SheetChartType } from "../config/sheet-charts";

export type SheetCellValueView =
  | { readonly kind: "text"; readonly value: string }
  | { readonly kind: "number"; readonly value: number }
  | { readonly kind: "boolean"; readonly value: boolean }
  | { readonly kind: "formula"; readonly value: string };

export interface SheetCellView {
  readonly row: number;
  readonly column: number;
  readonly value: SheetCellValueView;
}

interface SheetWorksheetView {
  readonly id: string;
  readonly name: string;
  readonly cellCount: number;
  readonly cells: readonly SheetCellView[];
}

export type SheetHorizontalAlignmentView = "general" | "left" | "center" | "right";

export interface SheetCellFormatView {
  readonly bold: boolean;
  readonly italic: boolean;
  readonly underline: boolean;
  readonly horizontalAlignment: SheetHorizontalAlignmentView;
  readonly decimalPlaces: number | null;
}

export type SheetFilterModeView =
  | "none"
  | "nonEmpty"
  | "textContains"
  | "numberGreaterThan"
  | "numberLessThan"
  | "booleanTrue"
  | "booleanFalse";

export type SheetSortDirectionView = "none" | "ascending" | "descending";

export type SheetFilterConditionView =
  | { readonly kind: "nonEmpty" }
  | { readonly kind: "textContains"; readonly value: string }
  | { readonly kind: "numberGreaterThan"; readonly value: number }
  | { readonly kind: "numberLessThan"; readonly value: number }
  | { readonly kind: "booleanEquals"; readonly value: boolean };

export interface SheetRangeView {
  readonly startRow: number;
  readonly endRow: number;
  readonly startColumn: number;
  readonly endColumn: number;
}

export type SheetConditionalFormatModeView =
  | "numberGreaterThan"
  | "numberLessThan"
  | "numberEquals"
  | "textContains";

export type SheetConditionalFormatConditionView =
  | { readonly kind: "numberGreaterThan"; readonly value: number }
  | { readonly kind: "numberLessThan"; readonly value: number }
  | { readonly kind: "numberEquals"; readonly value: number }
  | { readonly kind: "textContains"; readonly value: string };

export type SheetConditionalFormatStyleView = "warning" | "success" | "accent";

export interface SheetConditionalFormatRuleView extends SheetRangeView {
  readonly id: string;
  readonly worksheetId: string;
  readonly condition: SheetConditionalFormatConditionView;
  readonly style: SheetConditionalFormatStyleView;
  readonly priority: number;
}

export interface SheetConditionalFormatCreateRequestView {
  readonly documentId: string;
  readonly worksheetId: string;
  readonly range: SheetRangeView;
  readonly condition: SheetConditionalFormatConditionView;
  readonly style: SheetConditionalFormatStyleView;
}

export interface SheetConditionalFormatRemoveRequestView {
  readonly documentId: string;
  readonly ruleId: string;
}

export interface SheetConditionalFormatMatchesRequestView {
  readonly documentId: string;
  readonly worksheetId: string;
  readonly range: SheetRangeView;
}

export interface SheetConditionalFormatMatchView {
  readonly row: number;
  readonly column: number;
  readonly style: SheetConditionalFormatStyleView;
}

export interface SheetTableView extends SheetRangeView {
  readonly id: string;
  readonly worksheetId: string;
  readonly name: string;
}

export interface SheetTableCreateRequestView {
  readonly documentId: string;
  readonly worksheetId: string;
  readonly range: SheetRangeView;
}

export interface SheetTableRemoveRequestView {
  readonly documentId: string;
  readonly tableId: string;
}

export type SheetChartTypeView = SheetChartType;

interface SheetChartView {
  readonly id: string;
  readonly worksheetId: string;
  readonly chartType: SheetChartTypeView;
  readonly title: string;
  readonly startRow: number;
  readonly endRow: number;
  readonly categoryColumn: number;
  readonly valueColumn: number;
}

export interface SheetChartCreateRequestView {
  readonly documentId: string;
  readonly worksheetId: string;
  readonly chartType: SheetChartTypeView;
  readonly title: string;
  readonly startRow: number;
  readonly endRow: number;
  readonly categoryColumn: number;
  readonly valueColumn: number;
}

export interface SheetChartRemoveRequestView {
  readonly documentId: string;
  readonly chartId: string;
}

export interface SheetChartDataRequestView {
  readonly documentId: string;
  readonly chartId: string;
}

export interface SheetChartDataPointView {
  readonly category: string;
  readonly value: number;
}

export interface SheetChartDataView {
  readonly points: readonly SheetChartDataPointView[];
}

export interface SheetRangeSummaryRequestView {
  readonly documentId: string;
  readonly worksheetId: string;
  readonly range: SheetRangeView;
}

export interface SheetRangeSummaryView {
  readonly count: number;
  readonly numericCount: number;
  readonly sum: number;
  readonly average: number | null;
}

export interface SheetRowQueryRequestView {
  readonly documentId: string;
  readonly worksheetId: string;
  readonly range: {
    readonly startRow: number;
    readonly endRow: number;
    readonly startColumn: number;
    readonly endColumn: number;
  };
  readonly filter:
    | {
        readonly column: number;
        readonly condition: SheetFilterConditionView;
      }
    | null;
  readonly sort:
    | {
        readonly column: number;
        readonly direction: Exclude<SheetSortDirectionView, "none">;
      }
    | null;
}

export interface SheetRowQueryResultView {
  readonly rows: readonly number[];
}

export interface SheetRowQueryStateView {
  readonly column: number;
  readonly range: SheetRangeView;
  readonly filterMode: SheetFilterModeView;
  readonly filterValue: string;
  readonly sortDirection: SheetSortDirectionView;
  readonly rows: readonly number[];
}

export interface SheetSelectionRangeView extends SheetRangeView {}

export interface SheetFreezeStateView {
  readonly rows: number;
  readonly columns: number;
}

export interface SheetSelectionView {
  readonly reference: string;
  readonly row: number;
  readonly column: number;
  readonly rawValue: string;
  readonly evaluatedValue: SheetCellValueView | null;
  readonly evaluationErrorCode: string | null;
  readonly format: SheetCellFormatView | null;
}

export interface SheetDocumentView {
  readonly id: string;
  readonly title: string;
  readonly revision: number;
  readonly worksheets: readonly SheetWorksheetView[];
  readonly conditionalFormats: readonly SheetConditionalFormatRuleView[];
  readonly tables: readonly SheetTableView[];
  readonly charts: readonly SheetChartView[];
  readonly chartCount: number;
}

export interface SheetDesktopErrorView {
  readonly code: string;
}


export interface SheetOpenView {
  readonly document: SheetDocumentView;
  readonly path: string;
}

export interface SheetSaveReceiptView {
  readonly path: string;
  readonly revision: number;
  readonly lockOwned: boolean;
  readonly previousLockReleased: boolean;
  readonly recoveryCleared: boolean;
}

export interface SheetHistoryAvailabilityView {
  readonly canUndo: boolean;
  readonly canRedo: boolean;
}

export interface SheetAutosaveReceiptView {
  readonly snapshotId: string;
  readonly revision: number;
  readonly previousSnapshotCleared: boolean;
}

export interface SheetRecoveryCandidateView {
  readonly snapshotId: string;
  readonly documentId: string;
  readonly title: string;
  readonly sourcePath: string | null;
  readonly persistedRevision: number;
  readonly recoveryRevision: number;
  readonly createdAtUnixMs: number;
  readonly pastRetentionAge: boolean;
}

export interface SheetRecoveryScanView {
  readonly candidates: readonly SheetRecoveryCandidateView[];
  readonly invalidEntries: number;
}
