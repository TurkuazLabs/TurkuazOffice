// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/views/writer-shell.tsx
// # 📌 Amac: Turkuaz Office Desktop Writer ana pencere kompozisyonunu render eder
// # 📌 Modul - FileType: View - TSX
// # Version: 0.12.0
// Office quick actions and themes revision: 0.13.1 (shared milestone unchanged)
// Writer recovery revision: P0.45 (shared module contract unchanged)
// # Aciklama: Modul secici, ribbon, rich-text page, loading/error ve statusbar View'larini birlestirir
// Bagimli Oldugu Katman: View -> Controller -> Repo -> Language

import { createSignal, Match, onCleanup, onMount, Show, Switch } from "solid-js";

import { WRITER_PARAGRAPH_MARKER_VALUE, WRITER_PARAGRAPH_SELECTOR } from "../config/dom-contract";
import { KEYBOARD_KEYS, KEYBOARD_MODIFIER_STATES, WRITER_SHORTCUT_ACTIONS, WRITER_ARIA_SHORTCUTS, WRITER_SHORTCUT_HINTS } from "../config/keyboard";
import { WRITER_AUTOSAVE_INTERVAL_MS, WRITER_EXTERNAL_CHANGE_POLL_MS } from "../config/runtime-config";
import type { WriterController } from "../controllers/writer.controller";
import type { LanguageService } from "../language/language-service";
import type { WriterSessionRepository } from "../repositories/writer-session.repository";
import { shortcutBelongsToOtherTextControl } from "../tools/shortcut-focus.tool";
import { WriterPage } from "./writer-page";
import { WriterPrintPreview } from "./writer-print-preview";
import { WriterDocxCompatibilityBanner } from "./writer-docx-compatibility-banner";
import { WriterFileProtectionBanner } from "./writer-file-protection-banner";
import { WriterFindBar } from "./writer-find-bar";
import type { ThemePreferenceService } from "../services/theme-preference.service";
import { SuiteTitlebar } from "./suite-titlebar";
import { SuiteQuickActions, type SuiteQuickAction } from "./suite-quick-actions";
import { WriterStatusbar } from "./writer-statusbar";
import { WriterRecoveryPanel } from "./writer-recovery-panel";
import { WriterRibbon } from "./writer-ribbon";

interface WriterShellProps {
  readonly controller: WriterController;
  readonly repository: WriterSessionRepository;
  readonly language: LanguageService;
  readonly theme?: ThemePreferenceService;
  readonly onHome?: () => void;
}

export function WriterShell(props: WriterShellProps) {
  const [findOpen, setFindOpen] = createSignal(false);
  const [unappliedRangeText, setUnappliedRangeText] = createSignal("");
  let pendingRangeTyping: { readonly editor: Element; readonly text: string[] } | null = null;
  let disposed = false;
  let findInput: HTMLInputElement | undefined;

  const openFind = async (): Promise<void> => {
    await props.controller.flushFocusedParagraph();
    setFindOpen(true);
    queueMicrotask(() => findInput?.focus());
  };

  const closeFind = (): void => {
    setFindOpen(false);
    queueMicrotask(() => props.controller.restoreSessionSelection());
  };

  const commitFocusedParagraph = () => {
    const activeElement = document.activeElement;
    if (
      activeElement instanceof HTMLElement &&
      activeElement.dataset.writerParagraph === WRITER_PARAGRAPH_MARKER_VALUE
    ) {
      activeElement.blur();
      return true;
    }
    return false;
  };

  const onShortcut = (event: KeyboardEvent) => {
    const action = props.controller.resolveKeyboardShortcut({
      key: event.key,
      ctrlKey: event.ctrlKey,
      metaKey: event.metaKey,
      altKey: event.altKey,
      altGraphKey: event.getModifierState(KEYBOARD_MODIFIER_STATES.altGraph),
      shiftKey: event.shiftKey,
      isComposing: event.isComposing,
      printPreviewOpen: props.repository.printPreviewLayout() !== null,
      recoveryBlocking: props.repository.recoveryBlocking(),
    });
    if (action === null) {
      return;
    }

    // Document-wide file commands keep working even when a form control is focused.
    // Text-editing and formatting commands belong to the focused input instead.
    if (
      shortcutBelongsToOtherTextControl(event.target, WRITER_PARAGRAPH_SELECTOR) &&
      action !== WRITER_SHORTCUT_ACTIONS.closePrintPreview &&
      action !== WRITER_SHORTCUT_ACTIONS.print &&
      action !== WRITER_SHORTCUT_ACTIONS.printPreview &&
      action !== WRITER_SHORTCUT_ACTIONS.newDocument &&
      action !== WRITER_SHORTCUT_ACTIONS.open &&
      action !== WRITER_SHORTCUT_ACTIONS.save &&
      action !== WRITER_SHORTCUT_ACTIONS.saveAs &&
      action !== WRITER_SHORTCUT_ACTIONS.find
    ) {
      return;
    }

    if (action === WRITER_SHORTCUT_ACTIONS.selectAll) {
      if (props.controller.selectDocumentText()) {
        event.preventDefault();
      }
      return;
    }

    event.preventDefault();
    switch (action) {
      case WRITER_SHORTCUT_ACTIONS.closePrintPreview:
        props.controller.closePrintPreview();
        return;
      case WRITER_SHORTCUT_ACTIONS.print:
        void props.controller.printDocument();
        return;
      case WRITER_SHORTCUT_ACTIONS.zoomIn:
        props.controller.zoomIn();
        return;
      case WRITER_SHORTCUT_ACTIONS.zoomOut:
        props.controller.zoomOut();
        return;
      case WRITER_SHORTCUT_ACTIONS.zoomReset:
        props.controller.resetZoom();
        return;
      case WRITER_SHORTCUT_ACTIONS.undo:
        void props.controller.undo(commitFocusedParagraph());
        return;
      case WRITER_SHORTCUT_ACTIONS.redo:
        void props.controller.redo(commitFocusedParagraph());
        return;
      case WRITER_SHORTCUT_ACTIONS.newDocument:
        void props.controller.createDocument();
        return;
      case WRITER_SHORTCUT_ACTIONS.open:
        void props.controller.openDocument();
        return;
      case WRITER_SHORTCUT_ACTIONS.printPreview:
        void props.controller.openPrintPreview();
        return;
      case WRITER_SHORTCUT_ACTIONS.saveAs:
        void props.controller.saveDocumentAs();
        return;
      case WRITER_SHORTCUT_ACTIONS.save:
        void props.controller.saveDocument();
        return;
      case WRITER_SHORTCUT_ACTIONS.find:
        void openFind();
        return;
      case WRITER_SHORTCUT_ACTIONS.bold:
        void props.controller.toggleBold();
        return;
      case WRITER_SHORTCUT_ACTIONS.italic:
        void props.controller.toggleItalic();
        return;
      case WRITER_SHORTCUT_ACTIONS.underline:
        void props.controller.toggleUnderline();
        return;
      case WRITER_SHORTCUT_ACTIONS.alignLeft:
        void props.controller.setParagraphAlignment("left");
        return;
      case WRITER_SHORTCUT_ACTIONS.alignCenter:
        void props.controller.setParagraphAlignment("center");
        return;
      case WRITER_SHORTCUT_ACTIONS.alignRight:
        void props.controller.setParagraphAlignment("right");
        return;
      case WRITER_SHORTCUT_ACTIONS.alignJustify:
        void props.controller.setParagraphAlignment("justify");
        return;
      case WRITER_SHORTCUT_ACTIONS.increaseFontSize:
        void props.controller.increaseFontSize();
        return;
      case WRITER_SHORTCUT_ACTIONS.decreaseFontSize:
        void props.controller.decreaseFontSize();
        return;
    }
  };

  let autosaveTimer: ReturnType<typeof setInterval> | undefined;
  let externalChangeTimer: ReturnType<typeof setInterval> | undefined;

  const onDocumentCopy = (event: ClipboardEvent) => {
    if (event.defaultPrevented ||
        shortcutBelongsToOtherTextControl(event.target, WRITER_PARAGRAPH_SELECTOR) ||
        shortcutBelongsToOtherTextControl(document.activeElement, WRITER_PARAGRAPH_SELECTOR)) {
      return;
    }
    if (props.controller.copyCrossParagraphSelection(event)) {
      event.stopPropagation();
    }
  };

  const onDocumentCut = (event: ClipboardEvent) => {
    if (event.defaultPrevented ||
        shortcutBelongsToOtherTextControl(event.target, WRITER_PARAGRAPH_SELECTOR) ||
        shortcutBelongsToOtherTextControl(document.activeElement, WRITER_PARAGRAPH_SELECTOR)) {
      return;
    }
    if (pendingRangeTyping !== null && document.activeElement === pendingRangeTyping.editor) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (props.controller.cutCrossParagraphSelection(event)) {
      event.stopPropagation();
    }
  };

  const onDocumentPaste = (event: ClipboardEvent) => {
    if (event.defaultPrevented ||
        shortcutBelongsToOtherTextControl(event.target, WRITER_PARAGRAPH_SELECTOR) ||
        shortcutBelongsToOtherTextControl(document.activeElement, WRITER_PARAGRAPH_SELECTOR)) {
      return;
    }
    if (pendingRangeTyping !== null && document.activeElement === pendingRangeTyping.editor) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (props.controller.pasteCrossParagraphSelection(event)) {
      event.stopPropagation();
    }
  };

  const onShiftSelection = (event: KeyboardEvent) => {
    const horizontal = event.key === KEYBOARD_KEYS.arrowLeft || event.key === KEYBOARD_KEYS.arrowRight;
    const vertical = event.key === KEYBOARD_KEYS.arrowUp || event.key === KEYBOARD_KEYS.arrowDown;
    if (event.defaultPrevented || event.isComposing || !event.shiftKey ||
        event.metaKey || event.altKey || event.getModifierState(KEYBOARD_MODIFIER_STATES.altGraph) ||
        (!horizontal && !vertical) || (vertical && event.ctrlKey) ||
        shortcutBelongsToOtherTextControl(event.target, WRITER_PARAGRAPH_SELECTOR) ||
        shortcutBelongsToOtherTextControl(document.activeElement, WRITER_PARAGRAPH_SELECTOR)) {
      return;
    }
    if (pendingRangeTyping !== null && document.activeElement === pendingRangeTyping.editor) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    const handled = event.key === KEYBOARD_KEYS.arrowUp || event.key === KEYBOARD_KEYS.arrowDown
      ? props.controller.extendVerticalSelection(event.key === KEYBOARD_KEYS.arrowUp ? "up" : "down")
      : props.controller.extendHorizontalSelection(
        event.key === KEYBOARD_KEYS.arrowLeft ? "left" : "right", event.ctrlKey,
      );
    if (handled) {
      event.preventDefault();
      event.stopPropagation();
    }
  };

  const onRangeDelete = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.isComposing || event.ctrlKey || event.metaKey ||
        event.altKey || event.shiftKey ||
        (event.key !== KEYBOARD_KEYS.delete && event.key !== KEYBOARD_KEYS.backspace &&
          event.key !== KEYBOARD_KEYS.enter) ||
        shortcutBelongsToOtherTextControl(event.target, WRITER_PARAGRAPH_SELECTOR) ||
        shortcutBelongsToOtherTextControl(document.activeElement, WRITER_PARAGRAPH_SELECTOR)) {
      return;
    }
    if (pendingRangeTyping !== null && document.activeElement === pendingRangeTyping.editor) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    const handled = event.key === KEYBOARD_KEYS.enter
      ? props.controller.hasCrossParagraphSelection()
      : props.controller.deleteCrossParagraphSelection();
    if (handled) {
      event.preventDefault();
      event.stopPropagation();
    }
  };

  const onCrossRangeBeforeInput = (event: InputEvent) => {
    if (event.defaultPrevented || !event.cancelable ||
        shortcutBelongsToOtherTextControl(event.target, WRITER_PARAGRAPH_SELECTOR) ||
        shortcutBelongsToOtherTextControl(document.activeElement, WRITER_PARAGRAPH_SELECTOR)) {
      return;
    }
    const active = document.activeElement;
    const ordinaryText = event.inputType === "insertText" && !event.isComposing &&
      typeof event.data === "string" && event.data.length > 0 && !/[\r\n]/u.test(event.data);
    if (pendingRangeTyping !== null && active === pendingRangeTyping.editor) {
      event.preventDefault();
      event.stopPropagation();
      if (ordinaryText && event.data !== null) {
        pendingRangeTyping.text.push(event.data);
      }
      return;
    }
    if (!props.controller.hasCrossParagraphSelection()) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (!ordinaryText || event.data === null || active === null ||
        props.repository.fileSession()?.readOnly === true) {
      return;
    }
    if (pendingRangeTyping !== null) {
      setUnappliedRangeText((previous) => previous + event.data);
      return;
    }
    const batch = { editor: active, text: [event.data] };
    const operation = props.controller.typeOverCrossParagraphSelection(batch.text);
    if (operation === null) {
      setUnappliedRangeText((previous) => previous + batch.text.join(""));
      return;
    }
    pendingRangeTyping = batch;
    void operation.catch(() => undefined).finally(() => {
      if (pendingRangeTyping === batch) {
        pendingRangeTyping = null;
      }
      if (!disposed && batch.text.length > 0) {
        setUnappliedRangeText((previous) => previous + batch.text.join(""));
      }
    });
  };

  onMount(() => {
    window.addEventListener("keydown", onShortcut);
    document.addEventListener("beforeinput", onCrossRangeBeforeInput, true);
    document.addEventListener("keydown", onRangeDelete, true);
    document.addEventListener("keydown", onShiftSelection, true);
    document.addEventListener("cut", onDocumentCut, true);
    document.addEventListener("paste", onDocumentPaste, true);
    document.addEventListener("copy", onDocumentCopy, true);
    void props.controller.initializeSession();
    autosaveTimer = setInterval(() => {
      void props.controller.autosaveRecovery();
    }, WRITER_AUTOSAVE_INTERVAL_MS);
    externalChangeTimer = setInterval(() => {
      void props.controller.pollExternalChange();
    }, WRITER_EXTERNAL_CHANGE_POLL_MS);
  });

  onCleanup(() => {
    disposed = true;
    window.removeEventListener("keydown", onShortcut);
    document.removeEventListener("copy", onDocumentCopy, true);
    document.removeEventListener("cut", onDocumentCut, true);
    document.removeEventListener("paste", onDocumentPaste, true);
    document.removeEventListener("keydown", onRangeDelete, true);
    document.removeEventListener("keydown", onShiftSelection, true);
    document.removeEventListener("beforeinput", onCrossRangeBeforeInput, true);
    if (autosaveTimer !== undefined) {
      clearInterval(autosaveTimer);
    }
    if (externalChangeTimer !== undefined) {
      clearInterval(externalChangeTimer);
    }
  });

  const formatState = () => props.controller.formatState();

  const statusText = () => {
    const status = props.repository.status();
    if (status === "loading") {
      return props.language.text("writerLoading");
    }
    if (status === "error") {
      return `${props.language.text("writerError")}: ${props.repository.errorCode() ?? "-"}`;
    }
    return props.language.text("writerReady");
  };

  const quickFileBusy = () => props.repository.status() === "loading" ||
    props.repository.recoveryBlocking() || props.repository.printPreviewLayout() !== null;
  const quickDocumentBusy = () => quickFileBusy() || props.repository.document() === null;
  const quickActions: readonly (readonly SuiteQuickAction[])[] = [
    [
      { icon: "new", label: "newDocument", shortcut: WRITER_ARIA_SHORTCUTS.newDocument, shortcutHint: WRITER_SHORTCUT_HINTS.newDocument, disabled: quickFileBusy, onAction: () => void props.controller.createDocument() },
      { icon: "open", label: "open", shortcut: WRITER_ARIA_SHORTCUTS.open, shortcutHint: WRITER_SHORTCUT_HINTS.open, disabled: quickFileBusy, onAction: () => void props.controller.openDocument() },
      { icon: "save", label: "save", shortcut: WRITER_ARIA_SHORTCUTS.save, shortcutHint: WRITER_SHORTCUT_HINTS.save, disabled: quickDocumentBusy, onAction: () => void props.controller.saveDocument() },
      { icon: "saveAs", label: "saveAs", shortcut: WRITER_ARIA_SHORTCUTS.saveAs, shortcutHint: WRITER_SHORTCUT_HINTS.saveAs, disabled: quickDocumentBusy, onAction: () => void props.controller.saveDocumentAs() },
    ],
    [
      { icon: "preview", label: "printPreviewTitle", shortcut: WRITER_ARIA_SHORTCUTS.printPreview, shortcutHint: WRITER_SHORTCUT_HINTS.printPreview, disabled: quickDocumentBusy, onAction: () => void props.controller.openPrintPreview() },
      { icon: "print", label: "print", shortcut: WRITER_ARIA_SHORTCUTS.print, shortcutHint: WRITER_SHORTCUT_HINTS.print, disabled: quickDocumentBusy, onAction: () => void props.controller.printDocument() },
      { icon: "pdf", label: "exportPdf", disabled: quickDocumentBusy, onAction: () => void props.controller.exportPdf() },
    ],
    [
      { icon: "undo", label: "undo", shortcut: WRITER_ARIA_SHORTCUTS.undo, shortcutHint: WRITER_SHORTCUT_HINTS.undo, disabled: quickDocumentBusy, onAction: () => void props.controller.undo() },
      { icon: "redo", label: "redo", shortcut: WRITER_ARIA_SHORTCUTS.redo, shortcutHint: WRITER_SHORTCUT_HINTS.redo, disabled: quickDocumentBusy, onAction: () => void props.controller.redo() },
    ],
    [
      { icon: "find", label: "writerFind", shortcut: WRITER_ARIA_SHORTCUTS.find, shortcutHint: WRITER_SHORTCUT_HINTS.find, disabled: quickDocumentBusy, onAction: () => void openFind() },
    ],
  ];

  return (
    <div class="office-shell office-shell--writer office-shell--quick-actions">
      <SuiteTitlebar
        moduleIcon="writer"
        moduleName={props.language.text("writerModule")}
        theme={props.theme}
        documentName={props.repository.filePath() ?? props.language.text("untitledDocument")}
        language={props.language}
        onHome={props.onHome}
      />
      <div class="suite-work-area">
        <SuiteQuickActions language={props.language} groups={quickActions} />
        <div class="suite-work-content">
      <div class="office-command-area">
        <Show when={!props.repository.recoveryBlocking()}>
          <WriterRibbon controller={props.controller} language={props.language} onFind={() => void openFind()} />
        </Show>
        <WriterFileProtectionBanner
          controller={props.controller}
          repository={props.repository}
          language={props.language}
        />
        <WriterDocxCompatibilityBanner
          features={props.repository.docxCompatibilityFeatures()}
          language={props.language}
        />
        <Show when={findOpen() && props.repository.document() !== null}>
          <WriterFindBar
            controller={props.controller}
            language={props.language}
            onClose={closeFind}
            inputRef={(element) => { findInput = element; }}
          />
        </Show>
        <Show when={unappliedRangeText() !== ""}>
          <div role="alert">
            <span>{props.language.text("writerError")}</span>
            <textarea readOnly aria-label={props.language.text("writerError")} value={unappliedRangeText()} />
          </div>
        </Show>
      </div>
      <Switch>
        <Match when={props.repository.recoveryBlocking()}>
          <WriterRecoveryPanel
            controller={props.controller}
            repository={props.repository}
            language={props.language}
          />
        </Match>
        <Match when={props.repository.document() !== null && props.repository.pageLayout() !== null}>
          <div class="writer-editor-layout">
            <aside class="writer-pages-panel" aria-label={props.language.text("writerPages")}>
              <div class="writer-panel__header">
                <strong>{props.language.text("writerPages")}</strong>
                <span aria-hidden="true">«</span>
              </div>
              <div class="writer-page-thumbnail-wrap" aria-current="page">
                <div class="writer-page-thumbnail" aria-hidden="true">
                  <span />
                  <span />
                  <span />
                  <span class="writer-page-thumbnail__accent" />
                  <span />
                  <span />
                </div>
                <span>{props.language.text("writerPageOne")}</span>
              </div>
            </aside>

            <WriterPage
              document={props.repository.document()!}
              controller={props.controller}
              language={props.language}
              ariaLabel={props.language.text("documentAreaLabel")}
              readOnly={props.repository.fileSession()?.readOnly === true}
              layout={props.repository.pageLayout()!}
              fontResolutions={props.repository.fontResolutions()}
            />

            <aside class="writer-properties-panel" aria-label={props.language.text("writerProperties")}>
              <div class="writer-panel__header">
                <strong>{props.language.text("writerProperties")}</strong>
              </div>

              <section class="writer-properties-panel__section">
                <h3>{props.language.text("fontGroup")}</h3>
                <div class="writer-properties-panel__value">
                  <span>{props.language.text("fontFamily")}</span>
                  <strong>{formatState().fontFamily || "-"}</strong>
                </div>
                <div class="writer-properties-panel__value">
                  <span>{props.language.text("fontSize")}</span>
                  <strong>
                    {formatState().fontSizeHalfPoints > 0
                      ? formatState().fontSizeHalfPoints / 2
                      : "-"}
                  </strong>
                </div>
                <div class="writer-properties-panel__format-row">
                  <button
                    type="button"
                    class="toolbar-button toolbar-button--format"
                    aria-label={props.language.text("bold")}
                    aria-pressed={formatState().bold}
                    disabled={!formatState().canFormat}
                    onClick={() => void props.controller.toggleBold()}
                  >
                    {props.language.text("boldShort")}
                  </button>
                  <button
                    type="button"
                    class="toolbar-button toolbar-button--format toolbar-button--italic"
                    aria-label={props.language.text("italic")}
                    aria-pressed={formatState().italic}
                    disabled={!formatState().canFormat}
                    onClick={() => void props.controller.toggleItalic()}
                  >
                    {props.language.text("italicShort")}
                  </button>
                  <button
                    type="button"
                    class="toolbar-button toolbar-button--format toolbar-button--underline"
                    aria-label={props.language.text("underline")}
                    aria-pressed={formatState().underline}
                    disabled={!formatState().canFormat}
                    onClick={() => void props.controller.toggleUnderline()}
                  >
                    {props.language.text("underlineShort")}
                  </button>
                </div>
              </section>

              <section class="writer-properties-panel__section">
                <h3>{props.language.text("paragraphGroup")}</h3>
                <div class="writer-properties-panel__format-row">
                  <button
                    type="button"
                    class="toolbar-button toolbar-button--format"
                    aria-label={props.language.text("alignLeft")}
                    aria-pressed={formatState().alignment === "left"}
                    disabled={!formatState().canFormat}
                    onClick={() => void props.controller.setParagraphAlignment("left")}
                  >
                    {props.language.text("alignLeftShort")}
                  </button>
                  <button
                    type="button"
                    class="toolbar-button toolbar-button--format"
                    aria-label={props.language.text("alignCenter")}
                    aria-pressed={formatState().alignment === "center"}
                    disabled={!formatState().canFormat}
                    onClick={() => void props.controller.setParagraphAlignment("center")}
                  >
                    {props.language.text("alignCenterShort")}
                  </button>
                  <button
                    type="button"
                    class="toolbar-button toolbar-button--format"
                    aria-label={props.language.text("alignRight")}
                    aria-pressed={formatState().alignment === "right"}
                    disabled={!formatState().canFormat}
                    onClick={() => void props.controller.setParagraphAlignment("right")}
                  >
                    {props.language.text("alignRightShort")}
                  </button>
                  <button
                    type="button"
                    class="toolbar-button toolbar-button--format"
                    aria-label={props.language.text("alignJustify")}
                    aria-pressed={formatState().alignment === "justify"}
                    disabled={!formatState().canFormat}
                    onClick={() => void props.controller.setParagraphAlignment("justify")}
                  >
                    {props.language.text("alignJustifyShort")}
                  </button>
                </div>
              </section>

              <section class="writer-properties-panel__section">
                <h3>{props.language.text("writerDocumentInfo")}</h3>
                <dl class="writer-properties-panel__facts">
                  <div>
                    <dt>{props.language.text("paragraphs")}</dt>
                    <dd>{props.repository.document()!.paragraphs.length}</dd>
                  </div>
                  <div>
                    <dt>{props.language.text("revision")}</dt>
                    <dd>{props.repository.document()!.revision}</dd>
                  </div>
                </dl>
              </section>
            </aside>
          </div>
        </Match>
        <Match when={props.repository.status() === "error"}>
          <main class="writer-workspace writer-workspace--message" role="alert">
            {statusText()}
          </main>
        </Match>
        <Match when={true}>
          <main class="writer-workspace writer-workspace--message" aria-live="polite">
            {props.language.text("writerLoading")}
          </main>
        </Match>
      </Switch>
        </div>
      </div>
      <WriterStatusbar
        controller={props.controller}
        document={props.repository.document()}
        language={props.language}
        statusText={statusText()}
        filePath={props.repository.filePath()}
        dirty={props.repository.dirty()}
        recoveryRevision={props.repository.recoveryRevision()}
        recoveryErrorCode={props.repository.recoveryErrorCode()}
        journalDegraded={props.repository.journalDegraded()}
        fileSession={props.repository.fileSession()}
        zoomPercent={props.repository.zoomPercent()}
        fontResolutions={props.repository.fontResolutions()}
      />
      <Show when={props.repository.printPreviewLayout() !== null && props.repository.document() !== null}>
        <WriterPrintPreview
          document={props.repository.document()!}
          controller={props.controller}
          language={props.language}
          layout={props.repository.printPreviewLayout()!}
          fontResolutions={props.repository.fontResolutions()}
          errorCode={props.repository.printErrorCode()}
        />
      </Show>
    </div>
  );
}
