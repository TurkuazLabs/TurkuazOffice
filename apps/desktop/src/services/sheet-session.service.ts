// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/services/sheet-session.service.ts
// # 📌 Amac: Desktop Sheet oturum ve cell edit is akisini koordine eder
// # 📌 Modul - FileType: Service - TypeScript
// Version: 0.11.0
// Sheet close guard revision: 0.11.2 (shared chart milestone unchanged)
// Aciklama: Dirty-state korumali create, cell edit/format, chart, function draft, table object, conditional formatting, range summary, freeze-pane ve filter-sort akislarini koordine eder
// Bagimli Oldugu Katman: Service -> Repo -> Tool -> Language

import { sheetPrintPageSettings, SHEET_PRINT_DEFAULT_ORIENTATION, type SheetPrintOrientation } from "../config/sheet-print";
import type { PrintTool } from "../tools/print.tool";
import { SheetPrintLayoutError, SheetPrintLayoutService } from "./sheet-print-layout.service";
import { sheetErrorMessage } from "../language/sheet-error-message";
import { ERROR_CODES } from "../config/error-codes";
import { SHEET_AUTOSAVE_INTERVAL_MS } from "../config/runtime-config";
import { SHEET_CHART_REQUIRED_COLUMN_COUNT, type SheetChartType } from "../config/sheet-charts";
import type { SheetFunctionId } from "../config/sheet-functions";
import {
  SHEET_BOOLEAN_FALSE,
  SHEET_BOOLEAN_TRUE,
  SHEET_FORMULA_PREFIX,
  SHEET_GRID_COLUMN_COUNT,
  SHEET_GRID_ROW_COUNT,
  SHEET_NUMBER_PATTERN,
} from "../config/sheet";
import type { LanguageService } from "../language/language-service";
import type { SheetSessionRepository } from "../repositories/sheet-session.repository";
import type { NativeFileDialogTool } from "../tools/native-file-dialog.tool";
import type { SheetFormulaHelperTool } from "../tools/sheet-formula-helper.tool";
import { findSheetMatches, type SheetFindMatch } from "../tools/sheet-find.tool";
import type { TauriSheetTool } from "../tools/tauri-sheet.tool";
import type {
  SheetCellFormatView,
  SheetCellValueView,
  SheetConditionalFormatConditionView,
  SheetConditionalFormatModeView,
  SheetConditionalFormatStyleView,
  SheetDesktopErrorView,
  SheetDocumentView,
  SheetFilterConditionView,
  SheetFilterModeView,
  SheetHorizontalAlignmentView,
  SheetRangeView,
  SheetRowQueryRequestView,
  SheetSelectionView,
  SheetSortDirectionView,
  SheetTableView,
} from "../views/sheet-types";

export class SheetSessionService {
  private printGeneration = 0;
  private mutationQueue: Promise<void> = Promise.resolve();
  private pendingOperations = 0;
  private operationGeneration = 0;
  private closeConfirmationPending = false;
  private closeApproval: {
    readonly generation: number;
    readonly document: SheetDocumentView | null;
    readonly draft: boolean;
    readonly dirty: boolean;
  } | null = null;
  private rowQueryGeneration = 0;
  private rangeSummaryGeneration = 0;
  private conditionalFormatGeneration = 0;
  private chartDataGeneration = 0;
  private worksheetGeneration = 0;
  private selectionGeneration = 0;
  private autosavePending = false;
  private autosaveTimer: ReturnType<typeof globalThis.setInterval> | null = null;

  public constructor(
    private readonly repository: SheetSessionRepository,
    private readonly sheetTool: TauriSheetTool,
    private readonly formulaHelperTool: SheetFormulaHelperTool,
    private readonly fileDialogTool: Pick<NativeFileDialogTool, "confirmDiscard"> & Partial<Pick<NativeFileDialogTool, "openTko" | "saveTko">>,
    private readonly language: LanguageService,
    private readonly printTool?: Pick<PrintTool, "print">,
  ) {}

  public async openPrintPreview(orientation: SheetPrintOrientation = SHEET_PRINT_DEFAULT_ORIENTATION): Promise<boolean> {
    if (this.repository.printBusy()) return false;
    const document = this.repository.document();
    const worksheet = this.repository.activeWorksheet();
    if (document === null || worksheet === undefined || this.pendingOperations > 0 ||
        this.repository.pendingDraft() || this.repository.recoveryBusy() || this.closeConfirmationPending) {
      this.repository.setPrintError("busy");
      return false;
    }
    this.repository.setPrintError(null);
    this.repository.setPrintPreview(null);
    this.repository.setPrintBusy(true);
    const generation = ++this.printGeneration;
    const isCurrent = () => generation === this.printGeneration &&
      this.repository.document()?.id === document.id &&
      this.repository.document()?.revision === document.revision &&
      this.repository.activeWorksheet()?.id === worksheet.id &&
      !this.repository.pendingDraft() && this.pendingOperations === 0;
    try {
      const snapshot = await new SheetPrintLayoutService(this.sheetTool).layout(
        document, worksheet.id, this.repository.selectionRange(), isCurrent,
        code => sheetErrorMessage(this.language, code), orientation,
      );
      if (!isCurrent()) throw new SheetPrintLayoutError("stale");
      this.repository.setPrintPreview(snapshot);
      return true;
    } catch (error) {
      if (generation === this.printGeneration) this.repository.setPrintError(
        error instanceof SheetPrintLayoutError ? error.reason : "read",
      );
      return false;
    } finally {
      if (generation === this.printGeneration) this.repository.setPrintBusy(false);
    }
  }

  public closePrintPreview(): void {
    this.printGeneration++;
    this.repository.setPrintBusy(false);
    this.repository.setPrintPreview(null);
    this.repository.setPrintError(null);
  }

  public printDocument(): boolean {
    const preview = this.repository.printPreview();
    if (!preview || this.repository.printBusy() || this.repository.pendingDraft() || this.pendingOperations > 0 ||
        this.repository.document()?.id !== preview.documentId || this.repository.document()?.revision !== preview.revision ||
        this.repository.activeWorksheet()?.id !== preview.worksheetId) {
      this.repository.setPrintError("stale");
      return false;
    }
    this.repository.setPrintError(null);
    try {
      if (!this.printTool) throw new Error("PrintTool missing");
      this.printTool.print(sheetPrintPageSettings(preview.orientation));
      return true;
    } catch {
      this.repository.setPrintError("unavailable");
      return false;
    }
  }

  public async initializeSession(): Promise<void> {
    if (this.repository.document() !== null) {
      await this.refreshHistory();
      return;
    }
    // Inspect crash snapshots before allocating a new document ID.
    await this.scanRecovery();
    if ((this.repository.recoveryScan()?.candidates.length ?? 0) === 0) {
      await this.createDocument();
    }
  }

  public async canCloseApplication(holdForSuite = false): Promise<boolean> {
    // Reject repeated close requests and in-flight native writes.
    if (this.closeConfirmationPending) {
      return false;
    }
    this.closeConfirmationPending = true;
    this.repository.setCloseError(null);
    let approved = false;
    try {
      if (this.pendingOperations > 0 || this.repository.recoveryBusy()) {
        this.repository.setCloseError(ERROR_CODES.sheetCloseBusy);
        return false;
      }
      this.closeApproval = {
        generation: this.operationGeneration,
        document: this.repository.document(),
        draft: this.repository.pendingDraft(),
        dirty: this.repository.dirty(),
      };
      if (this.closeApproval.dirty || this.closeApproval.draft) {
        const confirmed = await this.fileDialogTool.confirmDiscard(
          this.language.text("sheetCloseUnsavedMessage"),
          this.language.text("unsavedChangesTitle"),
        );
        if (!confirmed) {
          return false;
        }
      }
      approved = this.validateWindowClose();
      return approved;
    } catch (error: unknown) {
      this.repository.setCloseError(this.errorCode(error));
      return false;
    } finally {
      if (!approved || !holdForSuite) {
        this.cancelWindowClose();
      }
    }
  }

  // The suite checks again after Writer's asynchronous close decision.
  // Keep autosave/navigation paused while the approval is held.
  public validateWindowClose(): boolean {
    const approval = this.closeApproval;
    const unchanged = this.closeConfirmationPending && approval !== null &&
      this.pendingOperations === 0 && !this.repository.recoveryBusy() &&
      approval.generation === this.operationGeneration &&
      approval.document === this.repository.document() &&
      approval.draft === this.repository.pendingDraft() &&
      approval.dirty === this.repository.dirty();
    if (!unchanged) {
      this.repository.setCloseError(ERROR_CODES.sheetCloseBusy);
    }
    return unchanged;
  }

  public cancelWindowClose(): void {
    this.closeApproval = null;
    this.closeConfirmationPending = false;
  }

  public canLeaveSheetView(): boolean {
    this.repository.setCloseError(null);
    if (this.closeConfirmationPending || this.pendingOperations > 0 ||
        this.repository.pendingDraft() || this.repository.recoveryBusy()) {
      this.repository.setCloseError(ERROR_CODES.sheetCloseBusy);
      return false;
    }
    return true;
  }

  public startAutosave(): () => void {
    if (this.autosaveTimer !== null) {
      return () => undefined;
    }
    const timer = globalThis.setInterval(() => void this.autosaveTick(), SHEET_AUTOSAVE_INTERVAL_MS);
    this.autosaveTimer = timer;
    return () => {
      if (this.autosaveTimer === timer) {
        globalThis.clearInterval(timer);
        this.autosaveTimer = null;
      }
    };
  }

  public autosaveTick(): Promise<void> {
    const id = this.repository.document()?.id;
    if (id === undefined || !this.repository.dirty() || this.autosavePending || this.closeConfirmationPending) {
      return Promise.resolve();
    }
    this.autosavePending = true;
    return this.enqueue(async () => {
      try {
        const document = this.repository.document();
        if (document === null || document.id !== id || !this.repository.dirty()) {
          return;
        }
        const receipt = await this.sheetTool.autosaveDocument(id, document.revision);
        if (receipt !== null) {
          this.repository.setAutosaveReceipt(receipt);
        }
        this.repository.setAutosaveError(
          receipt !== null && !receipt.previousSnapshotCleared
            ? ERROR_CODES.sheetRecoveryCleanupRequired : null,
        );
      } catch (error: unknown) {
        this.repository.setAutosaveError(this.errorCode(error));
      } finally {
        this.autosavePending = false;
      }
    });
  }

  public scanRecovery(): Promise<void> {
    return this.enqueue(async () => {
      this.repository.setRecoveryBusy(true);
      this.repository.setRecoveryError(null);
      try {
        this.repository.setRecoveryScan(await this.sheetTool.scanRecovery());
      } catch (error: unknown) {
        this.repository.setRecoveryScan(null);
        this.repository.setRecoveryError(this.errorCode(error));
      } finally {
        this.repository.setRecoveryBusy(false);
      }
    });
  }

  public restoreRecovery(snapshotId: string): Promise<boolean> {
    return this.enqueue(async () => {
      const candidate = this.repository.recoveryScan()?.candidates.find(
        (item) => item.snapshotId === snapshotId,
      );
      if (candidate === undefined) {
        return false;
      }
      this.repository.setRecoveryBusy(true);
      this.repository.setRecoveryError(null);
      try {
        if (!(await this.confirmDiscardIfNeeded())) {
          return false;
        }
        const previous = this.repository.document();
        // Duplicate canonical identities are rejected by the native engine.
        const restored = await this.sheetTool.restoreRecovery(snapshotId, candidate.recoveryRevision);
        await this.replaceDocument(previous, restored, null);
        this.repository.markDirty();
        return true;
      } catch (error: unknown) {
        this.repository.setRecoveryError(this.errorCode(error));
        return false;
      } finally {
        this.repository.setRecoveryBusy(false);
      }
    });
  }

  public createDocument(): Promise<boolean> {
    return this.enqueue(async () => {
      try {
        if (!(await this.confirmDiscardIfNeeded())) {
          return false;
        }
        this.repository.setLoading();
        const previous = this.repository.document();
        const document = await this.sheetTool.createDocument();
        await this.replaceDocument(previous, document, null);
        return true;
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
        return false;
      }
    });
  }

  public openDocument(): Promise<boolean> {
    return this.enqueue(async () => {
      try {
        const path = await this.fileDialogTool.openTko?.(this.language.text("tkoFileFilter"));
        if (!path || !(await this.confirmDiscardIfNeeded())) {
          return false;
        }
        const previous = this.repository.document();
        this.repository.setLoading();
        const opened = await this.sheetTool.openDocument(path);
        await this.replaceDocument(previous, opened.document, opened.path);
        return true;
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
        return false;
      }
    });
  }

  public saveDocument(saveAs = false): Promise<boolean> {
    return this.enqueue(async () => {
      const document = this.repository.document();
      if (document === null) {
        return false;
      }
      try {
        const path = saveAs || this.repository.filePath() === null
          ? await this.fileDialogTool.saveTko?.(this.language.text("tkoFileFilter"))
          : this.repository.filePath();
        if (!path) {
          return false;
        }
        this.repository.setLoading();
        const receipt = saveAs
          ? await this.sheetTool.saveDocumentAs(document.id, document.revision, path)
          : await this.sheetTool.saveDocument(document.id, document.revision, path);
        this.repository.setFilePath(receipt.path);
        this.repository.setDocument(document);
        if (receipt.revision === document.revision) {
          this.repository.markClean();
        }
        if (!receipt.lockOwned || !receipt.previousLockReleased || !receipt.recoveryCleared) {
          this.repository.setError(ERROR_CODES.sheetSaveCleanupWarning);
        }
        return true;
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
        return false;
      }
    });
  }

  private async replaceDocument(
    previous: SheetDocumentView | null,
    document: SheetDocumentView,
    path: string | null,
  ): Promise<void> {
    // Stage the next document before closing the previous one. Failure leaves the old view intact.
    if (previous !== null && previous.id !== document.id) {
      try {
        const discard = this.repository.dirty() ||
          (this.repository.filePath() === null && previous.revision === 0);
        await this.sheetTool.closeDocument(previous.id, previous.revision, discard);
      } catch (error: unknown) {
        await this.sheetTool.closeDocument(document.id, document.revision, path === null);
        throw error;
      }
    }
    this.resetWorksheetState();
    this.repository.setDocument(document);
    this.repository.setFilePath(path);
    this.repository.markClean();
    await this.refreshHistory();
  }

  private resetWorksheetState(): void {
    this.worksheetGeneration += 1;
    this.selectionGeneration += 1;
    this.invalidateRowQueryRequests();
    this.repository.setSelection(null);
    this.invalidateRangeSummaryRequests();
    this.repository.clearSelectionRange();
    this.repository.clearFreezeState();
    this.invalidateConditionalFormatRequests();
    this.repository.clearConditionalFormats();
    this.invalidateChartDataRequests();
    this.repository.clearChartSelection();
    this.repository.clearCellFormats();
    this.repository.clearRowQuery();
  }

  public selectWorksheet(id: string): Promise<boolean> {
    const documentId = this.repository.document()?.id;
    return this.enqueue(async () => {
      if (this.repository.document()?.id !== documentId || documentId === undefined) {
        return false;
      }
      if (this.repository.activeWorksheet()?.id === id) {
        return true;
      }
      if (!this.repository.document()?.worksheets.some((sheet) => sheet.id === id)) {
        return false;
      }
      this.resetWorksheetState();
      this.repository.setActiveWorksheet(id);
      await this.refreshConditionalFormatMatches();
      return true;
    });
  }

  private enqueueWorksheet(operation: () => Promise<void>): Promise<void> {
    const generation = this.worksheetGeneration;
    return this.enqueue(async () => {
      if (generation === this.worksheetGeneration) {
        try {
          await operation();
        } finally {
          await this.refreshHistory();
        }
      }
    });
  }

  private async refreshHistory(): Promise<void> {
    const document = this.repository.document();
    if (document === null) {
      this.repository.setHistory({ canUndo: false, canRedo: false });
      return;
    }
    try {
      const history = await this.sheetTool.historyAvailability(document.id);
      const current = this.repository.document();
      if (current?.id === document.id && current.revision === document.revision) {
        this.repository.setHistory(history);
      }
    } catch {
      if (this.repository.document() === document) {
        this.repository.setHistory({ canUndo: false, canRedo: false });
      }
    }
  }

  public undo(): Promise<boolean> {
    return this.stepHistory(false);
  }

  public redo(): Promise<boolean> {
    return this.stepHistory(true);
  }

  private stepHistory(redo: boolean): Promise<boolean> {
    const documentId = this.repository.document()?.id;
    return this.enqueue(async () => {
      const document = this.repository.document();
      if (document === null || document.id !== documentId) {
        return false;
      }
      const history = this.repository.history();
      if (!(redo ? history.canRedo : history.canUndo)) {
        return false;
      }
      this.repository.setLoading();
      try {
        const updated = redo
          ? await this.sheetTool.redo(document.id, document.revision)
          : await this.sheetTool.undo(document.id, document.revision);
        this.resetWorksheetState();
        this.repository.setDocument(updated);
        this.repository.markDirty();
        await this.refreshConditionalFormatMatches();
        return true;
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
        return false;
      } finally {
        await this.refreshHistory();
      }
    });
  }

  public findMatches(
    query: string,
    locale: string,
    visibleRows: readonly number[],
  ): readonly SheetFindMatch[] {
    const document = this.repository.document();
    return document === null ? [] : findSheetMatches(document, query, locale, visibleRows, this.repository.activeWorksheet()?.id);
  }

  public async selectCell(reference: string, row: number, column: number): Promise<void> {
    this.selectionGeneration += 1;
    this.invalidateRangeSummaryRequests();
    this.repository.clearSelectionRange();
    const worksheet = this.repository.activeWorksheet();
    if (worksheet === undefined) {
      this.repository.setError(ERROR_CODES.sheetWorksheetNotFound);
      return;
    }

    const rawCell = worksheet.cells.find(
      (cell) => cell.row === row && cell.column === column,
    );
    this.repository.setSelection({
      reference,
      row,
      column,
      rawValue: rawCell === undefined ? "" : this.valueText(rawCell.value),
      evaluatedValue: null,
      evaluationErrorCode: null,
      format: null,
    });
    await Promise.all([
      this.refreshSelectionEvaluation(),
      this.refreshSelectionFormat(),
    ]);
  }

  public async extendSelection(row: number, column: number): Promise<void> {
    const anchor = this.repository.selection();
    const document = this.repository.document();
    const worksheet = this.repository.activeWorksheet();
    if (anchor === null || document === null || worksheet === undefined) {
      return;
    }

    const range = {
      startRow: Math.min(anchor.row, row),
      endRow: Math.max(anchor.row, row),
      startColumn: Math.min(anchor.column, column),
      endColumn: Math.max(anchor.column, column),
    };
    const generation = this.nextRangeSummaryGeneration();
    const documentId = document.id;
    this.repository.setSelectionRange(range);

    try {
      const summary = await this.sheetTool.getRangeSummary({
        documentId,
        worksheetId: worksheet.id,
        range,
      });
      if (
        generation !== this.rangeSummaryGeneration ||
        this.repository.document()?.id !== documentId
      ) {
        return;
      }
      this.repository.setRangeSummary(summary);
    } catch (error: unknown) {
      if (
        generation === this.rangeSummaryGeneration &&
        this.repository.document()?.id === documentId
      ) {
        this.repository.setRangeSummaryError(this.errorCode(error));
      }
    }
  }

  public createTableFromSelection(): Promise<void> {
    return this.enqueueWorksheet(async () => {
      const range = this.repository.selectionRange();
      const document = this.requireDocument();
      const worksheet = this.repository.activeWorksheet();
      if (range === null || worksheet === undefined) {
        return;
      }

      this.repository.setLoading();
      try {
        const updated = await this.sheetTool.createTable({
          documentId: document.id,
          worksheetId: worksheet.id,
          range,
        });
        this.repository.setDocument(updated);
        this.repository.markDirty();
        this.clearRowQuery();
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public removeTableAtSelection(): Promise<void> {
    return this.enqueueWorksheet(async () => {
      const selection = this.repository.selection();
      const document = this.requireDocument();
      const table =
        selection === null
          ? null
          : this.tableAtCell(document.tables, selection.row, selection.column);
      if (table === null) {
        return;
      }

      this.repository.setLoading();
      try {
        const updated = await this.sheetTool.removeTable({
          documentId: document.id,
          tableId: table.id,
        });
        this.repository.setDocument(updated);
        this.repository.markDirty();
        this.clearRowQuery();
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public applyConditionalFormat(
    mode: SheetConditionalFormatModeView,
    rawValue: string,
    style: SheetConditionalFormatStyleView,
  ): Promise<void> {
    return this.enqueueWorksheet(async () => {
      const selection = this.repository.selection();
      const document = this.requireDocument();
      const worksheet = this.repository.activeWorksheet();
      if (selection === null || worksheet === undefined) {
        return;
      }

      let condition: SheetConditionalFormatConditionView;
      if (mode === "textContains") {
        const value = rawValue.trim();
        if (value.length === 0) {
          this.repository.setConditionalFormatError(ERROR_CODES.sheetInvalidConditionalFormat);
          return;
        }
        condition = { kind: "textContains", value };
      } else {
        const normalized = rawValue.trim();
        if (normalized.length === 0 || !SHEET_NUMBER_PATTERN.test(normalized)) {
          this.repository.setConditionalFormatError(ERROR_CODES.sheetInvalidConditionalFormat);
          return;
        }
        const value = Number(normalized);
        if (!Number.isFinite(value)) {
          this.repository.setConditionalFormatError(ERROR_CODES.sheetInvalidConditionalFormat);
          return;
        }
        condition = { kind: mode, value };
      }

      const range = this.repository.selectionRange() ?? {
        startRow: selection.row,
        endRow: selection.row,
        startColumn: selection.column,
        endColumn: selection.column,
      };

      this.repository.setLoading();
      try {
        const updated = await this.sheetTool.createConditionalFormat({
          documentId: document.id,
          worksheetId: worksheet.id,
          range,
          condition,
          style,
        });
        this.repository.setDocument(updated);
        this.repository.markDirty();
        await this.refreshConditionalFormatMatches();
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public removeConditionalFormatAtSelection(): Promise<void> {
    return this.enqueueWorksheet(async () => {
      const selection = this.repository.selection();
      const document = this.requireDocument();
      const worksheet = this.repository.activeWorksheet();
      if (selection === null || worksheet === undefined) {
        return;
      }

      const rule = document.conditionalFormats
        .filter(
          (item) =>
            item.worksheetId === worksheet.id &&
            selection.row >= item.startRow &&
            selection.row <= item.endRow &&
            selection.column >= item.startColumn &&
            selection.column <= item.endColumn,
        )
        .sort((left, right) => left.priority - right.priority)[0];
      if (rule === undefined) {
        return;
      }

      this.repository.setLoading();
      try {
        const updated = await this.sheetTool.removeConditionalFormat({
          documentId: document.id,
          ruleId: rule.id,
        });
        this.repository.setDocument(updated);
        this.repository.markDirty();
        await this.refreshConditionalFormatMatches();
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public createChartFromSelection(chartType: SheetChartType, title: string): Promise<void> {
    const chartSelectionGeneration = this.chartDataGeneration;
    return this.enqueueWorksheet(async () => {
      const range = this.repository.selectionRange();
      const document = this.requireDocument();
      const worksheet = this.repository.activeWorksheet();
      const normalizedTitle = title.trim();

      if (
        range === null ||
        worksheet === undefined ||
        range.endColumn - range.startColumn + 1 !== SHEET_CHART_REQUIRED_COLUMN_COUNT
      ) {
        if (chartSelectionGeneration === this.chartDataGeneration) {
          this.repository.setChartError(null, ERROR_CODES.sheetInvalidChartRange);
        }
        return;
      }
      if (normalizedTitle.length === 0) {
        if (chartSelectionGeneration === this.chartDataGeneration) {
          this.repository.setChartError(null, ERROR_CODES.sheetInvalidChartTitle);
        }
        return;
      }

      const existingChartIds = new Set(document.charts.map((chart) => chart.id));
      this.repository.setLoading();
      try {
        const updated = await this.sheetTool.createChart({
          documentId: document.id,
          worksheetId: worksheet.id,
          chartType,
          title: normalizedTitle,
          startRow: range.startRow,
          endRow: range.endRow,
          categoryColumn: range.startColumn,
          valueColumn: range.startColumn + 1,
        });
        this.repository.setDocument(updated);
        this.repository.markDirty();

        const createdChart = updated.charts.find((chart) => !existingChartIds.has(chart.id));
        if (createdChart === undefined) {
          if (chartSelectionGeneration === this.chartDataGeneration) {
            this.repository.setChartError(null, ERROR_CODES.unknown);
          }
          return;
        }
        if (chartSelectionGeneration === this.chartDataGeneration) {
          await this.selectChart(createdChart.id);
        }
      } catch (error: unknown) {
        this.repository.setDocument(document);
        if (chartSelectionGeneration === this.chartDataGeneration) {
          this.repository.setChartError(null, this.errorCode(error));
        }
      }
    });
  }

  public removeChart(chartId: string): Promise<void> {
    return this.enqueueWorksheet(async () => {
      const document = this.requireDocument();
      if (!document.charts.some((chart) => chart.id === chartId && chart.worksheetId === this.repository.activeWorksheet()?.id)) {
        this.repository.setChartError(chartId, ERROR_CODES.sheetChartNotFound);
        return;
      }

      this.repository.setLoading();
      try {
        const updated = await this.sheetTool.removeChart({
          documentId: document.id,
          chartId,
        });
        this.repository.setDocument(updated);
        this.repository.markDirty();
        if (this.repository.selectedChartId() === chartId) {
          this.invalidateChartDataRequests();
          this.repository.clearChartSelection();
        }
      } catch (error: unknown) {
        this.repository.setDocument(document);
        this.repository.setChartError(chartId, this.errorCode(error));
      }
    });
  }

  public async selectChart(chartId: string): Promise<void> {
    const document = this.repository.document();
    const chart = document?.charts.find((item) => item.id === chartId && item.worksheetId === this.repository.activeWorksheet()?.id);
    if (document === null || chart === undefined) {
      this.repository.setChartError(chartId, ERROR_CODES.sheetChartNotFound);
      return;
    }

    const generation = this.nextChartDataGeneration();
    const documentId = document.id;
    this.repository.beginChartDataLoad(chartId);
    try {
      const data = await this.sheetTool.getChartData({ documentId, chartId });
      if (
        generation !== this.chartDataGeneration ||
        this.repository.document()?.id !== documentId
      ) {
        return;
      }
      this.repository.setChartData(chartId, data);
    } catch (error: unknown) {
      if (
        generation === this.chartDataGeneration &&
        this.repository.document()?.id === documentId
      ) {
        this.repository.setChartError(chartId, this.errorCode(error));
      }
    }
  }

  public freezeAtSelection(): void {
    const selection = this.repository.selection();
    if (selection === null) {
      return;
    }

    const visibleRowIndex = this.visibleRowIndex(selection.row);
    this.repository.setFreezeState({
      rows: Math.max(0, visibleRowIndex),
      columns: Math.max(0, selection.column),
    });
  }

  public freezeTopRow(): void {
    this.repository.setFreezeState({ rows: 1, columns: 0 });
  }

  public freezeFirstColumn(): void {
    this.repository.setFreezeState({ rows: 0, columns: 1 });
  }

  public unfreezePanes(): void {
    this.repository.clearFreezeState();
  }

  public toggleBold(): Promise<void> {
    return this.updateSelectedFormat((format) => ({ ...format, bold: !format.bold }));
  }

  public toggleItalic(): Promise<void> {
    return this.updateSelectedFormat((format) => ({ ...format, italic: !format.italic }));
  }

  public toggleUnderline(): Promise<void> {
    return this.updateSelectedFormat((format) => ({ ...format, underline: !format.underline }));
  }

  public setHorizontalAlignment(alignment: SheetHorizontalAlignmentView): Promise<void> {
    return this.updateSelectedFormat((format) => ({
      ...format,
      horizontalAlignment: alignment,
    }));
  }

  public setDecimalPlaces(decimalPlaces: number | null): Promise<void> {
    return this.updateSelectedFormat((format) => ({
      ...format,
      decimalPlaces,
    }));
  }

  public async applyRowQuery(
    filterMode: SheetFilterModeView,
    filterValue: string,
    sortDirection: SheetSortDirectionView,
  ): Promise<void> {
    const generation = this.nextRowQueryGeneration();
    const selection = this.repository.selection();
    if (selection === null) {
      return;
    }
    if (filterMode === "none" && sortDirection === "none") {
      this.repository.clearRowQuery();
      return;
    }
    await this.runRowQuery(
      selection.column,
      filterMode,
      filterValue,
      sortDirection,
      this.queryRangeForSelection(selection),
      generation,
    );
  }

  public clearRowQuery(): void {
    this.invalidateRowQueryRequests();
    this.repository.clearRowQuery();
  }

  public functionFormulaDraft(functionId: SheetFunctionId): string | null {
    if (this.repository.selection() === null) {
      return null;
    }
    const draft = this.formulaHelperTool.draft(functionId);
    return draft.length === 0 ? null : draft;
  }

  public commitCell(reference: string, rawValue: string): Promise<void> {
    const expectedDocumentId = this.repository.document()?.id;
    if (expectedDocumentId === undefined) {
      return Promise.resolve();
    }

    return this.enqueueWorksheet(async () => {
      const document = this.requireDocument();
      if (document.id !== expectedDocumentId) {
        return;
      }
      const worksheet = this.repository.activeWorksheet();
      if (worksheet === undefined) {
        this.repository.setError(ERROR_CODES.sheetWorksheetNotFound);
        return;
      }

      const input = {
        documentId: document.id,
        worksheetId: worksheet.id,
        reference,
      };
      const normalized = rawValue.trim();

      this.repository.setLoading();
      try {
        let updated: SheetDocumentView;
        if (normalized.length === 0) {
          updated = await this.sheetTool.clearCell(input);
        } else if (normalized.startsWith(SHEET_FORMULA_PREFIX)) {
          updated = await this.sheetTool.setFormula(input, normalized);
        } else if (normalized.toLowerCase() === SHEET_BOOLEAN_TRUE) {
          updated = await this.sheetTool.setBoolean(input, true);
        } else if (normalized.toLowerCase() === SHEET_BOOLEAN_FALSE) {
          updated = await this.sheetTool.setBoolean(input, false);
        } else if (SHEET_NUMBER_PATTERN.test(normalized)) {
          updated = await this.sheetTool.setNumber(input, Number(normalized));
        } else {
          updated = await this.sheetTool.setText(input, rawValue);
        }
        this.repository.setDocument(updated);
        this.repository.markDirty();
        const selection = this.repository.selection();
        if (selection !== null) {
          await this.selectCell(selection.reference, selection.row, selection.column);
        }
        await Promise.all([
          this.refreshRowQuery(),
          this.refreshConditionalFormatMatches(),
          this.refreshSelectedChartData(),
        ]);
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  private async runRowQuery(
    column: number,
    filterMode: SheetFilterModeView,
    filterValue: string,
    sortDirection: SheetSortDirectionView,
    range: SheetRangeView,
    generation: number,
  ): Promise<void> {
    const document = this.requireDocument();
    const documentId = document.id;
    const worksheet = this.repository.activeWorksheet();
    if (worksheet === undefined) {
      this.repository.setError(ERROR_CODES.sheetWorksheetNotFound);
      return;
    }

    let condition: SheetFilterConditionView | null = null;
    switch (filterMode) {
      case "none":
        break;
      case "nonEmpty":
        condition = { kind: "nonEmpty" };
        break;
      case "textContains":
        condition = { kind: "textContains", value: filterValue };
        break;
      case "numberGreaterThan":
      case "numberLessThan": {
        const normalized = filterValue.trim();
        if (normalized.length === 0 || !SHEET_NUMBER_PATTERN.test(normalized)) {
          this.repository.setRowQueryError(ERROR_CODES.sheetInvalidFilter);
          return;
        }
        const value = Number(normalized);
        if (!Number.isFinite(value)) {
          this.repository.setRowQueryError(ERROR_CODES.sheetInvalidFilter);
          return;
        }
        condition =
          filterMode === "numberGreaterThan"
            ? { kind: "numberGreaterThan", value }
            : { kind: "numberLessThan", value };
        break;
      }
      case "booleanTrue":
        condition = { kind: "booleanEquals", value: true };
        break;
      case "booleanFalse":
        condition = { kind: "booleanEquals", value: false };
        break;
    }

    const request: SheetRowQueryRequestView = {
      documentId: document.id,
      worksheetId: worksheet.id,
      range,
      filter: condition === null ? null : { column, condition },
      sort:
        sortDirection === "none"
          ? null
          : {
              column,
              direction: sortDirection,
            },
    };

    try {
      const result = await this.sheetTool.queryRows(request);
      if (!this.isCurrentRowQueryRequest(generation, documentId)) {
        return;
      }
      this.repository.setRowQuery({
        column,
        range,
        filterMode,
        filterValue,
        sortDirection,
        rows: result.rows,
      });
    } catch (error: unknown) {
      if (this.isCurrentRowQueryRequest(generation, documentId)) {
        this.repository.setRowQueryError(this.errorCode(error));
      }
    }
  }

  private async refreshConditionalFormatMatches(): Promise<void> {
    const generation = this.nextConditionalFormatGeneration();
    const document = this.repository.document();
    const worksheet = this.repository.activeWorksheet();
    if (document === null || worksheet === undefined) {
      this.repository.clearConditionalFormats();
      return;
    }
    const documentId = document.id;

    try {
      const matches = await this.sheetTool.getConditionalFormatMatches({
        documentId,
        worksheetId: worksheet.id,
        range: {
          startRow: 0,
          endRow: SHEET_GRID_ROW_COUNT - 1,
          startColumn: 0,
          endColumn: SHEET_GRID_COLUMN_COUNT - 1,
        },
      });
      if (
        generation !== this.conditionalFormatGeneration ||
        this.repository.document()?.id !== documentId
      ) {
        return;
      }
      this.repository.setConditionalFormatMatches(matches);
    } catch (error: unknown) {
      if (
        generation === this.conditionalFormatGeneration &&
        this.repository.document()?.id === documentId
      ) {
        this.repository.setConditionalFormatError(this.errorCode(error));
      }
    }
  }

  private async refreshSelectedChartData(): Promise<void> {
    const chartId = this.repository.selectedChartId();
    if (chartId === null) {
      return;
    }
    const document = this.repository.document();
    if (document === null || !document.charts.some((chart) => chart.id === chartId)) {
      this.invalidateChartDataRequests();
      this.repository.clearChartSelection();
      return;
    }
    await this.selectChart(chartId);
  }

  private async refreshRowQuery(): Promise<void> {
    const query = this.repository.rowQuery();
    if (query === null) {
      return;
    }
    const generation = this.nextRowQueryGeneration();
    await this.runRowQuery(
      query.column,
      query.filterMode,
      query.filterValue,
      query.sortDirection,
      query.range,
      generation,
    );
  }

  private visibleRowIndex(row: number): number {
    const query = this.repository.rowQuery();
    if (query === null) {
      return row;
    }
    if (row < query.range.startRow) {
      return row;
    }
    if (row > query.range.endRow) {
      return (
        query.range.startRow +
        query.rows.length +
        row -
        query.range.endRow -
        1
      );
    }

    const queryIndex = query.rows.indexOf(row);
    return queryIndex < 0 ? query.range.startRow : query.range.startRow + queryIndex;
  }

  private queryRangeForSelection(selection: SheetSelectionView): SheetRangeView {
    const document = this.repository.document();
    const worksheet = this.repository.activeWorksheet();
    if (document !== null && worksheet !== undefined) {
      const table = document.tables.find(
        (item) =>
          item.worksheetId === worksheet.id &&
          selection.row === item.startRow &&
          selection.column >= item.startColumn &&
          selection.column <= item.endColumn,
      );
      if (table !== undefined) {
        return {
          startRow: table.startRow + 1,
          endRow: table.endRow,
          startColumn: table.startColumn,
          endColumn: table.endColumn,
        };
      }
    }

    return {
      startRow: 0,
      endRow: SHEET_GRID_ROW_COUNT - 1,
      startColumn: 0,
      endColumn: SHEET_GRID_COLUMN_COUNT - 1,
    };
  }

  private tableAtCell(
    tables: readonly SheetTableView[],
    row: number,
    column: number,
  ): SheetTableView | null {
    return (
      tables.find(
        (table) =>
          table.worksheetId === this.repository.activeWorksheet()?.id &&
          row >= table.startRow &&
          row <= table.endRow &&
          column >= table.startColumn &&
          column <= table.endColumn,
      ) ?? null
    );
  }

  private async refreshSelectionFormat(): Promise<void> {
    const selection = this.repository.selection();
    const document = this.repository.document();
    const worksheet = this.repository.activeWorksheet();
    if (selection === null || document === null || worksheet === undefined) {
      return;
    }

    const generation = this.selectionGeneration;
    const isCurrent = () => generation === this.selectionGeneration &&
      this.repository.document()?.id === document.id &&
      this.repository.activeWorksheet()?.id === worksheet.id &&
      this.repository.document()?.revision === document.revision;
    const input = {
      documentId: document.id,
      worksheetId: worksheet.id,
      reference: selection.reference,
    };
    try {
      const format = await this.sheetTool.getCellFormat(input);
      const current = this.repository.selection();
      if (!isCurrent() || current?.reference !== selection.reference) {
        return;
      }
      this.repository.setCellFormat(worksheet.id, selection.reference, format);
      this.repository.setSelection({
        ...current,
        format,
      });
    } catch (error: unknown) {
      if (isCurrent()) {
        this.repository.setError(this.errorCode(error));
      }
    }
  }

  private updateSelectedFormat(
    transform: (format: SheetCellFormatView) => SheetCellFormatView,
  ): Promise<void> {
    return this.enqueueWorksheet(async () => {
      const selection = this.repository.selection();
      const document = this.requireDocument();
      const worksheet = this.repository.activeWorksheet();
      if (selection === null || selection.format === null || worksheet === undefined) {
        return;
      }

      const input = {
        documentId: document.id,
        worksheetId: worksheet.id,
        reference: selection.reference,
      };
      const nextFormat = transform(selection.format);
      this.repository.setLoading();
      try {
        this.repository.setDocument(
          await this.sheetTool.setCellFormat(input, nextFormat),
        );
        this.repository.markDirty();
        this.repository.setCellFormat(worksheet.id, selection.reference, nextFormat);
        const current = this.repository.selection();
        if (current?.reference === selection.reference) {
          await this.selectCell(selection.reference, selection.row, selection.column);
        }
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  private async refreshSelectionEvaluation(): Promise<void> {
    const selection = this.repository.selection();
    const document = this.repository.document();
    const worksheet = this.repository.activeWorksheet();
    if (selection === null || document === null || worksheet === undefined) {
      return;
    }

    const generation = this.selectionGeneration;
    const isCurrent = () => generation === this.selectionGeneration &&
      this.repository.document()?.id === document.id &&
      this.repository.activeWorksheet()?.id === worksheet.id &&
      this.repository.document()?.revision === document.revision;
    const input = {
      documentId: document.id,
      worksheetId: worksheet.id,
      reference: selection.reference,
    };
    try {
      const evaluated = await this.sheetTool.getEvaluatedCell(input);
      const current = this.repository.selection();
      if (!isCurrent() || current?.reference !== selection.reference) {
        return;
      }
      this.repository.setSelection({
        ...current,
        evaluatedValue: evaluated?.value ?? null,
        evaluationErrorCode: null,
      });
    } catch (error: unknown) {
      if (isCurrent() && this.repository.selection()?.reference === selection.reference) {
        this.repository.setSelectionEvaluationError(this.errorCode(error));
      }
    }
  }

  private valueText(value: SheetCellValueView): string {
    switch (value.kind) {
      case "text":
      case "formula":
        return value.value;
      case "number":
      case "boolean":
        return String(value.value);
    }
  }

  private confirmDiscardIfNeeded(): Promise<boolean> {
    if (!this.repository.dirty()) {
      return Promise.resolve(true);
    }
    return this.fileDialogTool.confirmDiscard(
      this.language.text("unsavedChangesMessage"),
      this.language.text("unsavedChangesTitle"),
    );
  }

  private nextChartDataGeneration(): number {
    this.chartDataGeneration += 1;
    return this.chartDataGeneration;
  }

  private invalidateChartDataRequests(): void {
    this.nextChartDataGeneration();
  }

  private nextConditionalFormatGeneration(): number {
    this.conditionalFormatGeneration += 1;
    return this.conditionalFormatGeneration;
  }

  private invalidateConditionalFormatRequests(): void {
    this.nextConditionalFormatGeneration();
  }

  private nextRowQueryGeneration(): number {
    this.rowQueryGeneration += 1;
    return this.rowQueryGeneration;
  }

  private invalidateRowQueryRequests(): void {
    this.nextRowQueryGeneration();
  }

  private nextRangeSummaryGeneration(): number {
    this.rangeSummaryGeneration += 1;
    return this.rangeSummaryGeneration;
  }

  private invalidateRangeSummaryRequests(): void {
    this.nextRangeSummaryGeneration();
  }

  private isCurrentRowQueryRequest(generation: number, documentId: string): boolean {
    return (
      generation === this.rowQueryGeneration &&
      this.repository.document()?.id === documentId
    );
  }

  private enqueue<T>(operation: () => Promise<T>): Promise<T> {
    this.pendingOperations += 1;
    this.operationGeneration += 1;
    const next = this.mutationQueue.then(operation, operation).finally(() => {
      this.pendingOperations -= 1;
    });
    this.mutationQueue = next.then(
      () => undefined,
      () => undefined,
    );
    return next;
  }

  private requireDocument(): SheetDocumentView {
    const document = this.repository.document();
    if (document === null) {
      throw new Error(ERROR_CODES.unknown);
    }
    return document;
  }

  private errorCode(error: unknown): string {
    if (typeof error === "object" && error !== null && "code" in error) {
      return String((error as SheetDesktopErrorView).code);
    }
    return ERROR_CODES.unknown;
  }
}
