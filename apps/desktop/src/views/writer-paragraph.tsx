// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/views/writer-paragraph.tsx
// # 📌 Amac: Writer paragraph runlarini IME-aware contenteditable rich-text yuzeyinde render eder
// # 📌 Modul - FileType: View - TSX
// # Version: 0.2.9
// # Aciklama: Typography, paragraph alignment, clipboard, DOM input ve selection eventlerini Controller'a aktarir
// Bagimli Oldugu Katman: View -> Controller -> Language

import { createEffect, createSignal, onCleanup, onMount, Show } from "solid-js";

import { WRITER_PARAGRAPH_MARKER_VALUE } from "../config/dom-contract";
import { CARET_NAVIGATION_KEYS, KEYBOARD_KEYS } from "../config/keyboard";
import { WRITER_INPUT_DEBOUNCE_MS, WRITER_TYPING_HISTORY_IDLE_MS } from "../config/runtime-config";
import type { WriterController } from "../controllers/writer.controller";
import type { LanguageService } from "../language/language-service";
import type {
  WriterParagraphView, WriterPendingSplitInput, WriterResolvedFontView, WriterRunView,
} from "./writer-types";

interface WriterParagraphProps {
  readonly paragraph: WriterParagraphView;
  readonly controller: WriterController;
  readonly language: LanguageService;
  readonly canMergeWithPrevious: boolean;
  readonly readOnly: boolean;
  readonly renderScale: number;
  readonly fontResolutions: readonly WriterResolvedFontView[];
}

export function WriterParagraphEditor(props: WriterParagraphProps) {
  const [isComposing, setIsComposing] = createSignal(false);
  let renderedParagraphId: string | undefined;
  let acknowledgedText = "";
  let editor!: HTMLDivElement;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let typingGroup: string | undefined;
  let lastTypingAt = 0;
  let suppressNextBlurCommit = false;
  let splitPending = false;
  let pendingInput: WriterPendingSplitInput[] = [];
  const [unappliedInput, setUnappliedInput] = createSignal("");
  const [hasUnappliedInput, setHasUnappliedInput] = createSignal(false);
  const [clipboardRetryRequired, setClipboardRetryRequired] = createSignal(false);
  let renderGeneration = 0;
  let disposed = false;

  // The browser can insert, split or remove text nodes in contenteditable.
  // Solid must not reconcile children that the browser has independently
  // mutated. Replace the whole accepted run tree, including untracked nodes.
  const renderRuns = (
    runs: readonly WriterRunView[],
    scale: number,
    resolutions: readonly WriterResolvedFontView[],
  ) => {
    const fragment = document.createDocumentFragment();
    for (const run of runs) {
      const span = document.createElement("span");
      const resolution = resolutions.find((item) => item.requestedFamily === run.style.fontFamily);
      span.dataset.writerRunId = run.id;
      span.classList.toggle("writer-run--bold", run.style.bold);
      span.classList.toggle("writer-run--italic", run.style.italic);
      span.classList.toggle("writer-run--underline", run.style.underline);
      span.style.fontFamily = resolution?.cssStack ?? run.style.fontFamily;
      span.style.fontSize = `${(run.style.fontSizeHalfPoints / 2) * scale}pt`;
      span.textContent = run.text;
      fragment.append(span);
    }
    editor.replaceChildren(fragment);
  };

  createEffect(() => {
    const nextParagraphId = props.paragraph.id;
    const nextRuns = props.paragraph.runs;
    const nextText = props.paragraph.plainText;
    props.paragraph.style.alignment;
    const scale = props.renderScale;
    const resolutions = props.fontResolutions;
    const generation = ++renderGeneration;
    const authoritativeSplit = splitPending;

    if (renderedParagraphId !== nextParagraphId) {
      renderedParagraphId = nextParagraphId;
      acknowledgedText = nextText;
      typingGroup = undefined;
      clearPendingCommit();
      renderRuns(nextRuns, scale, resolutions);
      return;
    }

    queueMicrotask(() => {
      if (disposed || generation !== renderGeneration) {
        return;
      }
      const editorIsActive = document.activeElement === editor;
      const liveText = editor.textContent ?? "";
      const previousText = acknowledgedText;
      acknowledgedText = nextText;
      const canAccept = authoritativeSplit || (
        !isComposing() &&
        // Losing keyboard focus does not acknowledge a browser draft.
        // Keep uncommitted text until its exact canonical acknowledgement.
        (liveText === nextText ||
          (liveText === previousText && timer === undefined))
      );

      if (canAccept) {
        // An unchanged active DOM is not a newer draft. Undo/redo and other
        // authoritative updates must replace it, while newer typing survives.
        if (authoritativeSplit || liveText !== nextText) {
          typingGroup = undefined;
          clearPendingCommit();
        }
        if (editorIsActive && !authoritativeSplit && liveText === nextText) {
          // Preserve the current logical caret before removing browser nodes.
          captureSelection();
        }
        renderRuns(nextRuns, scale, resolutions);
        if (editorIsActive && !authoritativeSplit) {
          props.controller.restoreSelection(props.paragraph.id, editor);
        }
      }
    });
  });

  onCleanup(() => {
    disposed = true;
    if (timer !== undefined) {
      clearTimeout(timer);
    }
  });

  const clearPendingCommit = () => {
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
  };

  const captureSelection = () => {
    props.controller.captureSelection(props.paragraph.id, editor);
  };

  const commitNow = () => {
    clearPendingCommit();
    if (typingGroup === undefined) {
      void props.controller.commitParagraphFromEditor(props.paragraph.id, editor);
    } else {
      void props.controller.commitParagraphFromEditor(props.paragraph.id, editor, typingGroup);
    }
  };

  onMount(() => {
    const unregister = props.controller.registerRecoveryDraftFlusher(editor, () => {
      if (disposed || props.readOnly || isComposing() || splitPending ||
          timer === undefined || renderedParagraphId !== props.paragraph.id) {
        return null;
      }
      const draft = { paragraphId: props.paragraph.id, text: editor.textContent ?? "" };
      commitNow();
      return draft;
    });
    onCleanup(unregister);
  });

  const scheduleCommit = () => {
    clearPendingCommit();
    timer = setTimeout(commitNow, WRITER_INPUT_DEBOUNCE_MS);
  };

  const closeTypingGroup = () => {
    if (timer !== undefined && !splitPending && !isComposing()) {
      commitNow();
    }
    typingGroup = undefined;
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (props.readOnly) {
      return;
    }
    if (isComposing() || event.isComposing) {
      return;
    }

    if (CARET_NAVIGATION_KEYS.includes(event.key)) {
      closeTypingGroup();
      props.controller.clearTypingStyle();
    } else if (event.ctrlKey || event.metaKey || event.altKey) {
      closeTypingGroup();
    }

    if (event.key === KEYBOARD_KEYS.enter) {
      event.preventDefault();
      if (splitPending) {
        pendingInput.push({ kind: "enter" });
        return;
      }
      clearPendingCommit();
      typingGroup = undefined;
      splitPending = true;
      pendingInput = [];
      const inputBatch = pendingInput;
      suppressNextBlurCommit = true;
      void props.controller
        .splitParagraphFromEditor(props.paragraph.id, editor, inputBatch)
        .finally(() => {
          queueMicrotask(() => {
            // Native acknowledgement removes entries. If replay stops early,
            // expose remaining text for copying rather than silently dropping it.
            if (!disposed && inputBatch.length > 0) {
              const remaining = inputBatch.map((input) =>
                input.kind === "text" ? input.text : input.kind === "enter" ? "\n" : "").join("");
              setUnappliedInput((previous) => previous + remaining);
              setHasUnappliedInput(true);
            }
            splitPending = false;
            suppressNextBlurCommit = false;
          });
        });
      return;
    }

    if (
      (event.key === KEYBOARD_KEYS.arrowUp || event.key === KEYBOARD_KEYS.arrowDown) &&
      !event.altKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.shiftKey
    ) {
      const direction = event.key === KEYBOARD_KEYS.arrowUp ? "up" : "down";
      if (props.controller.moveCaretVerticallyFromEditor(props.paragraph.id, editor, direction)) {
        event.preventDefault();
        return;
      }
    }

    if (splitPending && (event.key === KEYBOARD_KEYS.backspace || event.key === KEYBOARD_KEYS.delete)) {
      event.preventDefault();
      if (!event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey) {
        pendingInput.push({ kind: event.key === KEYBOARD_KEYS.backspace ? "backspace" : "delete" });
      } else {
        setHasUnappliedInput(true);
      }
      return;
    }

    if (
      event.key === KEYBOARD_KEYS.backspace &&
      props.canMergeWithPrevious &&
      props.controller.isCaretAtParagraphStart(props.paragraph.id, editor)
    ) {
      event.preventDefault();
      clearPendingCommit();
      void props.controller.mergeWithPreviousFromEditor(props.paragraph.id, editor);
    }
  };

  return (
    <>
    <div
      ref={editor}
      class="writer-paragraph"
      contentEditable={!props.readOnly}
      aria-readonly={props.readOnly}
      spellcheck={true}
      role="textbox"
      aria-multiline="false"
      aria-label={props.language.text("paragraphLabel")}
      data-writer-paragraph={WRITER_PARAGRAPH_MARKER_VALUE}
      data-writer-paragraph-id={props.paragraph.id}
      style={{ "text-align": props.paragraph.style.alignment }}
      onFocus={captureSelection}
      onPointerDown={() => {
        closeTypingGroup();
        props.controller.clearTypingStyle();
      }}
      onMouseUp={captureSelection}
      onKeyUp={captureSelection}
      onBeforeInput={(event) => {
        if (splitPending) {
          if (event.cancelable && !event.isComposing && !isComposing()) {
            if (event.inputType === "insertText" && event.data) {
              pendingInput.push({ kind: "text", text: event.data });
            } else if (event.inputType === "insertParagraph") {
              pendingInput.push({ kind: "enter" });
            } else if (event.inputType === "deleteContentBackward") {
              pendingInput.push({ kind: "backspace" });
            } else if (event.inputType === "deleteContentForward") {
              pendingInput.push({ kind: "delete" });
            }
          }
          event.preventDefault();
        }
      }}
      onInput={(event) => {
        if (props.readOnly || splitPending) {
          return;
        }
        captureSelection();
        if (isComposing() || event.isComposing) {
          return;
        }
        if (event.inputType === "insertText" && event.data) {
          const now = performance.now();
          if (typingGroup === undefined || now - lastTypingAt >= WRITER_TYPING_HISTORY_IDLE_MS) {
            typingGroup = globalThis.crypto?.randomUUID?.();
          }
          lastTypingAt = now;
          if (/[\s\p{P}]/u.test(event.data)) {
            // A word boundary closes the current history group, without
            // postponing canonical document commits.
            commitNow();
            typingGroup = undefined;
            return;
          }
        } else {
          typingGroup = undefined;
        }
        scheduleCommit();
      }}
      onCopy={(event) => {
        props.controller.copySelection(props.paragraph.id, editor, event);
      }}
      onCut={(event) => {
        if (splitPending) {
          event.preventDefault();
          setClipboardRetryRequired(true);
          return;
        }
        if (props.readOnly) {
          return;
        }
        setClipboardRetryRequired(false);
        closeTypingGroup();
        typingGroup = undefined;
        void props.controller.cutSelection(props.paragraph.id, editor, event);
      }}
      onPaste={(event) => {
        if (splitPending) {
          event.preventDefault();
          setClipboardRetryRequired(true);
          return;
        }
        if (props.readOnly) {
          return;
        }
        setClipboardRetryRequired(false);
        closeTypingGroup();
        typingGroup = undefined;
        void props.controller.pasteSelection(props.paragraph.id, editor, event);
      }}
      onBlur={() => {
        if (splitPending || suppressNextBlurCommit) {
          suppressNextBlurCommit = false;
          return;
        }
        commitNow();
        typingGroup = undefined;
      }}
      onKeyDown={onKeyDown}
      onCompositionStart={() => {
        closeTypingGroup();
        clearPendingCommit();
        setIsComposing(true);
      }}
      onCompositionEnd={() => {
        setIsComposing(false);
        if (!splitPending) {
          captureSelection();
          queueMicrotask(commitNow);
        }
      }}
    >
    </div>
    <Show when={clipboardRetryRequired()}>
      <div role="status">{props.language.text("writerSplitClipboardRetry")}</div>
    </Show>
    <Show when={hasUnappliedInput()}>
      <div role="alert">
        <span>{props.language.text("writerError")}</span>
        <Show when={unappliedInput() !== ""}>
          <textarea
            readOnly
            aria-label={props.language.text("writerError")}
            value={unappliedInput()}
          />
        </Show>
      </div>
    </Show>
    </>
  );
}
