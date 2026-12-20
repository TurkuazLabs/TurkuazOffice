// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/repositories/sheet-session.repository.ts
// # 📌 Amac: Desktop Sheet oturum read-model ve durum bilgisini bellekte tutar
// # 📌 Modul - FileType: Repo - TypeScript
// Version: 0.11.0
// Aciklama: Backend snapshot, dirty-state, secim, chart data, range summary, conditional-format cache, sparse format cache ve row-query state'ini reactive saklar
// Bagimli Oldugu Katman: Repo

import { createSignal, type Accessor } from "solid-js";
import type { SheetPrintError, SheetPrintSnapshot } from "../models/sheet-print-model";

import type {
  SheetCellFormatView,
  SheetChartDataView,
  SheetConditionalFormatMatchView,
  SheetConditionalFormatStyleView,
  SheetDocumentView,
  SheetFreezeStateView,
  SheetHistoryAvailabilityView,
  SheetAutosaveReceiptView,
  SheetRecoveryScanView,
  SheetRangeSummaryView,
  SheetRowQueryStateView,
  SheetSelectionRangeView,
  SheetSelectionView,
} from "../views/sheet-types";

export type SheetSessionStatus = "idle" | "loading" | "ready" | "error";

export class SheetSessionRepository {
  private readonly printPreviewSignal = createSignal<SheetPrintSnapshot | null>(null);
  private readonly printBusySignal = createSignal(false);
  private readonly printErrorSignal = createSignal<SheetPrintError | null>(null);
  public readonly printPreview = this.printPreviewSignal[0];
  public readonly printBusy = this.printBusySignal[0];
  public readonly printError = this.printErrorSignal[0];
  public setPrintPreview(value: SheetPrintSnapshot | null): void { this.printPreviewSignal[1](value); }
  public setPrintBusy(value: boolean): void { this.printBusySignal[1](value); }
  public setPrintError(value: SheetPrintError | null): void { this.printErrorSignal[1](value); }

  private readonly documentSignal = createSignal<SheetDocumentView | null>(null);
  private readonly worksheetIdSignal = createSignal<string | null>(null);
  private readonly statusSignal = createSignal<SheetSessionStatus>("idle");
  private readonly dirtySignal = createSignal(false);
  private readonly pendingDraftSignal = createSignal(false);
  private readonly closeErrorSignal = createSignal<string | null>(null);
  private readonly recoveryScanSignal = createSignal<SheetRecoveryScanView | null>(null);
  private readonly recoveryErrorSignal = createSignal<string | null>(null);
  private readonly recoveryBusySignal = createSignal(false);
  private readonly autosaveReceiptSignal = createSignal<SheetAutosaveReceiptView | null>(null);
  private readonly autosaveErrorSignal = createSignal<string | null>(null);
  private readonly historySignal = createSignal<SheetHistoryAvailabilityView>({ canUndo: false, canRedo: false });
  private readonly filePathSignal = createSignal<string | null>(null);
  private readonly errorCodeSignal = createSignal<string | null>(null);
  private readonly selectionSignal = createSignal<SheetSelectionView | null>(null);
  private readonly selectionRangeSignal = createSignal<SheetSelectionRangeView | null>(null);
  private readonly freezeStateSignal = createSignal<SheetFreezeStateView>({ rows: 0, columns: 0 });
  private readonly rangeSummarySignal = createSignal<SheetRangeSummaryView | null>(null);
  private readonly rangeSummaryErrorCodeSignal = createSignal<string | null>(null);
  private readonly cellFormatsSignal = createSignal<ReadonlyMap<string, SheetCellFormatView>>(
    new Map(),
  );
  private readonly conditionalFormatSignal = createSignal<
    ReadonlyMap<string, SheetConditionalFormatStyleView>
  >(new Map());
  private readonly conditionalFormatErrorCodeSignal = createSignal<string | null>(null);
  private readonly rowQuerySignal = createSignal<SheetRowQueryStateView | null>(null);
  private readonly rowQueryErrorCodeSignal = createSignal<string | null>(null);
  private readonly selectedChartIdSignal = createSignal<string | null>(null);
  private readonly chartDataSignal = createSignal<SheetChartDataView | null>(null);
  private readonly chartErrorCodeSignal = createSignal<string | null>(null);

  public readonly document: Accessor<SheetDocumentView | null> = this.documentSignal[0];
  public readonly activeWorksheet = () => {
    const document = this.document();
    return document?.worksheets.find((sheet) => sheet.id === this.worksheetIdSignal[0]())
      ?? document?.worksheets[0];
  };
  public readonly status: Accessor<SheetSessionStatus> = this.statusSignal[0];
  public readonly dirty: Accessor<boolean> = this.dirtySignal[0];
  public readonly pendingDraft: Accessor<boolean> = this.pendingDraftSignal[0];
  public readonly closeError: Accessor<string | null> = this.closeErrorSignal[0];
  public readonly history: Accessor<SheetHistoryAvailabilityView> = this.historySignal[0];
  public readonly recoveryScan = this.recoveryScanSignal[0];
  public readonly recoveryError = this.recoveryErrorSignal[0];
  public readonly recoveryBusy = this.recoveryBusySignal[0];
  public readonly autosaveReceipt = this.autosaveReceiptSignal[0];
  public readonly autosaveError = this.autosaveErrorSignal[0];
  public readonly filePath: Accessor<string | null> = this.filePathSignal[0];
  public readonly errorCode: Accessor<string | null> = this.errorCodeSignal[0];
  public readonly selection: Accessor<SheetSelectionView | null> = this.selectionSignal[0];
  public readonly selectionRange: Accessor<SheetSelectionRangeView | null> =
    this.selectionRangeSignal[0];
  public readonly freezeState: Accessor<SheetFreezeStateView> = this.freezeStateSignal[0];
  public readonly rangeSummary: Accessor<SheetRangeSummaryView | null> = this.rangeSummarySignal[0];
  public readonly rangeSummaryErrorCode: Accessor<string | null> =
    this.rangeSummaryErrorCodeSignal[0];
  public readonly conditionalFormatErrorCode: Accessor<string | null> =
    this.conditionalFormatErrorCodeSignal[0];
  public readonly rowQuery: Accessor<SheetRowQueryStateView | null> = this.rowQuerySignal[0];
  public readonly rowQueryErrorCode: Accessor<string | null> = this.rowQueryErrorCodeSignal[0];
  public readonly selectedChartId: Accessor<string | null> = this.selectedChartIdSignal[0];
  public readonly chartData: Accessor<SheetChartDataView | null> = this.chartDataSignal[0];
  public readonly chartErrorCode: Accessor<string | null> = this.chartErrorCodeSignal[0];

  public conditionalFormatStyle(
    row: number,
    column: number,
  ): SheetConditionalFormatStyleView | null {
    return this.conditionalFormatSignal[0]().get(this.conditionalFormatKey(row, column)) ?? null;
  }

  public setConditionalFormatMatches(matches: readonly SheetConditionalFormatMatchView[]): void {
    const next = new Map<string, SheetConditionalFormatStyleView>();
    for (const match of matches) {
      next.set(this.conditionalFormatKey(match.row, match.column), match.style);
    }
    this.conditionalFormatSignal[1](next);
    this.conditionalFormatErrorCodeSignal[1](null);
  }

  public setConditionalFormatError(errorCode: string): void {
    this.conditionalFormatSignal[1](new Map());
    this.conditionalFormatErrorCodeSignal[1](errorCode);
  }

  public clearConditionalFormats(): void {
    this.conditionalFormatSignal[1](new Map());
    this.conditionalFormatErrorCodeSignal[1](null);
  }

  public cellFormat(worksheetId: string, reference: string): SheetCellFormatView | null {
    return this.cellFormatsSignal[0]().get(this.formatKey(worksheetId, reference)) ?? null;
  }

  public setCellFormat(
    worksheetId: string,
    reference: string,
    format: SheetCellFormatView,
  ): void {
    const next = new Map(this.cellFormatsSignal[0]());
    next.set(this.formatKey(worksheetId, reference), format);
    this.cellFormatsSignal[1](next);
  }

  public clearCellFormats(): void {
    this.cellFormatsSignal[1](new Map());
  }

  public setRowQuery(query: SheetRowQueryStateView): void {
    this.rowQuerySignal[1](query);
    this.rowQueryErrorCodeSignal[1](null);
  }

  public setRowQueryError(errorCode: string): void {
    this.rowQueryErrorCodeSignal[1](errorCode);
  }

  public clearRowQuery(): void {
    this.rowQuerySignal[1](null);
    this.rowQueryErrorCodeSignal[1](null);
  }

  public beginChartDataLoad(chartId: string): void {
    this.selectedChartIdSignal[1](chartId);
    this.chartDataSignal[1](null);
    this.chartErrorCodeSignal[1](null);
  }

  public setChartData(chartId: string, data: SheetChartDataView): void {
    this.selectedChartIdSignal[1](chartId);
    this.chartDataSignal[1](data);
    this.chartErrorCodeSignal[1](null);
  }

  public setChartError(chartId: string | null, errorCode: string): void {
    this.selectedChartIdSignal[1](chartId);
    this.chartDataSignal[1](null);
    this.chartErrorCodeSignal[1](errorCode);
  }

  public clearChartSelection(): void {
    this.selectedChartIdSignal[1](null);
    this.chartDataSignal[1](null);
    this.chartErrorCodeSignal[1](null);
  }

  public setLoading(): void {
    this.statusSignal[1]("loading");
    this.errorCodeSignal[1](null);
  }

  public setSelection(selection: SheetSelectionView | null): void {
    this.selectionSignal[1](selection);
  }

  public setSelectionRange(range: SheetSelectionRangeView): void {
    this.selectionRangeSignal[1](range);
    this.rangeSummarySignal[1](null);
    this.rangeSummaryErrorCodeSignal[1](null);
  }

  public setRangeSummary(summary: SheetRangeSummaryView): void {
    this.rangeSummarySignal[1](summary);
    this.rangeSummaryErrorCodeSignal[1](null);
  }

  public setRangeSummaryError(errorCode: string): void {
    this.rangeSummarySignal[1](null);
    this.rangeSummaryErrorCodeSignal[1](errorCode);
  }

  public clearSelectionRange(): void {
    this.selectionRangeSignal[1](null);
    this.rangeSummarySignal[1](null);
    this.rangeSummaryErrorCodeSignal[1](null);
  }

  public setFreezeState(state: SheetFreezeStateView): void {
    this.freezeStateSignal[1](state);
  }

  public clearFreezeState(): void {
    this.freezeStateSignal[1]({ rows: 0, columns: 0 });
  }

  public setFilePath(path: string | null): void {
    this.filePathSignal[1](path);
  }

  public setRecoveryScan(scan: SheetRecoveryScanView | null): void {
    this.recoveryScanSignal[1](scan);
  }

  public setRecoveryError(error: string | null): void {
    this.recoveryErrorSignal[1](error);
  }

  public setRecoveryBusy(busy: boolean): void {
    this.recoveryBusySignal[1](busy);
  }

  public setAutosaveReceipt(receipt: SheetAutosaveReceiptView | null): void {
    this.autosaveReceiptSignal[1](receipt);
  }

  public setAutosaveError(error: string | null): void {
    this.autosaveErrorSignal[1](error);
  }

  public setCloseError(code: string | null): void {
    this.closeErrorSignal[1](code);
  }

  public setPendingDraft(pending: boolean): void {
    this.pendingDraftSignal[1](pending);
  }

  public setHistory(history: SheetHistoryAvailabilityView): void {
    this.historySignal[1](history);
  }

  public markDirty(): void {
    this.dirtySignal[1](true);
  }

  public markClean(): void {
    this.dirtySignal[1](false);
    this.setAutosaveReceipt(null);
    this.setAutosaveError(null);
  }

  public setActiveWorksheet(id: string): boolean {
    if (!this.document()?.worksheets.some((sheet) => sheet.id === id)) {
      return false;
    }
    this.worksheetIdSignal[1](id);
    return true;
  }

  public setDocument(document: SheetDocumentView): void {
    if (this.document()?.id !== document.id) {
      this.setHistory({ canUndo: false, canRedo: false });
      this.worksheetIdSignal[1](document.worksheets[0]?.id ?? null);
    }
    this.documentSignal[1](document);
    this.statusSignal[1]("ready");
    this.errorCodeSignal[1](null);
  }

  public setSelectionEvaluationError(errorCode: string): void {
    const selection = this.selection();
    if (selection === null) {
      return;
    }
    this.selectionSignal[1]({
      ...selection,
      evaluatedValue: null,
      evaluationErrorCode: errorCode,
    });
  }

  private conditionalFormatKey(row: number, column: number): string {
    return `${row}:${column}`;
  }

  private formatKey(worksheetId: string, reference: string): string {
    return `${worksheetId}:${reference}`;
  }

  public setError(errorCode: string): void {
    this.statusSignal[1]("error");
    this.errorCodeSignal[1](errorCode);
  }
}
