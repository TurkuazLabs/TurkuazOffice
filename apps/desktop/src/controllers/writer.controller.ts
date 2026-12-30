// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/controllers/writer.controller.ts
// # 📌 Amac: Writer View requestlerini alip yalnizca WriterSessionService cagirir
// # 📌 Modul - FileType: Controller - TypeScript
// # Version: 0.2.4
// # Aciklama: File, recovery, DOCX, print, IME, clipboard, selection, typography, paragraph ve history requestleri icin ince Controller siniridir
// Bagimli Oldugu Katman: Controller -> Service

import type { ClipboardService } from "../services/clipboard.service";
import type { LanguagePreferenceService } from "../services/language-preference.service";
import type {
  KeyboardShortcutInput,
  KeyboardShortcutService,
} from "../services/keyboard-shortcut.service";
import type { WriterSessionService } from "../services/writer-session.service";
import type { WriterFindMatch } from "../tools/writer-find.tool";
import type { DesktopLocale } from "../config/localization";
import type { DesktopLocaleOption } from "../language/language-packs";
import type { WriterShortcutAction } from "../config/keyboard";
import type {
  JournalCandidateView,
  RecentFileView,
  WriterFormatStateView,
  WriterSelectionView,
  WriterStyledRunInputView,
  WriterPendingSplitInput,
  WriterRecoveryDraft,
  WriterTextAlignmentView,
  WriterTemplateView,
} from "../views/writer-types";

export class WriterController {
  public constructor(
    private readonly service: WriterSessionService,
    private readonly clipboardService: ClipboardService,
    private readonly languagePreferenceService: LanguagePreferenceService,
    private readonly keyboardShortcutService: KeyboardShortcutService,
  ) {}

  public locale(): DesktopLocale {
    return this.languagePreferenceService.locale();
  }

  public localeOptions(): readonly DesktopLocaleOption[] {
    return this.languagePreferenceService.options();
  }

  public setLocale(locale: string): void {
    this.languagePreferenceService.setLocale(locale);
  }

  public resolveKeyboardShortcut(
    input: KeyboardShortcutInput,
  ): WriterShortcutAction | null {
    return this.keyboardShortcutService.resolve(input);
  }

  public initializeSession(): Promise<void> {
    return this.service.initializeSession();
  }

  public registerRecoveryDraftFlusher(
    editor: HTMLElement,
    flush: () => WriterRecoveryDraft | null,
  ): () => void {
    return this.service.registerRecoveryDraftFlusher(editor, flush);
  }

  public autosaveRecovery(): Promise<void> {
    return this.service.autosaveRecovery();
  }

  public refreshJournalSegments(): Promise<void> {
    return this.service.refreshJournalSegments();
  }

  public prepareJournalRecovery(segmentId: string, expected: JournalCandidateView): Promise<void> {
    return this.service.prepareJournalRecovery(segmentId, expected);
  }

  public continueWithoutRecovery(): Promise<void> {
    return this.service.continueWithoutRecovery();
  }

  public recoverSnapshot(snapshotId: string): Promise<void> {
    return this.service.recoverSnapshot(snapshotId);
  }

  public compareRecoverySnapshot(snapshotId: string): Promise<void> {
    return this.service.compareRecoverySnapshot(snapshotId);
  }

  public closeRecoveryComparison(): void {
    this.service.closeRecoveryComparison();
  }

  public discardRecoverySnapshot(snapshotId: string): Promise<void> {
    return this.service.discardRecoverySnapshot(snapshotId);
  }

  public createDocument(): Promise<void> {
    return this.service.createDocument();
  }

  public templates(): readonly WriterTemplateView[] {
    return this.service.templates();
  }

  public createDocumentFromTemplate(templateId: string): Promise<void> {
    return this.service.createDocumentFromTemplate(templateId);
  }

  public openDocument(): Promise<void> {
    return this.service.openDocument();
  }

  public openRecentFile(path: string): Promise<void> {
    return this.service.openRecentFile(path);
  }

  public recentFiles(): readonly RecentFileView[] {
    return this.service.recentFiles();
  }

  public prepareWindowClose(): Promise<boolean> {
    return this.service.prepareWindowClose();
  }

  public cancelWindowClose(): void {
    this.service.cancelWindowClose();
  }

  public saveDocument(): Promise<void> {
    return this.service.saveDocument();
  }

  public importDocx(): Promise<void> {
    return this.service.importDocx();
  }

  public exportDocx(): Promise<void> {
    return this.service.exportDocx();
  }

  public exportPdf(): Promise<void> {
    return this.service.exportPdf();
  }

  public saveDocumentAs(): Promise<void> {
    return this.service.saveDocumentAs();
  }

  public openPrintPreview(): Promise<void> {
    return this.service.openPrintPreview();
  }

  public closePrintPreview(): void {
    this.service.closePrintPreview();
  }

  public printDocument(): Promise<void> {
    return this.service.printDocument();
  }

  public pollExternalChange(): Promise<void> {
    return this.service.pollExternalChange();
  }

  public reloadFromDisk(): Promise<void> {
    return this.service.reloadFromDisk();
  }

  public keepLocalVersion(): Promise<void> {
    return this.service.keepLocalVersion();
  }

  public zoomIn(): void {
    this.service.zoomIn();
  }

  public zoomOut(): void {
    this.service.zoomOut();
  }

  public resetZoom(): void {
    this.service.resetZoom();
  }

  public captureSelection(paragraphId: string, editor: HTMLElement): WriterSelectionView | null {
    return this.service.captureSelection(paragraphId, editor);
  }

  public restoreSelection(paragraphId: string, editor: HTMLElement): boolean {
    return this.service.restoreSelection(paragraphId, editor);
  }

  public restoreSessionSelection(): boolean {
    return this.service.restoreSessionSelection();
  }

  public canReplaceFoundMatch(): boolean {
    return this.service.canReplaceFoundMatch();
  }

  public replaceFoundMatch(
    match: WriterFindMatch,
    query: string,
    replacement: string,
    locale: string,
  ): Promise<boolean> {
    return this.service.replaceFoundMatch(match, query, replacement, locale);
  }

  public canReplaceAllFoundMatches(query: string, replacement: string, locale: string): boolean {
    return this.service.canReplaceAllFoundMatches(query, replacement, locale);
  }

  public replaceAllFoundMatches(query: string, replacement: string, locale: string): Promise<boolean> {
    return this.service.replaceAllFoundMatches(query, replacement, locale);
  }

  public findMatches(query: string, locale: string): readonly WriterFindMatch[] {
    return this.service.findMatches(query, locale);
  }

  public focusFindMatch(match: WriterFindMatch): boolean {
    return this.service.focusFindMatch(match);
  }


  public clearTypingStyle(): void {
    this.service.clearTypingStyle();
  }

  public flushFocusedParagraph(): Promise<void> {
    return this.service.flushFocusedParagraph();
  }

  public isCaretAtParagraphStart(paragraphId: string, editor: HTMLElement): boolean {
    return this.service.isCaretAtParagraphStart(paragraphId, editor);
  }

  public moveCaretVerticallyFromEditor(
    paragraphId: string,
    editor: HTMLElement,
    direction: "up" | "down",
  ): boolean {
    return this.service.moveCaretVerticallyFromEditor(paragraphId, editor, direction);
  }

  public commitParagraphFromEditor(
    paragraphId: string,
    editor: HTMLElement,
    typingGroup?: string,
  ): Promise<void> {
    return this.service.commitParagraphFromEditor(paragraphId, editor, typingGroup);
  }

  public loadImageAssetUrl(documentId: string, assetId: string): Promise<string> {
    return this.service.loadImageAssetUrl(documentId, assetId);
  }

  public releaseImageAssetUrl(url: string): void {
    this.service.releaseImageAssetUrl(url);
  }

  public insertImageData(
    afterParagraphId: string,
    mediaType: string,
    data: readonly number[],
    altText = "",
  ): Promise<void> {
    return this.service.insertImageData(afterParagraphId, mediaType, data, altText);
  }

  public splitParagraphFromEditor(
    paragraphId: string,
    editor: HTMLElement,
    pendingInput: WriterPendingSplitInput[] = [],
  ): Promise<void> {
    return this.service.splitParagraphFromEditor(paragraphId, editor, pendingInput);
  }

  public mergeWithPreviousFromEditor(paragraphId: string, editor: HTMLElement): Promise<void> {
    return this.service.mergeWithPreviousFromEditor(paragraphId, editor);
  }

  public replaceSelectionWithStyledRuns(
    paragraphId: string,
    startOffset: number,
    endOffset: number,
    runs: readonly WriterStyledRunInputView[],
  ): Promise<void> {
    return this.service.replaceSelectionWithStyledRuns(
      paragraphId,
      startOffset,
      endOffset,
      runs,
    );
  }

  public typeOverCrossParagraphSelection(pendingText: string[]): Promise<void> | null {
    return this.service.typeOverCrossParagraphSelection(pendingText);
  }

  public hasCrossParagraphSelection(): boolean {
    return this.service.readCrossParagraphSelection() !== null;
  }

  public extendHorizontalSelection(direction: "left" | "right", byWord = false): boolean {
    return this.service.extendHorizontalSelection(direction, byWord);
  }

  public extendVerticalSelection(direction: "up" | "down"): boolean {
    return this.service.extendVerticalSelection(direction);
  }

  public selectDocumentText(): boolean {
    return this.service.selectDocumentText();
  }

  public deleteCrossParagraphSelection(): boolean {
    const slices = this.service.readCrossParagraphSelection();
    if (slices === null) {
      return false;
    }
    void this.service.deleteCrossParagraphSelection(slices);
    return true;
  }

  public pasteCrossParagraphSelection(event: ClipboardEvent): boolean {
    return this.clipboardService.pasteCrossParagraphSelection(event);
  }

  public cutCrossParagraphSelection(event: ClipboardEvent): boolean {
    return this.clipboardService.cutCrossParagraphSelection(event);
  }

  public copyCrossParagraphSelection(event: ClipboardEvent): boolean {
    return this.clipboardService.copyCrossParagraphSelection(event);
  }

  public copySelection(
    paragraphId: string,
    editor: HTMLElement,
    event: ClipboardEvent,
  ): void {
    this.clipboardService.copySelection(paragraphId, editor, event);
  }

  public cutSelection(
    paragraphId: string,
    editor: HTMLElement,
    event: ClipboardEvent,
  ): Promise<void> {
    return this.clipboardService.cutSelection(paragraphId, editor, event);
  }

  public pasteSelection(
    paragraphId: string,
    editor: HTMLElement,
    event: ClipboardEvent,
  ): Promise<void> {
    return this.clipboardService.pasteSelection(paragraphId, editor, event);
  }

  public toggleBold(): Promise<void> {
    return this.service.toggleBold();
  }

  public toggleItalic(): Promise<void> {
    return this.service.toggleItalic();
  }

  public toggleUnderline(): Promise<void> {
    return this.service.toggleUnderline();
  }

  public setFontFamily(fontFamily: string): Promise<void> {
    return this.service.setFontFamily(fontFamily);
  }

  public setFontSizeHalfPoints(fontSizeHalfPoints: number): Promise<void> {
    return this.service.setFontSizeHalfPoints(fontSizeHalfPoints);
  }

  public increaseFontSize(): Promise<void> {
    return this.service.increaseFontSize();
  }

  public decreaseFontSize(): Promise<void> {
    return this.service.decreaseFontSize();
  }

  public setParagraphAlignment(alignment: WriterTextAlignmentView): Promise<void> {
    return this.service.setParagraphAlignment(alignment);
  }

  public formatState(): WriterFormatStateView {
    return this.service.formatState();
  }

  public undo(restoreEditorFocus = false): Promise<void> {
    return this.service.undo(restoreEditorFocus);
  }

  public redo(restoreEditorFocus = false): Promise<void> {
    return this.service.redo(restoreEditorFocus);
  }
}
