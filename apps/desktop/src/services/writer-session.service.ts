// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/services/writer-session.service.ts
// # 📌 Amac: Desktop Writer oturum, selection, typing-style ve typography is akisini koordine eder
// # 📌 Modul - FileType: Service - TypeScript
// # Version: 0.2.17
// # Aciklama: DOM, Repo, dialog, print, DOCX ve Tauri Tool uzerinden edit, import/export, Open/Save, preview, autosave recovery, dirty guard ve history kurallarini yurutur
// Bagimli Oldugu Katman: Service -> Repo -> Tool

import { ERROR_CODES } from "../config/error-codes";
import { WRITER_PRINT_PREVIEW_ZOOM_PERCENT } from "../config/print";
import {
  DEFAULT_WRITER_FONT_FAMILY,
  DEFAULT_WRITER_FONT_SIZE_HALF_POINTS,
  MAX_WRITER_FONT_SIZE_HALF_POINTS,
  MIN_WRITER_FONT_SIZE_HALF_POINTS,
  WRITER_FONT_SIZES_HALF_POINTS,
} from "../config/typography";
import type { LanguageService } from "../language/language-service";
import type { WriterSessionRepository } from "../repositories/writer-session.repository";
import type { WriterLayoutService } from "./writer-layout.service";
import type { DomSelectionTool } from "../tools/dom-selection.tool";
import { findWriterMatches, type WriterFindMatch } from "../tools/writer-find.tool";
import { planWriterReplaceAll } from "../tools/writer-replace-all.tool";
import { planWriterReplaceOne } from "../tools/writer-replace.tool";
import type { ImageAssetTool } from "../tools/image-asset.tool";
import type { NativeFileDialogTool } from "../tools/native-file-dialog.tool";
import type { PrintTool } from "../tools/print.tool";
import type { TauriWriterTool } from "../tools/tauri-writer.tool";
import type { TextOffsetTool } from "../tools/text-offset.tool";
import type {
  DesktopErrorView,
  JournalCandidateView,
  WriterCharacterStylePatchView,
  WriterCharacterStyleView,
  WriterClipboardEditGuard,
  WriterClipboardSelectionSlice,
  WriterDocumentView,
  WriterFormatStateView,
  WriterParagraphView,
  WriterPendingSplitInput,
  WriterRecoveryDraft,
  WriterSelectionView,
  WriterStyledRunInputView,
  WriterTextAlignmentView,
} from "../views/writer-types";

const EMPTY_FORMAT_STATE: WriterFormatStateView = {
  canFormat: false,
  hasRangeSelection: false,
  bold: false,
  italic: false,
  underline: false,
  fontFamily: DEFAULT_WRITER_FONT_FAMILY,
  fontSizeHalfPoints: DEFAULT_WRITER_FONT_SIZE_HALF_POINTS,
  alignment: "left",
};

export class WriterSessionService {
  private mutationQueue: Promise<void> = Promise.resolve();
  private readonly pendingEditorSplits = new WeakMap<HTMLElement, Promise<void>>();
  private readonly pendingRangeTyping = new WeakMap<HTMLElement, Promise<void>>();
  private pendingHistoryRequests = 0;
  private readonly preparedJournalIds = new Set<string>();
  private recoveryInFlight: Promise<void> | null = null;
  private windowClosePending = false;
  private readonly recoveryDraftFlushers = new Map<HTMLElement, () => WriterRecoveryDraft | null>();

  public constructor(
    private readonly repository: WriterSessionRepository,
    private readonly writerTool: TauriWriterTool,
    private readonly textOffsetTool: TextOffsetTool,
    private readonly domSelectionTool: DomSelectionTool,
    private readonly fileDialogTool: NativeFileDialogTool,
    private readonly imageAssetTool: ImageAssetTool,
    private readonly printTool: PrintTool,
    private readonly layoutService: WriterLayoutService,
    private readonly language: LanguageService,
  ) {}

  public async initializeSession(): Promise<void> {
    if (this.repository.document() !== null || this.repository.recoveryBlocking()) {
      return;
    }

    await this.refreshTemplates();
    await this.refreshRecentFiles();
    try {
      const candidates = await this.writerTool.listRecoverySnapshots();
      this.repository.setRecoveryCandidates(candidates);
    } catch (error: unknown) {
      this.repository.setRecoveryError(this.errorCode(error));
    }

    await this.refreshJournalSegments();
    if (this.repository.recoveryBlocking()) {
      return;
    }
    await this.openStartupDocument();
  }

  private async openStartupDocument(): Promise<void> {
    const startupPath = await this.takeStartupFile();
    if (startupPath !== null) {
      await this.openNativePath(startupPath);
      return;
    }
    await this.createDocument();
  }

  public registerRecoveryDraftFlusher(
    editor: HTMLElement,
    flush: () => WriterRecoveryDraft | null,
  ): () => void {
    this.recoveryDraftFlushers.set(editor, flush);
    return () => {
      if (this.recoveryDraftFlushers.get(editor) === flush) {
        this.recoveryDraftFlushers.delete(editor);
      }
    };
  }

  public autosaveRecovery(): Promise<void> {
    if (this.windowClosePending) {
      return Promise.resolve();
    }
    if (this.recoveryInFlight !== null) {
      return this.recoveryInFlight;
    }
    const operation = this.captureRecoverySnapshot();
    const tracked = operation.finally(() => {
      if (this.recoveryInFlight === tracked) {
        this.recoveryInFlight = null;
      }
    });
    this.recoveryInFlight = tracked;
    return tracked;
  }

  private async captureRecoverySnapshot(): Promise<void> {
    const expectedDocumentId = this.repository.document()?.id;
    if (expectedDocumentId === undefined) {
      return;
    }

    // Only the mounted editor can identify a genuine pending debounce.
    // Its normal commit path enqueues synchronously before the snapshot.
    // Never infer a draft from stale DOM after a structural command.
    const active = this.recoveryDraftFlushers.size === 0
      ? null : this.domSelectionTool.activeWriterParagraph();
    const draft = active !== null && !this.isReadOnly() &&
      !this.pendingEditorSplits.has(active) && !this.pendingRangeTyping.has(active) &&
      this.pendingHistoryRequests === 0
      ? this.recoveryDraftFlushers.get(active)?.() ?? null : null;

    // Check dirty/recovery state after queued edits finish, not before.
    await this.enqueue(async () => {
      const current = this.repository.document();
      const baseline = this.repository.savedRevision();
      if (current === null || current.id !== expectedDocumentId || baseline === null) {
        return;
      }
      const draftUnacknowledged = (draft !== null &&
        current.paragraphs.find((paragraph) => paragraph.id === draft.paragraphId)?.plainText !== draft.text) ||
        this.hasUnacknowledgedMountedDraft(current);
      if (!this.repository.dirty() || current.revision === this.repository.recoveryRevision()) {
        if (draftUnacknowledged) {
          this.repository.setRecoveryError(ERROR_CODES.unknown);
        }
        return;
      }
      try {
        const snapshot = await this.writerTool.createRecoverySnapshot(
          current.id,
          this.repository.filePath(),
          baseline,
        );
        if (
          this.repository.document()?.id === expectedDocumentId &&
          this.repository.savedRevision() === baseline
        ) {
          this.repository.markRecovery(snapshot);
          if (draftUnacknowledged || this.hasUnacknowledgedMountedDraft(current)) {
            // The snapshot still protects prior acknowledged edits, but
            // must not be represented as protecting a failed or newly typed
            // DOM draft, including one received during the native IPC.
            this.repository.setRecoveryError(ERROR_CODES.unknown);
          }
        }
      } catch (error: unknown) {
        this.repository.setRecoveryError(this.errorCode(error));
      }
    });
  }

  public async refreshJournalSegments(): Promise<void> {
    if (this.repository.document() !== null) {
      return;
    }
    try {
      const segments = await this.writerTool.listJournalSegments();
      if (this.repository.document() === null) {
        this.repository.setJournalSegments(segments.filter(
          (segment) => !this.preparedJournalIds.has(segment.segmentId),
        ));
      }
    } catch (error: unknown) {
      this.repository.setRecoveryError(this.errorCode(error));
    }
  }

  public async prepareJournalRecovery(segmentId: string, expected: JournalCandidateView): Promise<void> {
    await this.enqueue(async () => {
      if (this.repository.document() !== null || !this.repository.journalSegments().some(
        (segment) => segment.segmentId === segmentId && segment.candidate === expected,
      )) {
        return;
      }
      try {
        const snapshot = await this.writerTool.prepareJournalRecovery(segmentId, expected);
        this.preparedJournalIds.add(segmentId);
        this.repository.setRecoveryCandidates([...this.repository.recoveryCandidates(), snapshot]);
        this.repository.setJournalSegments(this.repository.journalSegments().filter(
          (segment) => segment.segmentId !== segmentId,
        ));
        this.repository.setRecoveryError(null);
      } catch (error: unknown) {
        this.repository.setRecoveryError(this.errorCode(error));
      }
    });
  }

  public async continueWithoutRecovery(): Promise<void> {
    if (this.repository.document() !== null) {
      return;
    }
    // Defer, never discard. Keep the candidates until startup succeeds.
    await this.openStartupDocument();
    if (this.repository.document() !== null) {
      this.repository.clearRecoveryReview();
    }
  }

  public async recoverSnapshot(snapshotId: string): Promise<void> {
    this.repository.setLoading();
    try {
      this.repository.setRecoveredDocument(await this.writerTool.restoreRecoverySnapshot(snapshotId));
      this.refreshLayoutEnvironment();
      await this.refreshFileSession();
    } catch (error: unknown) {
      this.repository.setError(this.errorCode(error));
    }
  }

  public async compareRecoverySnapshot(snapshotId: string): Promise<void> {
    try {
      this.repository.setRecoveryComparison(await this.writerTool.compareRecoverySnapshot(snapshotId));
    } catch (error: unknown) {
      this.repository.setRecoveryError(this.errorCode(error));
    }
  }

  public closeRecoveryComparison(): void {
    this.repository.setRecoveryComparison(null);
  }

  public async discardRecoverySnapshot(snapshotId: string): Promise<void> {
    try {
      await this.writerTool.discardRecoverySnapshot(snapshotId);
      const candidates = await this.writerTool.listRecoverySnapshots();
      this.repository.setRecoveryCandidates(candidates);
      this.repository.setRecoveryComparison(null);
      if (!this.repository.recoveryBlocking() && this.repository.document() === null) {
        await this.createDocument();
      }
    } catch (error: unknown) {
      this.repository.setRecoveryError(this.errorCode(error));
    }
  }

  public async createDocument(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    if (!(await this.confirmDiscardIfNeeded())) {
      return;
    }
    await this.clearCurrentRecoveryForDiscard();
    this.repository.setSelection(null);
    this.repository.setTypingStyle(null);
    await this.enqueue(async () => {
      this.repository.setLoading();
      try {
        this.repository.setNewDocument(await this.writerTool.createDocument());
        this.refreshLayoutEnvironment();
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public templates() {
    return this.repository.templates();
  }

  public async createDocumentFromTemplate(templateId: string): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    if (!(await this.confirmDiscardIfNeeded())) {
      return;
    }
    await this.clearCurrentRecoveryForDiscard();
    this.repository.setSelection(null);
    this.repository.setTypingStyle(null);
    await this.enqueue(async () => {
      this.repository.setLoading();
      try {
        this.repository.setNewDocument(
          await this.writerTool.createDocumentFromTemplate(templateId),
        );
        this.refreshLayoutEnvironment();
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public async openDocument(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    if (!(await this.confirmDiscardIfNeeded())) {
      return;
    }
    const path = await this.fileDialogTool.openTko(this.language.text("tkoFileFilter"));
    if (path === null) {
      return;
    }
    await this.clearCurrentRecoveryForDiscard();

    this.repository.setSelection(null);
    this.repository.setTypingStyle(null);
    await this.enqueue(async () => {
      this.repository.setLoading();
      try {
        const result = await this.writerTool.openDocument(path);
        this.repository.setOpenedDocument(result);
        this.refreshLayoutEnvironment();
        await this.refreshFileSession();
        await this.recordRecentFile(result.path);
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public async openRecentFile(path: string): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    if (!(await this.confirmDiscardIfNeeded())) {
      return;
    }
    await this.clearCurrentRecoveryForDiscard();
    await this.openNativePath(path, true);
  }

  public recentFiles() {
    return this.repository.recentFiles();
  }

  public async importDocx(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    if (!(await this.confirmDiscardIfNeeded())) {
      return;
    }
    const path = await this.fileDialogTool.openDocx(this.language.text("docxFileFilter"));
    if (path === null) {
      return;
    }
    await this.clearCurrentRecoveryForDiscard();
    this.repository.setSelection(null);
    this.repository.setTypingStyle(null);
    await this.enqueue(async () => {
      this.repository.setLoading();
      try {
        this.repository.setImportedDocx(await this.writerTool.importDocx(path));
        this.refreshLayoutEnvironment();
        this.repository.setFileSession(null);
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  // The window adapter owns the close event. Keep the ordinary autosave
  // timer paused until it completes or cancels the approved close.
  public async prepareWindowClose(): Promise<boolean> {
    if (this.windowClosePending) {
      return false;
    }
    this.windowClosePending = true;
    let approved = false;
    try {
      await this.recoveryInFlight;
      if (!(await this.prepareFileOperation())) {
        return false;
      }
      const current = this.repository.document();
      if (current === null) {
        // Startup recovery review: closing is not consent to delete copies.
        approved = true;
        return true;
      }
      if (this.hasUnacknowledgedMountedDraft(current)) {
        this.repository.setError(ERROR_CODES.unknown);
        return false;
      }
      if (!this.repository.dirty()) {
        // A clean canonical document does not authorize discarding an
        // unmounted failed draft. Keep an error session open for retry.
        approved = this.repository.status() !== "error";
        return approved;
      }

      const choice = await this.fileDialogTool.chooseWriterClose(
        this.language.text("closeSaveMessage"),
        this.language.text("unsavedChangesTitle"),
        {
          save: this.language.text("save"),
          discard: this.language.text("closeDiscard"),
          cancel: this.language.text("closeCancel"),
        },
      );
      if (choice === "cancel") {
        return false;
      }
      if (!(await this.prepareFileOperation())) {
        return false;
      }
      const confirmed = this.repository.document();
      if (confirmed === null || confirmed.id !== current.id ||
          confirmed.revision !== current.revision || this.hasUnacknowledgedMountedDraft(confirmed)) {
        return false;
      }

      if (choice === "save") {
        await this.saveDocument();
        await this.mutationQueue;
        const saved = this.repository.document();
        approved = saved !== null && saved.id === current.id &&
          !this.repository.dirty() && this.repository.status() !== "error" &&
          !this.hasUnacknowledgedMountedDraft(saved);
        return approved;
      }

      // Only explicit discard authorizes ordinary recovery cleanup for this
      // document. An error must leave the window open, not claim success.
      // Invalidate even on cleanup failure: a partial deletion or a failed
      // native close must permit a fresh ordinary snapshot on the next tick.
      this.repository.invalidateRecoveryAcknowledgement();
      await this.writerTool.clearDocumentRecovery(current.id);
      // Cleanup crosses an asynchronous IPC boundary. A queued edit or a
      // newly failed DOM draft can invalidate the original discard decision
      // while cleanup is running. Recheck before authorizing native destroy.
      await this.mutationQueue;
      const afterCleanup = this.repository.document();
      approved = afterCleanup !== null && afterCleanup.id === current.id &&
        afterCleanup.revision === current.revision && this.repository.status() !== "error" &&
        !this.activeEditorHasNewerText(afterCleanup) &&
        !this.hasUnacknowledgedMountedDraft(afterCleanup);
      return approved;
    } catch (error: unknown) {
      this.repository.setError(this.errorCode(error));
      return false;
    } finally {
      if (!approved) {
        this.cancelWindowClose();
      }
    }
  }

  public cancelWindowClose(): void {
    this.windowClosePending = false;
  }

  private hasUnacknowledgedMountedDraft(current: WriterDocumentView): boolean {
    for (const editor of this.recoveryDraftFlushers.keys()) {
      const paragraph = current.paragraphs.find((item) => item.id === editor.dataset.writerParagraphId);
      if (paragraph !== undefined && this.domSelectionTool.plainText(editor) !== paragraph.plainText) {
        return true;
      }
    }
    return false;
  }

  public async saveDocument(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    const document = this.requireDocument();
    let path = this.repository.filePath();
    if (path === null) {
      path = await this.fileDialogTool.saveTko(this.language.text("tkoFileFilter"));
    }
    if (path === null) {
      return;
    }

    await this.persistDocumentToPath(document.id, path);
  }

  public async exportDocx(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    const document = this.requireDocument();
    const path = await this.fileDialogTool.saveDocx(this.language.text("docxFileFilter"));
    if (path === null) {
      return;
    }
    try {
      await this.writerTool.exportDocx(document.id, path);
    } catch (error: unknown) {
      this.repository.setError(this.errorCode(error));
    }
  }

  public async exportPdf(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    const document = this.requireDocument();
    const path = await this.fileDialogTool.savePdf(this.language.text("pdfFileFilter"));
    if (path === null) {
      return;
    }
    try {
      await this.writerTool.exportPdf(document.id, path);
    } catch (error: unknown) {
      this.repository.setError(this.errorCode(error));
    }
  }

  public async openPrintPreview(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    const document = this.repository.document();
    if (document === null) {
      return;
    }
    this.repository.setPrintPreviewLayout(
      this.layoutService.pageLayout(document.pageSettings, WRITER_PRINT_PREVIEW_ZOOM_PERCENT),
    );
  }

  public closePrintPreview(): void {
    this.repository.setPrintPreviewLayout(null);
    this.restoreSessionSelection();
  }

  public async printDocument(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    const document = this.repository.document();
    if (document === null) {
      return;
    }
    this.repository.setPrintPreviewLayout(
      this.layoutService.pageLayout(document.pageSettings, WRITER_PRINT_PREVIEW_ZOOM_PERCENT),
    );
    try {
      this.printTool.print(document.pageSettings);
    } catch (error: unknown) {
      this.repository.setPrintError(this.errorCode(error));
    }
  }

  public async saveDocumentAs(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    const document = this.requireDocument();
    const path = await this.fileDialogTool.saveTko(this.language.text("tkoFileFilter"));
    if (path === null) {
      return;
    }
    await this.persistDocumentToPath(document.id, path);
  }

  // @dev-id TO-WRITER-SAVE-001
  // A native file dialog yields to other work. Revalidate the original
  // document and all mounted drafts inside the queue before disk persistence.
  private persistDocumentToPath(expectedDocumentId: string, path: string): Promise<void> {
    return this.enqueue(async () => {
      const current = this.repository.document();
      if (current === null || current.id !== expectedDocumentId) {
        return;
      }
      if (!this.isReadOnly() &&
          (this.activeEditorHasNewerText(current) || this.hasUnacknowledgedMountedDraft(current))) {
        if (this.repository.status() !== "error") {
          this.repository.setError(ERROR_CODES.unknown);
        }
        return;
      }
      this.repository.setLoading();
      try {
        const result = await this.writerTool.saveDocument(current.id, path);
        this.repository.setSavedDocument(result);
        this.refreshLayoutEnvironment();
        await this.refreshFileSession();
        await this.recordRecentFile(result.path);
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public async pollExternalChange(): Promise<void> {
    const document = this.repository.document();
    if (document === null || this.repository.filePath() === null) {
      return;
    }
    try {
      this.repository.setFileSession(await this.writerTool.getFileSession(document.id));
    } catch (error: unknown) {
      this.repository.setRecoveryError(this.errorCode(error));
    }
  }

  public async reloadFromDisk(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    if (!(await this.confirmDiscardIfNeeded())) {
      return;
    }
    const document = this.requireDocument();
    await this.clearCurrentRecoveryForDiscard();
    this.repository.setSelection(null);
    this.repository.setTypingStyle(null);
    this.repository.setLoading();
    try {
      const result = await this.writerTool.reloadFromDisk(document.id);
      const path = result.fileSession.path;
      if (path === null) {
        throw new Error(ERROR_CODES.unknown);
      }
      this.repository.setSavedDocument({ document: result.document, path });
      this.refreshLayoutEnvironment();
      this.repository.setFileSession(result.fileSession);
    } catch (error: unknown) {
      this.repository.setError(this.errorCode(error));
    }
  }

  public async keepLocalVersion(): Promise<void> {
    if (!(await this.prepareFileOperation())) {
      return;
    }
    const document = this.requireDocument();
    const path = this.repository.filePath();
    if (path === null) {
      return;
    }
    await this.enqueue(async () => {
      this.repository.setLoading();
      try {
        this.repository.setFileSession(await this.writerTool.acknowledgeExternalChange(document.id));
        const result = await this.writerTool.saveDocument(document.id, path);
        this.repository.setSavedDocument(result);
        this.refreshLayoutEnvironment();
        await this.refreshFileSession();
        await this.recordRecentFile(result.path);
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public zoomIn(): void {
    this.repository.setZoomPercent(this.layoutService.zoomIn(this.repository.zoomPercent()));
    this.refreshPageLayout();
  }

  public zoomOut(): void {
    this.repository.setZoomPercent(this.layoutService.zoomOut(this.repository.zoomPercent()));
    this.refreshPageLayout();
  }

  public resetZoom(): void {
    this.repository.setZoomPercent(this.layoutService.resetZoom());
    this.refreshPageLayout();
  }

  public selectDocumentText(): boolean {
    const document = this.repository.document();
    const active = this.domSelectionTool.activeWriterParagraph();
    if (document === null || active === null || this.pendingEditorSplits.has(active) ||
        this.pendingRangeTyping.has(active)) {
      return false;
    }
    const selected = this.domSelectionTool.selectDocumentText(document.paragraphs.map((paragraph) => paragraph.id));
    if (selected) {
      this.repository.setTypingStyle(null);
      const paragraphId = active.dataset.writerParagraphId;
      this.repository.setSelection(paragraphId === undefined ? null
        : this.domSelectionTool.readParagraphSelection(active, paragraphId));
    }
    return selected;
  }

  public extendHorizontalSelection(direction: "left" | "right", byWord = false): boolean {
    return this.extendKeyboardSelection(direction, byWord);
  }

  public extendVerticalSelection(direction: "up" | "down"): boolean {
    return this.extendKeyboardSelection(direction);
  }

  private extendKeyboardSelection(direction: "left" | "right" | "up" | "down", byWord = false): boolean {
    const document = this.repository.document();
    const active = this.domSelectionTool.activeWriterParagraph();
    if (document === null || active === null || this.pendingEditorSplits.has(active) ||
        this.pendingRangeTyping.has(active)) {
      return false;
    }
    const ids = document.paragraphs.map((paragraph) => paragraph.id);
    const handled = direction === "up" || direction === "down"
      ? this.domSelectionTool.extendVerticalSelection(ids, direction)
      : this.domSelectionTool.extendHorizontalSelection(ids, direction, byWord);
    if (handled) {
      this.repository.setTypingStyle(null);
      const paragraphId = active.dataset.writerParagraphId;
      this.repository.setSelection(paragraphId === undefined ? null
        : this.domSelectionTool.readParagraphSelection(active, paragraphId));
    }
    return handled;
  }

  public readCrossParagraphSelection(): readonly WriterClipboardSelectionSlice[] | null {
    return this.domSelectionTool.readCrossParagraphSelection();
  }

  public deleteCrossParagraphSelection(
    slices: readonly WriterClipboardSelectionSlice[],
  ): Promise<void> {
    return this.replaceCrossParagraphSelection(slices, []);
  }

  public typeOverCrossParagraphSelection(pendingText: string[]): Promise<void> | null {
    const slices = this.readCrossParagraphSelection();
    const first = slices?.[0];
    const text = pendingText[0];
    if (slices === null || first === undefined || text === undefined || text === "") {
      return null;
    }
    const editor = this.domSelectionTool.activeWriterParagraph();
    if (editor !== null && (this.pendingEditorSplits.has(editor) || this.pendingRangeTyping.has(editor))) {
      return null;
    }
    const style = this.insertionStyle(first.paragraphId, first.startOffset);
    const operation = this.replaceCrossParagraphSelection(slices, [{ text, style }], pendingText);
    if (editor === null) {
      return operation;
    }
    const tracked = operation.finally(() => {
      if (this.pendingRangeTyping.get(editor) === tracked) {
        this.pendingRangeTyping.delete(editor);
      }
    });
    this.pendingRangeTyping.set(editor, tracked);
    return tracked;
  }

  public replaceCrossParagraphSelection(
    slices: readonly WriterClipboardSelectionSlice[],
    runs: readonly WriterStyledRunInputView[],
    pendingText?: string[],
  ): Promise<void> {
    const initial = this.repository.document();
    const first = slices[0];
    const last = slices.at(-1);
    const sourceEditor = pendingText === undefined ? null : this.domSelectionTool.activeWriterParagraph();
    if (initial === null || first === undefined || last === undefined ||
        first.paragraphId === last.paragraphId || this.isReadOnly()) {
      return Promise.resolve();
    }
    return this.enqueue(async () => {
      const current = this.repository.document();
      if (current === null || current.id !== initial.id || this.isReadOnly()) {
        return;
      }
      const index = current.paragraphs.findIndex((paragraph) => paragraph.id === first.paragraphId);
      if (index < 0 || current.revision !== initial.revision ||
          (sourceEditor !== null && this.domSelectionTool.activeWriterParagraph() !== sourceEditor) ||
          slices.some((slice, offset) => {
            const paragraph = current.paragraphs[index + offset];
            return paragraph?.id !== slice.paragraphId || paragraph.plainText !== slice.liveText ||
              !Number.isInteger(slice.startOffset) || !Number.isInteger(slice.endOffset) ||
              slice.startOffset < 0 || slice.endOffset < slice.startOffset ||
              slice.endOffset > this.textOffsetTool.logicalLength(slice.liveText) ||
              (offset > 0 && slice.startOffset !== 0) ||
              (offset < slices.length - 1 && slice.endOffset !== this.textOffsetTool.logicalLength(slice.liveText));
          }) || this.activeEditorHasNewerText(current)) {
        this.repository.setError(ERROR_CODES.unknown);
        return;
      }
      const activeBefore = this.domSelectionTool.activeWriterParagraph();
      if (activeBefore !== null && this.pendingEditorSplits.has(activeBefore)) {
        this.repository.setError(ERROR_CODES.unknown);
        return;
      }
      const lines = runs.map((run) => run.text).join("").split("\n");
      let result = await this.runDocument(() => runs.length === 0
        ? this.writerTool.deleteCrossParagraphRange(
            current.id, first.paragraphId, first.startOffset, last.paragraphId, last.endOffset, current.revision,
          )
        : this.writerTool.replaceCrossParagraphRange(
            current.id, first.paragraphId, first.startOffset, last.paragraphId, last.endOffset, runs, current.revision,
          ));
      if (result !== null) {
        // The initial input is acknowledged only after the native transaction.
        pendingText?.shift();
        const firstIndex = result.paragraphs.findIndex((paragraph) => paragraph.id === first.paragraphId);
        const target = firstIndex < 0 ? undefined : result.paragraphs[firstIndex + lines.length - 1];
        if (target === undefined) {
          this.repository.setError(ERROR_CODES.unknown);
          return;
        }
        let caretOffset = (lines.length === 1 ? first.startOffset : 0) +
          this.textOffsetTool.logicalLength(lines.at(-1) ?? "");
        const style = runs[0]?.style;
        // Preserve FIFO arrivals during IPC. Subsequent ordinary input is a
        // separate history step per acknowledged group, not part of the cut.
        while (pendingText !== undefined && pendingText.length > 0 && style !== undefined) {
          const currentResult: WriterDocumentView = result;
          if (this.repository.document()?.id !== current.id || this.isReadOnly() ||
              (activeBefore !== null && this.domSelectionTool.activeWriterParagraph() !== activeBefore)) {
            this.repository.setError(ERROR_CODES.unknown);
            break;
          }
          const count = pendingText.length;
          const text = pendingText.slice(0, count).join("");
          const updated: WriterDocumentView | null = await this.runDocument(() =>
            this.writerTool.replaceRangeWithStyledRuns(
              current.id, target.id, caretOffset, caretOffset, [{ text, style }], currentResult.revision,
            ));
          if (updated === null) {
            break;
          }
          pendingText.splice(0, count);
          result = updated;
          caretOffset += this.textOffsetTool.logicalLength(text);
        }
        const nextSelection = {
          paragraphId: target.id,
          startOffset: caretOffset,
          endOffset: caretOffset,
        };
        this.repository.setSelection(nextSelection);
        this.repository.setTypingStyle(null);
        if (activeBefore !== null && this.domSelectionTool.activeWriterParagraph() === activeBefore) {
          await this.restoreSelectionAfterRender(nextSelection);
        }
      }
    });
  }

  public captureSelection(paragraphId: string, editor: HTMLElement): WriterSelectionView | null {
    const selection = this.domSelectionTool.readParagraphSelection(editor, paragraphId);
    this.repository.setSelection(selection);
    return selection;
  }

  public restoreSelection(paragraphId: string, editor: HTMLElement): boolean {
    const selection = this.repository.selection();
    if (selection === null || selection.paragraphId !== paragraphId) {
      return false;
    }
    return this.domSelectionTool.restoreParagraphSelection(editor, selection);
  }

  public restoreSessionSelection(): boolean {
    const selection = this.repository.selection();
    if (selection === null) {
      return false;
    }
    return this.domSelectionTool.focusAndRestoreParagraphSelection(selection);
  }

  public canReplaceFoundMatch(): boolean {
    return this.repository.document() !== null && !this.isReadOnly();
  }

  public replaceFoundMatch(
    match: WriterFindMatch,
    query: string,
    replacement: string,
    locale: string,
  ): Promise<boolean> {
    const initial = this.repository.document();
    if (initial === null || this.isReadOnly()) {
      return Promise.resolve(false);
    }
    const plan = planWriterReplaceOne(initial, match, query, replacement, locale);
    if (plan === null) {
      return Promise.resolve(false);
    }

    let completed = false;
    return this.enqueue(async () => {
      const current = this.repository.document();
      if (
        current === null ||
        current.id !== plan.documentId ||
        current.revision !== plan.revision ||
        this.isReadOnly() ||
        this.activeEditorHasNewerText(current) ||
        planWriterReplaceOne(current, match, query, replacement, locale) === null
      ) {
        return;
      }

      // One canonical Rust command = one history entry; never replace entire paragraph text.
      completed = await this.run(() => this.writerTool.replaceRangeWithStyledRuns(
        current.id,
        plan.paragraphId,
        plan.startOffset,
        plan.endOffset,
        plan.runs,
        plan.revision,
      ));
      if (completed) {
        const caretOffset = plan.startOffset + Array.from(replacement).length;
        this.repository.setSelection({
          paragraphId: plan.paragraphId,
          startOffset: caretOffset,
          endOffset: caretOffset,
        });
        this.repository.setTypingStyle(null);
      }
    }).then(() => completed);
  }

  public canReplaceAllFoundMatches(
    query: string,
    replacement: string,
    locale: string,
  ): boolean {
    const document = this.repository.document();
    return document !== null
      && !this.isReadOnly()
      && planWriterReplaceAll(document, query, replacement, locale) !== null;
  }

  public replaceAllFoundMatches(
    query: string,
    replacement: string,
    locale: string,
  ): Promise<boolean> {
    const initial = this.repository.document();
    if (initial === null || this.isReadOnly()) {
      return Promise.resolve(false);
    }
    const plan = planWriterReplaceAll(initial, query, replacement, locale);
    if (plan === null) {
      return Promise.resolve(false);
    }

    let completed = false;
    return this.enqueue(async () => {
      const current = this.repository.document();
      if (
        current === null
        || current.id !== plan.documentId
        || current.revision !== plan.revision
        || this.isReadOnly()
        || this.activeEditorHasNewerText(current)
        || planWriterReplaceAll(current, query, replacement, locale) === null
      ) {
        return;
      }

      completed = await this.run(() => this.writerTool.replaceAllRanges(
        plan.documentId,
        plan.revision,
        plan.replacements.map((item) => ({
          paragraphId: item.paragraphId,
          startOffset: item.startOffset,
          endOffset: item.endOffset,
          runs: item.runs,
        })),
      ));
      if (completed) {
        this.repository.setSelection(null);
        this.repository.setTypingStyle(null);
      }
    }).then(() => completed);
  }

  public findMatches(query: string, locale: string): readonly WriterFindMatch[] {
    const document = this.repository.document();
    return document === null ? [] : findWriterMatches(document, query, locale);
  }

  public focusFindMatch(match: WriterFindMatch): boolean {
    const paragraph = this.repository.document()?.paragraphs.find(
      (item) => item.id === match.paragraphId,
    );
    if (
      paragraph === undefined ||
      match.startOffset < 0 ||
      match.endOffset <= match.startOffset ||
      match.endOffset > Array.from(paragraph.plainText).length
    ) {
      return false;
    }

    this.repository.setSelection(match);
    const restored = this.domSelectionTool.focusAndRestoreParagraphSelection(match, true);
    if (restored) {
      // Focus handlers can capture an older selection before the DOM Range is restored.
      this.repository.setSelection(match);
    }
    return restored;
  }


  public clearTypingStyle(): void {
    this.repository.setTypingStyle(null);
  }

  public flushFocusedParagraph(): Promise<void> {
    const editor = this.domSelectionTool.activeWriterParagraph();
    const paragraphId = editor?.dataset.writerParagraphId ?? null;
    if (editor === null || paragraphId === null) {
      return Promise.resolve();
    }
    return this.commitParagraphFromEditor(paragraphId, editor);
  }

  public isCaretAtParagraphStart(paragraphId: string, editor: HTMLElement): boolean {
    const selection = this.captureSelection(paragraphId, editor);
    return selection !== null && selection.startOffset === 0 && selection.endOffset === 0;
  }

  public moveCaretVerticallyFromEditor(
    paragraphId: string,
    editor: HTMLElement,
    direction: "up" | "down",
  ): boolean {
    const selection = this.domSelectionTool.readParagraphSelection(editor, paragraphId);
    if (
      selection === null ||
      selection.startOffset !== selection.endOffset ||
      !this.domSelectionTool.isCaretAtVisualBoundary(editor, direction)
    ) {
      return false;
    }

    const document = this.repository.document();
    if (document === null) {
      return false;
    }
    const paragraphIndex = document.paragraphs.findIndex(
      (paragraph) => paragraph.id === paragraphId,
    );
    const targetIndex = direction === "up" ? paragraphIndex - 1 : paragraphIndex + 1;
    const targetParagraph = document.paragraphs[targetIndex];
    if (paragraphIndex < 0 || targetParagraph === undefined) {
      return false;
    }

    const nextSelection = this.domSelectionTool.adjacentParagraphSelection(
      editor,
      targetParagraph.id,
      direction,
    );
    if (nextSelection === null) {
      return false;
    }

    this.repository.setSelection(nextSelection);
    queueMicrotask(() => {
      this.domSelectionTool.focusAndRestoreParagraphSelection(nextSelection);
    });
    return true;
  }

  public commitParagraphFromEditor(
    paragraphId: string,
    editor: HTMLElement,
    typingGroup?: string,
  ): Promise<void> {
    // File commands and blur must not capture the pre-split DOM while
    // the same editor's authoritative mutation is still in flight.
    const pendingSplit = this.pendingEditorSplits.get(editor) ?? this.pendingRangeTyping.get(editor);
    if (pendingSplit !== undefined) {
      return pendingSplit;
    }
    if (this.isReadOnly()) {
      return Promise.resolve();
    }

    const expectedDocument = this.repository.document();
    if (expectedDocument === null || !expectedDocument.paragraphs.some((item) => item.id === paragraphId)) {
      return Promise.resolve();
    }
    const expectedDocumentId = expectedDocument.id;
    const text = this.domSelectionTool.plainText(editor);
    const selection = this.domSelectionTool.readParagraphSelection(editor, paragraphId);
    if (selection !== null) {
      this.repository.setSelection(selection);
    }
    const typingStyle = this.repository.typingStyle();

    return this.enqueue(async () => {
      const document = this.repository.document();
      if (document === null || document.id !== expectedDocumentId || this.isReadOnly() ||
          !document.paragraphs.some((item) => item.id === paragraphId)) {
        return;
      }
      try {
        const updatedDocument = typingGroup === undefined
          ? await this.writerTool.replaceParagraphText(document.id, paragraphId, text, typingStyle)
          : await this.writerTool.replaceParagraphText(document.id, paragraphId, text, typingStyle, typingGroup);
        // Keep canonical revision/dirty state current even while the view owns
        // a newer live draft. WriterParagraphEditor preserves the active DOM.
        this.repository.setDocument(updatedDocument);
        this.refreshLayoutEnvironment();
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
      }
    });
  }

  public async loadImageAssetUrl(documentId: string, assetId: string): Promise<string> {
    const asset = await this.writerTool.getAsset(documentId, assetId);
    return this.imageAssetTool.createObjectUrl(asset);
  }

  public releaseImageAssetUrl(url: string): void {
    this.imageAssetTool.revokeObjectUrl(url);
  }

  public insertImageData(
    afterParagraphId: string,
    mediaType: string,
    data: readonly number[],
    altText = "",
    guard?: WriterClipboardEditGuard,
  ): Promise<void> {
    if (this.isReadOnly()) {
      return Promise.resolve();
    }
    return this.enqueue(async () => {
      const document = this.repository.document();
      if (document === null || this.isReadOnly() ||
          (guard !== undefined && !this.matchesClipboardGuard(document, afterParagraphId, guard))) {
        return;
      }
      const changed = await this.run(() =>
        this.writerTool.insertImageData(
          document.id,
          afterParagraphId,
          mediaType,
          data,
          altText,
          null,
          null,
        ),
      );
      if (changed) {
        this.repository.setSelection(null);
        this.repository.setTypingStyle(null);
      }
    });
  }

  public replaceParagraphText(
    paragraphId: string,
    text: string,
    typingStyle: WriterCharacterStyleView | null = null,
  ): Promise<void> {
    if (this.isReadOnly()) {
      return Promise.resolve();
    }
    return this.enqueue(async () => {
      const document = this.requireDocument();
      await this.run(() =>
        this.writerTool.replaceParagraphText(document.id, paragraphId, text, typingStyle),
      );
    });
  }

  public splitParagraphFromEditor(
    paragraphId: string,
    editor: HTMLElement,
    pendingInput: WriterPendingSplitInput[] = [],
  ): Promise<void> {
    if (this.isReadOnly()) {
      return Promise.resolve();
    }
    const selection = this.captureSelection(paragraphId, editor);
    const currentText = this.domSelectionTool.plainText(editor);
    const fallbackOffset = this.textOffsetTool.logicalLength(currentText);
    const splitOffset = selection?.startOffset ?? fallbackOffset;
    const committedText = selection === null
      ? currentText
      : this.textOffsetTool.removeLogicalRange(
          currentText,
          selection.startOffset,
          selection.endOffset,
        );
    const typingStyle = this.repository.typingStyle();

    const expectedDocumentId = this.repository.document()?.id;
    this.repository.setSelection(null);
    const operation = this.enqueue(async () => {
      const document = this.repository.document();
      if (
        document === null ||
        document.id !== expectedDocumentId ||
        this.isReadOnly() ||
        !document.paragraphs.some((item) => item.id === paragraphId)
      ) {
        return;
      }
      this.repository.setLoading();

      let splitDocument: WriterDocumentView;
      try {
        splitDocument = await this.writerTool.splitParagraph(
          document.id,
          paragraphId,
          splitOffset,
          committedText,
          typingStyle,
        );
        this.repository.setDocument(splitDocument);
        this.refreshLayoutEnvironment();
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
        return;
      }

      const followingParagraph = (snapshot: WriterDocumentView, id: string) => {
        const index = snapshot.paragraphs.findIndex((paragraph) => paragraph.id === id);
        return index < 0 ? undefined : snapshot.paragraphs[index + 1];
      };
      let target = followingParagraph(splitDocument, paragraphId);
      let caretOffset = 0;
      if (target === undefined) {
        this.repository.setError(ERROR_CODES.unknown);
        return;
      }

      // Keep the original mutation queue occupied until buffered input is
      // replayed. Remove an entry only after native acknowledgement.
      while (pendingInput.length > 0) {
        if (
          this.repository.document()?.id !== expectedDocumentId ||
          this.isReadOnly()
        ) {
          this.repository.setError(ERROR_CODES.unknown);
          return;
        }
        const input = pendingInput[0]!;
        try {
          if (input.kind === "enter") {
            splitDocument = await this.writerTool.splitParagraph(
              document.id, target.id, caretOffset, target.plainText, typingStyle,
            );
            const next = followingParagraph(splitDocument, target.id);
            pendingInput.shift();
            this.repository.setDocument(splitDocument);
            this.refreshLayoutEnvironment();
            if (next === undefined) {
              this.repository.setError(ERROR_CODES.unknown);
              return;
            }
            target = next;
            caretOffset = 0;
          } else if (input.kind === "backspace" || input.kind === "delete") {
            const range = this.textOffsetTool.graphemeDeletionRange(
              target.plainText, caretOffset, input.kind,
            );
            let targetId: string = target.id;
            if (range !== null) {
              splitDocument = await this.writerTool.replaceRangeWithStyledRuns(
                document.id, targetId, range.start, range.end, [], splitDocument.revision,
              );
              caretOffset = range.start;
            } else {
              const index = splitDocument.paragraphs.findIndex((paragraph) => paragraph.id === targetId);
              const neighbor = splitDocument.paragraphs[index + (input.kind === "backspace" ? -1 : 1)];
              if (neighbor === undefined) {
                pendingInput.shift();
                continue;
              }
              const first = input.kind === "backspace" ? neighbor : target;
              const second = input.kind === "backspace" ? target : neighbor;
              // Native merge verifies adjacency; do not skip over an image/table.
              caretOffset = this.textOffsetTool.logicalLength(first.plainText);
              targetId = first.id;
              splitDocument = await this.writerTool.mergeWithPrevious(document.id, second.id);
            }
            pendingInput.shift();
            this.repository.setDocument(splitDocument);
            this.refreshLayoutEnvironment();
            const updated = splitDocument.paragraphs.find((paragraph) => paragraph.id === targetId);
            if (updated === undefined) {
              this.repository.setError(ERROR_CODES.unknown);
              return;
            }
            target = updated;
          } else {
            // Coalesce only the contiguous text already buffered. Structural
            // edits are history boundaries; arrivals during IPC remain queued.
            const chunks: string[] = [];
            for (const entry of pendingInput) {
              if (entry.kind !== "text") {
                break;
              }
              chunks.push(entry.text);
            }
            const insertedText = chunks.join("");
            const chars = Array.from(target.plainText);
            const text = chars.slice(0, caretOffset).join("") + insertedText
              + chars.slice(caretOffset).join("");
            splitDocument = await this.writerTool.replaceParagraphText(
              document.id, target.id, text, typingStyle,
            );
            pendingInput.splice(0, chunks.length);
            this.repository.setDocument(splitDocument);
            this.refreshLayoutEnvironment();
            const updated = splitDocument.paragraphs.find((paragraph) => paragraph.id === target?.id);
            if (updated === undefined) {
              this.repository.setError(ERROR_CODES.unknown);
              return;
            }
            target = updated;
            caretOffset += this.textOffsetTool.logicalLength(insertedText);
          }
        } catch (error: unknown) {
          this.repository.setError(this.errorCode(error));
          return;
        }
      }

      // Do not steal focus if the user intentionally moved elsewhere.
      if (this.domSelectionTool.activeWriterParagraph()?.dataset.writerParagraphId !== paragraphId) {
        return;
      }
      const nextSelection: WriterSelectionView = {
        paragraphId: target.id,
        startOffset: caretOffset,
        endOffset: caretOffset,
      };
      this.repository.setSelection(nextSelection);
      await this.restoreSelectionAfterRender(nextSelection);
    });
    const tracked = operation.finally(() => {
      if (this.pendingEditorSplits.get(editor) === tracked) {
        this.pendingEditorSplits.delete(editor);
      }
    });
    this.pendingEditorSplits.set(editor, tracked);
    return tracked;
  }

  public mergeWithPreviousFromEditor(paragraphId: string, editor: HTMLElement): Promise<void> {
    if (this.isReadOnly()) {
      return Promise.resolve();
    }
    const currentText = this.domSelectionTool.plainText(editor);
    const typingStyle = this.repository.typingStyle();
    this.repository.setSelection(null);
    this.repository.setTypingStyle(null);
    return this.enqueue(async () => {
      const document = this.requireDocument();
      const committed = await this.run(() =>
        this.writerTool.replaceParagraphText(document.id, paragraphId, currentText, typingStyle),
      );
      if (!committed) {
        return;
      }
      const updatedDocument = this.requireDocument();
      await this.run(() => this.writerTool.mergeWithPrevious(updatedDocument.id, paragraphId));
    });
  }

  public replaceSelectionWithStyledRuns(
    paragraphId: string,
    startOffset: number,
    endOffset: number,
    runs: readonly WriterStyledRunInputView[],
    guard?: WriterClipboardEditGuard,
  ): Promise<void> {
    if (this.isReadOnly()) {
      return Promise.resolve();
    }

    const expectedDocumentId = this.repository.document()?.id;
    const insertedText = runs.map((run) => run.text).join("");
    const lines = guard === undefined ? [insertedText] : insertedText.split("\n");
    const multiline = lines.length > 1;
    const insertedLength = this.textOffsetTool.logicalLength(lines.at(-1) ?? "");

    return this.enqueue(async () => {
      const currentDocument = this.repository.document();
      if (currentDocument === null || currentDocument.id !== expectedDocumentId || this.isReadOnly() ||
          (guard !== undefined && !this.matchesClipboardGuard(currentDocument, paragraphId, guard))) {
        return;
      }
      const paragraph = currentDocument.paragraphs.find((item) => item.id === paragraphId);
      if (paragraph === undefined || startOffset < 0 || endOffset < startOffset ||
          endOffset > this.textOffsetTool.logicalLength(paragraph.plainText)) {
        this.repository.setError(ERROR_CODES.unknown);
        return;
      }
      const activeBefore = this.domSelectionTool.activeWriterParagraph?.();
      const result = await this.runDocument(() => guard === undefined
        ? this.writerTool.replaceRangeWithStyledRuns(
            currentDocument.id, paragraphId, startOffset, endOffset, runs,
          )
        : multiline
          ? this.writerTool.replaceRangeWithStyledRuns(
              currentDocument.id, paragraphId, startOffset, endOffset, runs, currentDocument.revision, true,
            )
          : this.writerTool.replaceRangeWithStyledRuns(
              currentDocument.id, paragraphId, startOffset, endOffset, runs, currentDocument.revision,
            ),
      );
      if (result !== null) {
        const sourceIndex = result.paragraphs.findIndex((item) => item.id === paragraphId);
        const target = sourceIndex < 0 ? undefined : result.paragraphs[sourceIndex + lines.length - 1];
        if (target === undefined) {
          this.repository.setError(ERROR_CODES.unknown);
          return;
        }
        const caretOffset = (multiline ? 0 : startOffset) + insertedLength;
        const nextSelection = {
          paragraphId: target.id,
          startOffset: caretOffset,
          endOffset: caretOffset,
        };
        this.repository.setSelection(nextSelection);
        if (multiline && activeBefore?.dataset.writerParagraphId === paragraphId &&
            this.domSelectionTool.activeWriterParagraph() === activeBefore) {
          await this.restoreSelectionAfterRender(nextSelection);
        }
      }
      this.repository.setTypingStyle(null);
    });
  }

  private matchesClipboardGuard(
    document: WriterDocumentView,
    paragraphId: string,
    guard: WriterClipboardEditGuard,
  ): boolean {
    if (document.id !== guard.documentId ||
        document.paragraphs.find((item) => item.id === paragraphId)?.plainText !== guard.paragraphText) {
      this.repository.setError(ERROR_CODES.unknown);
      return false;
    }
    return true;
  }

  public insertionStyle(
    paragraphId: string,
    offset: number,
  ): WriterCharacterStyleView {
    const paragraph = this.repository
      .document()
      ?.paragraphs.find((item) => item.id === paragraphId);
    return (
      this.repository.typingStyle() ??
      (paragraph === undefined ? null : this.styleAtCaret(paragraph, offset)) ?? {
        bold: false,
        italic: false,
        underline: false,
        fontFamily: DEFAULT_WRITER_FONT_FAMILY,
        fontSizeHalfPoints: DEFAULT_WRITER_FONT_SIZE_HALF_POINTS,
      }
    );
  }

  public toggleBold(): Promise<void> {
    const state = this.formatState();
    return this.applyCharacterStyle({ bold: !state.bold });
  }

  public toggleItalic(): Promise<void> {
    const state = this.formatState();
    return this.applyCharacterStyle({ italic: !state.italic });
  }

  public toggleUnderline(): Promise<void> {
    const state = this.formatState();
    return this.applyCharacterStyle({ underline: !state.underline });
  }

  public setFontFamily(fontFamily: string): Promise<void> {
    return this.applyCharacterStyle({ fontFamily });
  }

  public setFontSizeHalfPoints(fontSizeHalfPoints: number): Promise<void> {
    return this.applyCharacterStyle({ fontSizeHalfPoints });
  }

  public increaseFontSize(): Promise<void> {
    return this.stepFontSize("increase");
  }

  public decreaseFontSize(): Promise<void> {
    return this.stepFontSize("decrease");
  }

  public setParagraphAlignment(alignment: WriterTextAlignmentView): Promise<void> {
    if (this.isReadOnly()) {
      return Promise.resolve();
    }
    const selection = this.repository.selection();
    if (selection === null) {
      return Promise.resolve();
    }
    const activeEditor = this.domSelectionTool.activeWriterParagraph();
    const activeParagraphId = activeEditor?.dataset.writerParagraphId ?? null;
    const activeText = activeEditor === null ? null : this.domSelectionTool.plainText(activeEditor);
    const typingStyle = this.repository.typingStyle();

    return this.enqueue(async () => {
      let document = this.requireDocument();
      if (activeParagraphId === selection.paragraphId && activeText !== null) {
        const committed = await this.run(() =>
          this.writerTool.replaceParagraphText(
            document.id,
            selection.paragraphId,
            activeText,
            typingStyle,
          ),
        );
        if (!committed) {
          return;
        }
        document = this.requireDocument();
      }
      await this.run(() =>
        this.writerTool.applyParagraphAlignment(
          document.id,
          selection.paragraphId,
          alignment,
        ),
      );
    });
  }

  public formatState(): WriterFormatStateView {
    if (this.repository.fileSession()?.readOnly === true) {
      return EMPTY_FORMAT_STATE;
    }
    const document = this.repository.document();
    const selection = this.repository.selection();
    if (document === null || selection === null) {
      return EMPTY_FORMAT_STATE;
    }
    const paragraph = document.paragraphs.find((item) => item.id === selection.paragraphId);
    if (paragraph === undefined) {
      return EMPTY_FORMAT_STATE;
    }

    const hasRangeSelection = selection.startOffset !== selection.endOffset;
    if (!hasRangeSelection) {
      const style = this.repository.typingStyle() ?? this.styleAtCaret(paragraph, selection.startOffset);
      return {
        canFormat: style !== null,
        hasRangeSelection: false,
        bold: style?.bold ?? false,
        italic: style?.italic ?? false,
        underline: style?.underline ?? false,
        fontFamily: style?.fontFamily ?? DEFAULT_WRITER_FONT_FAMILY,
        fontSizeHalfPoints: style?.fontSizeHalfPoints ?? DEFAULT_WRITER_FONT_SIZE_HALF_POINTS,
        alignment: paragraph.style.alignment,
      };
    }

    const selectedRuns = this.selectedRuns(paragraph, selection);
    if (selectedRuns.length === 0) {
      return EMPTY_FORMAT_STATE;
    }
    const firstRun = selectedRuns[0];
    if (firstRun === undefined) {
      return EMPTY_FORMAT_STATE;
    }
    const first = firstRun.style;
    const sameFamily = selectedRuns.every((run) => run.style.fontFamily === first.fontFamily);
    const sameSize = selectedRuns.every(
      (run) => run.style.fontSizeHalfPoints === first.fontSizeHalfPoints,
    );
    return {
      canFormat: true,
      hasRangeSelection: true,
      bold: selectedRuns.every((run) => run.style.bold),
      italic: selectedRuns.every((run) => run.style.italic),
      underline: selectedRuns.every((run) => run.style.underline),
      fontFamily: sameFamily ? first.fontFamily : "",
      fontSizeHalfPoints: sameSize ? first.fontSizeHalfPoints : 0,
      alignment: paragraph.style.alignment,
    };
  }

  public undo(restoreEditorFocus = false): Promise<void> {
    return this.requestHistory("undo", restoreEditorFocus);
  }

  public redo(restoreEditorFocus = false): Promise<void> {
    return this.requestHistory("redo", restoreEditorFocus);
  }

  private requestHistory(direction: "undo" | "redo", restoreEditorFocus: boolean): Promise<void> {
    const expectedDocument = this.repository.document();
    if (expectedDocument === null || this.isReadOnly()) {
      return Promise.resolve();
    }

    // Toolbar and keyboard share the same queue boundary. Capture only once
    // for a rapid history sequence; subsequent requests must not reinsert
    // text from the pre-undo DOM.
    if (this.pendingHistoryRequests === 0 && this.activeEditorHasNewerText(expectedDocument)) {
      void this.flushFocusedParagraph();
    }
    this.pendingHistoryRequests += 1;
    this.repository.setTypingStyle(null);

    return this.enqueue(async () => {
      const document = this.repository.document();
      if (document === null || document.id !== expectedDocument.id || this.isReadOnly()) {
        return;
      }
      // Failed flush or newer typing: history must not remove a paragraph
      // containing an uncommitted draft, even if that editor lost focus.
      if (this.activeEditorHasNewerText(document) || this.hasUnacknowledgedMountedDraft(document)) {
        if (this.repository.status() !== "error") {
          this.repository.setError(ERROR_CODES.unknown);
        }
        return;
      }
      const previousSelection = this.repository.selection();
      this.repository.setSelection(null);
      this.repository.setTypingStyle(null);
      const result = await this.runDocument(() => direction === "undo"
        ? this.writerTool.undo(document.id)
        : this.writerTool.redo(document.id));
      if (
        this.repository.document()?.id !== document.id ||
        this.repository.selection() !== null
      ) {
        return;
      }
      const nextSelection = result === null
        ? previousSelection
        : this.selectionAfterHistory(document, result, previousSelection);
      this.repository.setSelection(nextSelection);
      if (restoreEditorFocus && nextSelection !== null &&
          this.domSelectionTool.canRestoreHistoryFocus(nextSelection.paragraphId)) {
        await this.restoreSelectionAfterRender(nextSelection);
      }
    }).finally(() => {
      this.pendingHistoryRequests -= 1;
    });
  }

  private selectionAfterHistory(
    before: WriterDocumentView,
    after: WriterDocumentView,
    selection: WriterSelectionView | null,
  ): WriterSelectionView | null {
    if (selection === null || before.id !== after.id) {
      return null;
    }
    const same = after.paragraphs.find((paragraph) => paragraph.id === selection.paragraphId);
    if (same !== undefined) {
      const length = this.textOffsetTool.logicalLength(same.plainText);
      return {
        ...selection,
        startOffset: Math.min(selection.startOffset, length),
        endOffset: Math.min(selection.endOffset, length),
      };
    }
    // Undoing a split can remove the focused paragraph. Prefer the last
    // surviving predecessor and its original end (the former split point).
    const index = before.paragraphs.findIndex((paragraph) => paragraph.id === selection.paragraphId);
    for (let position = index - 1; position >= 0; position -= 1) {
      const old = before.paragraphs[position]!;
      const surviving = after.paragraphs.find((paragraph) => paragraph.id === old.id);
      if (surviving !== undefined) {
        const offset = Math.min(
          this.textOffsetTool.logicalLength(old.plainText),
          this.textOffsetTool.logicalLength(surviving.plainText),
        );
        return { paragraphId: surviving.id, startOffset: offset, endOffset: offset };
      }
    }
    const fallback = after.paragraphs[Math.min(Math.max(index, 0), after.paragraphs.length - 1)];
    return fallback === undefined ? null : { paragraphId: fallback.id, startOffset: 0, endOffset: 0 };
  }

  private isReadOnly(): boolean {
    return this.repository.fileSession()?.readOnly === true;
  }

  private activeEditorHasNewerText(document: WriterDocumentView): boolean {
    const activeEditor = this.domSelectionTool.activeWriterParagraph();
    const activeParagraphId = activeEditor?.dataset.writerParagraphId ?? null;
    if (activeEditor === null || activeParagraphId === null) {
      return false;
    }

    const paragraph = document.paragraphs.find(
      (item) => item.id === activeParagraphId,
    );
    if (paragraph === undefined) {
      return false;
    }

    return this.domSelectionTool.plainText(activeEditor) !== paragraph.plainText;
  }

  private refreshLayoutEnvironment(): void {
    this.refreshPageLayout();
    const document = this.repository.document();
    this.repository.setFontResolutions(
      document === null ? [] : this.layoutService.resolveDocumentFonts(document),
    );
  }

  private refreshPageLayout(): void {
    const document = this.repository.document();
    this.repository.setPageLayout(
      document === null
        ? null
        : this.layoutService.pageLayout(document.pageSettings, this.repository.zoomPercent()),
    );
  }

  private async refreshFileSession(): Promise<void> {
    const document = this.repository.document();
    if (document === null || this.repository.filePath() === null) {
      this.repository.setFileSession(null);
      return;
    }
    this.repository.setFileSession(await this.writerTool.getFileSession(document.id));
  }

  private async clearCurrentRecoveryForDiscard(): Promise<void> {
    const document = this.repository.document();
    if (document === null || !this.repository.dirty()) {
      return;
    }
    try {
      await this.writerTool.clearDocumentRecovery(document.id);
    } catch (error: unknown) {
      this.repository.setRecoveryError(this.errorCode(error));
    }
  }

  private async prepareFileOperation(): Promise<boolean> {
    const expectedDocumentId = this.repository.document()?.id;
    await this.flushFocusedParagraph();
    await this.mutationQueue;
    const current = this.repository.document();
    if (current?.id !== expectedDocumentId) {
      return false;
    }
    // Same fail-closed boundary as history: a failed or superseded active
    // draft is not represented by the canonical document. Never mark that
    // older revision saved or replace it through a file command.
    if (current !== null && !this.isReadOnly() &&
        (this.activeEditorHasNewerText(current) || this.hasUnacknowledgedMountedDraft(current))) {
      if (this.repository.status() !== "error") {
        this.repository.setError(ERROR_CODES.unknown);
      }
      return false;
    }
    return true;
  }

  private async confirmDiscardIfNeeded(): Promise<boolean> {
    if (!this.repository.dirty()) {
      return true;
    }
    return this.fileDialogTool.confirmDiscard(
      this.language.text("unsavedChangesMessage"),
      this.language.text("unsavedChangesTitle"),
    );
  }

  private applyCharacterStyle(patch: WriterCharacterStylePatchView): Promise<void> {
    if (this.isReadOnly()) {
      return Promise.resolve();
    }
    const selection = this.repository.selection();
    const document = this.repository.document();
    if (selection === null || document === null) {
      return Promise.resolve();
    }
    const paragraph = document.paragraphs.find((item) => item.id === selection.paragraphId);
    if (paragraph === undefined) {
      return Promise.resolve();
    }

    if (selection.startOffset === selection.endOffset) {
      const base = this.repository.typingStyle() ?? this.styleAtCaret(paragraph, selection.startOffset);
      if (base !== null) {
        this.repository.setTypingStyle(this.patchStyle(base, patch));
      }
      return Promise.resolve();
    }

    const activeEditor = this.domSelectionTool.activeWriterParagraph();
    const activeParagraphId = activeEditor?.dataset.writerParagraphId ?? null;
    const activeText = activeEditor === null ? null : this.domSelectionTool.plainText(activeEditor);
    const typingStyle = this.repository.typingStyle();

    return this.enqueue(async () => {
      let currentDocument = this.requireDocument();
      if (activeParagraphId === selection.paragraphId && activeText !== null) {
        const committed = await this.run(() =>
          this.writerTool.replaceParagraphText(
            currentDocument.id,
            selection.paragraphId,
            activeText,
            typingStyle,
          ),
        );
        if (!committed) {
          return;
        }
        currentDocument = this.requireDocument();
      }

      await this.run(() =>
        this.writerTool.applyCharacterStyle(
          currentDocument.id,
          selection.paragraphId,
          selection.startOffset,
          selection.endOffset,
          patch,
        ),
      );
    });
  }

  private stepFontSize(direction: "increase" | "decrease"): Promise<void> {
    if (this.isReadOnly()) {
      return Promise.resolve();
    }

    const selection = this.repository.selection();
    const document = this.repository.document();
    if (selection === null || document === null) {
      return Promise.resolve();
    }
    const paragraph = document.paragraphs.find(
      (item) => item.id === selection.paragraphId,
    );
    if (paragraph === undefined) {
      return Promise.resolve();
    }

    if (selection.startOffset === selection.endOffset) {
      const style =
        this.repository.typingStyle() ??
        this.styleAtCaret(paragraph, selection.startOffset);
      if (style === null) {
        return Promise.resolve();
      }
      const targetSize = this.steppedFontSize(
        style.fontSizeHalfPoints,
        direction,
      );
      if (targetSize === style.fontSizeHalfPoints) {
        return Promise.resolve();
      }
      return this.applyCharacterStyle({ fontSizeHalfPoints: targetSize });
    }

    return this.stepSelectedRangeFontSizes(selection, direction);
  }

  private stepSelectedRangeFontSizes(
    selection: WriterSelectionView,
    direction: "increase" | "decrease",
  ): Promise<void> {
    const activeEditor = this.domSelectionTool.activeWriterParagraph();
    const activeParagraphId = activeEditor?.dataset.writerParagraphId ?? null;
    const activeText =
      activeEditor === null ? null : this.domSelectionTool.plainText(activeEditor);
    const typingStyle = this.repository.typingStyle();

    return this.enqueue(async () => {
      let currentDocument = this.requireDocument();
      if (activeParagraphId === selection.paragraphId && activeText !== null) {
        const committed = await this.run(() =>
          this.writerTool.replaceParagraphText(
            currentDocument.id,
            selection.paragraphId,
            activeText,
            typingStyle,
          ),
        );
        if (!committed) {
          return;
        }
        currentDocument = this.requireDocument();
      }

      const paragraph = currentDocument.paragraphs.find(
        (item) => item.id === selection.paragraphId,
      );
      if (paragraph === undefined) {
        return;
      }

      let cursor = 0;
      const patches: Array<{
        readonly startOffset: number;
        readonly endOffset: number;
        readonly fontSizeHalfPoints: number;
      }> = [];
      for (const run of paragraph.runs) {
        const runLength = this.textOffsetTool.logicalLength(run.text);
        const runStart = cursor;
        const runEnd = cursor + runLength;
        cursor = runEnd;

        const startOffset = Math.max(selection.startOffset, runStart);
        const endOffset = Math.min(selection.endOffset, runEnd);
        if (startOffset >= endOffset) {
          continue;
        }

        const targetSize = this.steppedFontSize(
          run.style.fontSizeHalfPoints,
          direction,
        );
        if (targetSize !== run.style.fontSizeHalfPoints) {
          patches.push({
            startOffset,
            endOffset,
            fontSizeHalfPoints: targetSize,
          });
        }
      }

      for (const patch of patches) {
        const changed = await this.run(() =>
          this.writerTool.applyCharacterStyle(
            currentDocument.id,
            selection.paragraphId,
            patch.startOffset,
            patch.endOffset,
            { fontSizeHalfPoints: patch.fontSizeHalfPoints },
          ),
        );
        if (!changed) {
          return;
        }
        currentDocument = this.requireDocument();
      }
    });
  }

  private steppedFontSize(
    currentSize: number,
    direction: "increase" | "decrease",
  ): number {
    const targetSize =
      direction === "increase"
        ? (WRITER_FONT_SIZES_HALF_POINTS.find((size) => size > currentSize) ??
          MAX_WRITER_FONT_SIZE_HALF_POINTS)
        : ([...WRITER_FONT_SIZES_HALF_POINTS]
            .reverse()
            .find((size) => size < currentSize) ??
          MIN_WRITER_FONT_SIZE_HALF_POINTS);

    return Math.min(
      MAX_WRITER_FONT_SIZE_HALF_POINTS,
      Math.max(MIN_WRITER_FONT_SIZE_HALF_POINTS, targetSize),
    );
  }

  private patchStyle(
    style: WriterCharacterStyleView,
    patch: WriterCharacterStylePatchView,
  ): WriterCharacterStyleView {
    return {
      bold: patch.bold ?? style.bold,
      italic: patch.italic ?? style.italic,
      underline: patch.underline ?? style.underline,
      fontFamily: patch.fontFamily ?? style.fontFamily,
      fontSizeHalfPoints: patch.fontSizeHalfPoints ?? style.fontSizeHalfPoints,
    };
  }

  private styleAtCaret(
    paragraph: WriterParagraphView,
    offset: number,
  ): WriterCharacterStyleView | null {
    let cursor = 0;
    for (const run of paragraph.runs) {
      const end = cursor + this.textOffsetTool.logicalLength(run.text);
      if (offset <= end) {
        return run.style;
      }
      cursor = end;
    }
    return paragraph.runs.at(-1)?.style ?? null;
  }

  private selectedRuns(paragraph: WriterParagraphView, selection: WriterSelectionView) {
    let cursor = 0;
    return paragraph.runs.filter((run) => {
      const length = this.textOffsetTool.logicalLength(run.text);
      const start = cursor;
      const end = cursor + length;
      cursor = end;
      return selection.startOffset < end && selection.endOffset > start;
    });
  }

  private enqueue(operation: () => Promise<void>): Promise<void> {
    const next = this.mutationQueue.then(operation, operation);
    this.mutationQueue = next.catch(() => undefined);
    return next;
  }

  private requireDocument(): WriterDocumentView {
    const document = this.repository.document();
    if (document === null) {
      throw new Error(ERROR_CODES.unknown);
    }
    return document;
  }

  private async run(operation: () => Promise<WriterDocumentView>): Promise<boolean> {
    return (await this.runDocument(operation)) !== null;
  }

  private async runDocument(
    operation: () => Promise<WriterDocumentView>,
  ): Promise<WriterDocumentView | null> {
    this.repository.setLoading();
    try {
      const document = await operation();
      this.repository.setDocument(document);
      this.refreshLayoutEnvironment();
      return document;
    } catch (error: unknown) {
      this.repository.setError(this.errorCode(error));
      return null;
    }
  }

  private restoreSelectionAfterRender(selection: WriterSelectionView): Promise<void> {
    return new Promise((resolve) => {
      queueMicrotask(() => {
        this.domSelectionTool.focusAndRestoreParagraphSelection(selection);
        resolve();
      });
    });
  }

  private async takeStartupFile(): Promise<string | null> {
    try {
      return await this.writerTool.takeStartupFile();
    } catch {
      return null;
    }
  }

  private async openNativePath(path: string, refreshRecentOnFailure = false): Promise<void> {
    this.repository.setSelection(null);
    this.repository.setTypingStyle(null);
    await this.enqueue(async () => {
      this.repository.setLoading();
      try {
        const result = await this.writerTool.openDocument(path);
        this.repository.setOpenedDocument(result);
        this.refreshLayoutEnvironment();
        await this.refreshFileSession();
        await this.recordRecentFile(result.path);
      } catch (error: unknown) {
        this.repository.setError(this.errorCode(error));
        if (refreshRecentOnFailure) {
          await this.refreshRecentFiles();
        }
      }
    });
  }

  private async refreshTemplates(): Promise<void> {
    try {
      this.repository.setTemplates(await this.writerTool.listTemplates());
    } catch {
      this.repository.setTemplates([]);
    }
  }

  private async refreshRecentFiles(): Promise<void> {
    try {
      this.repository.setRecentFiles(await this.writerTool.listRecentFiles());
    } catch (error: unknown) {
      this.repository.setRecentFilesError(this.errorCode(error));
    }
  }

  private async recordRecentFile(path: string): Promise<void> {
    try {
      this.repository.setRecentFiles(await this.writerTool.recordRecentFile(path));
    } catch (error: unknown) {
      this.repository.setRecentFilesError(this.errorCode(error));
    }
  }

  private errorCode(error: unknown): string {
    if (typeof error === "object" && error !== null && "code" in error) {
      return String((error as DesktopErrorView).code);
    }
    return ERROR_CODES.unknown;
  }
}
