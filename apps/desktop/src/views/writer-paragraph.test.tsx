// @vitest-environment jsdom

// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/views/writer-paragraph.test.tsx
// # 📌 Amac: Writer Enter focus gecisinde stale blur commit tekrarini engeller
// # 📌 Modul - FileType: Test - TSX
// Version: 0.2.9
// Aciklama: Enter ile split basladiginda eski contenteditable paragraf blur olsa bile ikinci kez commit edilmedigini dogrular
// Bagimli Oldugu Katman: View -> Controller

import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { LanguageService } from "../language/language-service";
import { DomSelectionTool } from "../tools/dom-selection.tool";
import { TextOffsetTool } from "../tools/text-offset.tool";
import type { WriterParagraphView, WriterPendingSplitInput } from "./writer-types";
import { WriterParagraphEditor } from "./writer-paragraph";

const PARAGRAPH: WriterParagraphView = {
  id: "p1",
  plainText: "abc",
  style: { alignment: "left" },
  runs: [
    {
      id: "r1",
      text: "abc",
      style: {
        bold: false,
        italic: false,
        underline: false,
        fontFamily: "Arial",
        fontSizeHalfPoints: 22,
      },
    },
  ],
};

let dispose: (() => void) | null = null;

afterEach(() => {
  dispose?.();
  dispose = null;
  document.body.innerHTML = "";
});

describe("WriterParagraphEditor keyboard navigation", () => {
  it("flushes a scheduled ordinary input once for recovery without committing an active IME composition", async () => {
    vi.useFakeTimers();
    try {
      let flush!: () => { paragraphId: string; text: string } | null;
      const unregister = vi.fn();
      const commitParagraphFromEditor = vi.fn().mockResolvedValue(undefined);
      const controller = {
        registerRecoveryDraftFlusher: vi.fn((_editor: HTMLElement, callback: typeof flush) => {
          flush = callback;
          return unregister;
        }),
        restoreSelection: vi.fn(), captureSelection: vi.fn(), clearTypingStyle: vi.fn(),
        commitParagraphFromEditor,
      } as never;
      const root = document.createElement("div");
      document.body.append(root);
      dispose = render(() => (
        <WriterParagraphEditor paragraph={PARAGRAPH} controller={controller}
          language={new LanguageService("tr-TR")} canMergeWithPrevious={false}
          readOnly={false} renderScale={1} fontResolutions={[]} />
      ), root);
      const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
      editor.focus();
      await Promise.resolve();
      editor.querySelector("span")!.textContent = "abcç";
      editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "ç" }));
      expect(flush()).toEqual({ paragraphId: "p1", text: "abcç" });
      expect(commitParagraphFromEditor).toHaveBeenCalledTimes(1);
      expect(flush()).toBeNull();
      vi.advanceTimersByTime(180);
      expect(commitParagraphFromEditor).toHaveBeenCalledTimes(1);
      editor.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
      editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertCompositionText", data: "日", isComposing: true }));
      expect(flush()).toBeNull();
      expect(commitParagraphFromEditor).toHaveBeenCalledTimes(1);
      dispose?.();
      dispose = null;
      expect(unregister).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("does not re-commit stale paragraph DOM when split focus causes blur", async () => {
    let resolveSplit!: () => void;
    const splitPromise = new Promise<void>((resolve) => {
      resolveSplit = resolve;
    });
    const splitParagraphFromEditor = vi.fn().mockReturnValue(splitPromise);
    const commitParagraphFromEditor = vi.fn().mockResolvedValue(undefined);

    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection: vi.fn().mockReturnValue(false),
      captureSelection: vi.fn().mockReturnValue(null),
      clearTypingStyle: vi.fn(),
      splitParagraphFromEditor,
      commitParagraphFromEditor,
      isCaretAtParagraphStart: vi.fn().mockReturnValue(false),
      mergeWithPreviousFromEditor: vi.fn().mockResolvedValue(undefined),
      copySelection: vi.fn(),
      cutSelection: vi.fn().mockResolvedValue(undefined),
      pasteSelection: vi.fn().mockResolvedValue(undefined),
    } as never;

    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(
      () => (
        <WriterParagraphEditor
          paragraph={PARAGRAPH}
          controller={controller}
          language={new LanguageService("tr-TR")}
          canMergeWithPrevious={false}
          readOnly={false}
          renderScale={1}
          fontResolutions={[]}
        />
      ),
      root,
    );

    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph");
    expect(editor).not.toBeNull();

    const event = new KeyboardEvent("keydown", {
      key: "Enter",
      bubbles: true,
      cancelable: true,
    });
    editor?.dispatchEvent(event);

    expect(event.defaultPrevented).toBe(true);
    expect(splitParagraphFromEditor).toHaveBeenCalledTimes(1);

    editor?.dispatchEvent(new FocusEvent("blur"));

    editor?.dispatchEvent(new FocusEvent("blur"));
    expect(commitParagraphFromEditor).not.toHaveBeenCalled();

    const repeatedEnter = new KeyboardEvent("keydown", {
      key: "Enter", bubbles: true, cancelable: true,
    });
    editor?.dispatchEvent(repeatedEnter);
    expect(repeatedEnter.defaultPrevented).toBe(true);
    expect(splitParagraphFromEditor).toHaveBeenCalledTimes(1);

    const pendingInput = new InputEvent("beforeinput", {
      bubbles: true, cancelable: true, inputType: "insertText", data: "ç🙂",
    });
    editor?.dispatchEvent(pendingInput);
    expect(pendingInput.defaultPrevented).toBe(true);

    const batch = splitParagraphFromEditor.mock.calls[0]?.[2] as WriterPendingSplitInput[];
    editor?.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Backspace", bubbles: true, cancelable: true,
    }));
    editor?.dispatchEvent(new InputEvent("beforeinput", {
      inputType: "deleteContentForward", bubbles: true, cancelable: true,
    }));
    expect(batch).toEqual([
      { kind: "enter" }, { kind: "text", text: "ç🙂" },
      { kind: "backspace" }, { kind: "delete" },
    ]);
    // Simulate native acknowledgement of all buffered entries.
    batch.splice(0);
    resolveSplit();
    await splitPromise;
    await Promise.resolve();
    await Promise.resolve();
    expect(root.querySelector("textarea")).toBeNull();
  });

  it.each(["cut", "paste"] as const)("reports blocked %s during split and permits retry", async (operation) => {
    let resolveSplit!: () => void;
    const splitPromise = new Promise<void>((resolve) => { resolveSplit = resolve; });
    const cutSelection = vi.fn().mockResolvedValue(undefined);
    const pasteSelection = vi.fn().mockResolvedValue(undefined);
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection: vi.fn(),
      captureSelection: vi.fn(),
      clearTypingStyle: vi.fn(),
      splitParagraphFromEditor: vi.fn().mockReturnValue(splitPromise),
      cutSelection,
      pasteSelection,
    } as never;
    const root = document.createElement("div");
    document.body.append(root);
    const language = new LanguageService("tr-TR");
    dispose = render(() => (
      <WriterParagraphEditor paragraph={PARAGRAPH} controller={controller}
        language={language} canMergeWithPrevious={false}
        readOnly={false} renderScale={1} fontResolutions={[]} />
    ), root);
    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
    editor.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Enter", bubbles: true, cancelable: true,
    }));
    const blocked = new Event(operation, { bubbles: true, cancelable: true });
    editor.dispatchEvent(blocked);
    expect(blocked.defaultPrevented).toBe(true);
    expect(cutSelection).not.toHaveBeenCalled();
    expect(pasteSelection).not.toHaveBeenCalled();
    expect(root.querySelector('[role="status"]')?.textContent)
      .toBe(language.text("writerSplitClipboardRetry"));
    expect(editor.textContent).toBe(PARAGRAPH.plainText);
    resolveSplit();
    await splitPromise;
    await Promise.resolve();
    await Promise.resolve();
    const retry = new Event(operation, { bubbles: true, cancelable: true });
    editor.dispatchEvent(retry);
    expect(operation === "cut" ? cutSelection : pasteSelection)
      .toHaveBeenCalledWith("p1", editor, retry);
    expect(root.querySelector('[role="status"]')).toBeNull();
  });

  it("keeps unacknowledged buffered text available for copying after a failed replay", async () => {
    let resolveSplit!: () => void;
    const splitPromise = new Promise<void>((resolve) => { resolveSplit = resolve; });
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection: vi.fn(),
      captureSelection: vi.fn(),
      clearTypingStyle: vi.fn(),
      splitParagraphFromEditor: vi.fn().mockReturnValue(splitPromise),
    } as never;
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => (
      <WriterParagraphEditor paragraph={PARAGRAPH} controller={controller}
        language={new LanguageService("tr-TR")} canMergeWithPrevious={false}
        readOnly={false} renderScale={1} fontResolutions={[]} />
    ), root);
    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
    editor.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Enter", bubbles: true, cancelable: true,
    }));
    editor.dispatchEvent(new InputEvent("beforeinput", {
      inputType: "insertText", data: "kalan", bubbles: true, cancelable: true,
    }));
    resolveSplit();
    await splitPromise;
    await Promise.resolve();
    await Promise.resolve();
    expect(root.querySelector("textarea")?.value).toBe("kalan");
  });

  it("removes browser-owned sibling text on acknowledgement without duplicating words or moving the caret", async () => {
    const initial = { ...PARAGRAPH, plainText: "", runs: [{ ...PARAGRAPH.runs[0]!, text: "" }] };
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(initial);
    const tool = new DomSelectionTool(new TextOffsetTool());
    let selection: ReturnType<DomSelectionTool["readParagraphSelection"]> = null;
    const commitParagraphFromEditor = vi.fn().mockResolvedValue(undefined);
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      captureSelection: vi.fn((id: string, editor: HTMLElement) => {
        selection = tool.readParagraphSelection(editor, id);
        return selection;
      }),
      restoreSelection: vi.fn((_id: string, editor: HTMLElement) =>
        selection !== null && tool.restoreParagraphSelection(editor, selection)),
      clearTypingStyle: vi.fn(),
      commitParagraphFromEditor,
    } as never;
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => (
      <WriterParagraphEditor paragraph={paragraph()} controller={controller}
        language={new LanguageService("tr-TR")} canMergeWithPrevious={false}
        readOnly={false} renderScale={1} fontResolutions={[]} />
    ), root);
    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
    editor.focus();
    // A browser may create a text node beside the empty styled span instead
    // of modifying its existing child. This node is not owned by Solid.
    const browserText = document.createTextNode("burak");
    editor.append(browserText);
    window.getSelection()!.collapse(browserText, browserText.length);
    editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "k" }));
    const accepted = { ...initial, plainText: "burak", runs: [{ ...initial.runs[0]!, text: "burak" }] };
    setParagraph(accepted);
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("burak");
    expect(editor.childNodes).toHaveLength(1);
    expect(browserText.parentNode).toBeNull();
    expect(tool.readParagraphSelection(editor, "p1")).toEqual({ paragraphId: "p1", startOffset: 5, endOffset: 5 });
    // A second native insertion outside the styled run survives a stale
    // acknowledgement and is canonicalized only when the new text arrives.
    const suffix = document.createTextNode(" test");
    editor.append(suffix);
    window.getSelection()!.collapse(suffix, suffix.length);
    editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "t" }));
    setParagraph({ ...accepted, runs: [...accepted.runs] });
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("burak test");
    expect(suffix.parentNode).toBe(editor);
    setParagraph({ ...accepted, plainText: "burak test", runs: [{ ...accepted.runs[0]!, text: "burak test" }] });
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("burak test");
    expect(editor.childNodes).toHaveLength(1);
    expect(tool.readParagraphSelection(editor, "p1")).toEqual({ paragraphId: "p1", startOffset: 10, endOffset: 10 });
  });

  it("preserves an unfocused draft across stale acknowledgements and layout refresh", async () => {
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(PARAGRAPH);
    const [scale, setScale] = createSignal(1);
    const commitParagraphFromEditor = vi.fn().mockResolvedValue(undefined);
    const restoreSelection = vi.fn();
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection, captureSelection: vi.fn(), clearTypingStyle: vi.fn(),
      commitParagraphFromEditor,
    } as never;
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => (
      <WriterParagraphEditor paragraph={paragraph()} controller={controller}
        language={new LanguageService("tr-TR")} canMergeWithPrevious={false}
        readOnly={false} renderScale={scale()} fontResolutions={[]} />
    ), root);
    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
    const other = document.createElement("button");
    root.append(other);
    editor.focus();
    editor.querySelector("span")!.textContent = "abcç🙂";
    editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "🙂" }));
    other.focus();
    expect(document.activeElement).toBe(other);
    expect(commitParagraphFromEditor).toHaveBeenCalledTimes(1);
    // The commit has not been acknowledged. Another paragraph or layout
    // change can supply the older snapshot with a different object identity.
    setParagraph({ ...PARAGRAPH, runs: [...PARAGRAPH.runs] });
    setScale(1.5);
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("abcç🙂");
    expect(document.activeElement).toBe(other);

    setParagraph({ ...PARAGRAPH, plainText: "abcç🙂", runs: [{ ...PARAGRAPH.runs[0]!, text: "abcç🙂" }] });
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("abcç🙂");
    expect(editor.childNodes).toHaveLength(1);
    expect(editor.querySelector("span")?.style.fontSize).toBe("16.5pt");
    expect(document.activeElement).toBe(other);
    expect(restoreSelection).not.toHaveBeenCalled();

    // An unchanged unfocused editor still accepts a later undo snapshot.
    setParagraph(PARAGRAPH);
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("abc");
  });

  it("accepts undo and redo snapshots in an unchanged focused editor", async () => {
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(PARAGRAPH);
    const restoreSelection = vi.fn().mockReturnValue(true);
    const commitParagraphFromEditor = vi.fn().mockResolvedValue(undefined);
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection,
      captureSelection: vi.fn(),
      clearTypingStyle: vi.fn(),
      commitParagraphFromEditor,
    } as never;
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => (
      <WriterParagraphEditor paragraph={paragraph()} controller={controller}
        language={new LanguageService("tr-TR")} canMergeWithPrevious={false}
        readOnly={false} renderScale={1} fontResolutions={[]} />
    ), root);
    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
    editor.focus();
    await Promise.resolve();
    setParagraph({
      ...PARAGRAPH, plainText: "ab", runs: [{ ...PARAGRAPH.runs[0]!, text: "ab" }],
    });
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("ab");
    expect(document.activeElement).toBe(editor);
    setParagraph(PARAGRAPH);
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("abc");
    expect(restoreSelection).toHaveBeenCalled();
    expect(commitParagraphFromEditor).not.toHaveBeenCalled();
  });

  it("groups ordinary typing across debounce commits and closes on word boundaries", async () => {
    vi.useFakeTimers();
    try {
      const commitParagraphFromEditor = vi.fn().mockResolvedValue(undefined);
      const controller = {
        registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
        restoreSelection: vi.fn(),
        captureSelection: vi.fn(),
        clearTypingStyle: vi.fn(),
        commitParagraphFromEditor,
      } as never;
      const root = document.createElement("div");
      document.body.append(root);
      dispose = render(() => (
        <WriterParagraphEditor paragraph={PARAGRAPH} controller={controller}
          language={new LanguageService("tr-TR")} canMergeWithPrevious={false}
          readOnly={false} renderScale={1} fontResolutions={[]} />
      ), root);
      const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
      await Promise.resolve();
      const type = (data: string) => {
        editor.dispatchEvent(new InputEvent("input", {
          bubbles: true, inputType: "insertText", data,
        }));
      };
      type("ç");
      vi.advanceTimersByTime(180);
      type("🙂");
      vi.advanceTimersByTime(180);
      type(" ");
      expect(commitParagraphFromEditor).toHaveBeenCalledTimes(3);
      const group = commitParagraphFromEditor.mock.calls[0]?.[2];
      expect(typeof group).toBe("string");
      expect(commitParagraphFromEditor.mock.calls[1]?.[2]).toBe(group);
      expect(commitParagraphFromEditor.mock.calls[2]?.[2]).toBe(group);
      type("x");
      vi.advanceTimersByTime(180);
      expect(commitParagraphFromEditor.mock.calls[3]?.[2]).not.toBe(group);
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps newer live DOM text when an older paragraph snapshot arrives", async () => {
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(PARAGRAPH);
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection: vi.fn().mockReturnValue(true),
      captureSelection: vi.fn().mockReturnValue(null),
      clearTypingStyle: vi.fn(),
      splitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
      commitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
      isCaretAtParagraphStart: vi.fn().mockReturnValue(false),
      moveCaretVerticallyFromEditor: vi.fn().mockReturnValue(false),
      mergeWithPreviousFromEditor: vi.fn().mockResolvedValue(undefined),
      copySelection: vi.fn(),
      cutSelection: vi.fn().mockResolvedValue(undefined),
      pasteSelection: vi.fn().mockResolvedValue(undefined),
    } as never;

    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(
      () => (
        <WriterParagraphEditor
          paragraph={paragraph()}
          controller={controller}
          language={new LanguageService("tr-TR")}
          canMergeWithPrevious={false}
          readOnly={false}
          renderScale={1}
          fontResolutions={[]}
        />
      ),
      root,
    );

    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph");
    expect(editor).not.toBeNull();
    editor?.focus();

    const run = editor?.querySelector("span");
    expect(run).not.toBeNull();
    if (run !== null && run !== undefined) {
      run.textContent = "abcd";
    }

    setParagraph({
      ...PARAGRAPH,
      runs: [{ ...PARAGRAPH.runs[0]!, text: "abc" }],
      plainText: "abc",
    });
    await Promise.resolve();
    await Promise.resolve();

    expect(document.activeElement).toBe(editor);
    expect(editor?.textContent).toBe("abcd");
  });

  it("resets cached runs when the reused paragraph component receives a new paragraph id", async () => {
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(PARAGRAPH);
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection: vi.fn().mockReturnValue(false),
      captureSelection: vi.fn().mockReturnValue(null),
      clearTypingStyle: vi.fn(),
      splitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
      commitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
      isCaretAtParagraphStart: vi.fn().mockReturnValue(false),
      moveCaretVerticallyFromEditor: vi.fn().mockReturnValue(false),
      mergeWithPreviousFromEditor: vi.fn().mockResolvedValue(undefined),
      copySelection: vi.fn(),
      cutSelection: vi.fn().mockResolvedValue(undefined),
      pasteSelection: vi.fn().mockResolvedValue(undefined),
    } as never;

    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(
      () => (
        <WriterParagraphEditor
          paragraph={paragraph()}
          controller={controller}
          language={new LanguageService("tr-TR")}
          canMergeWithPrevious={false}
          readOnly={false}
          renderScale={1}
          fontResolutions={[]}
        />
      ),
      root,
    );

    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph");
    expect(editor).not.toBeNull();
    editor?.focus();

    const run = editor?.querySelector("span");
    if (run !== null && run !== undefined) {
      run.textContent = "stale removed paragraph";
    }

    setParagraph({
      ...PARAGRAPH,
      id: "p2",
      plainText: "next paragraph",
      runs: [{ ...PARAGRAPH.runs[0]!, id: "r2", text: "next paragraph" }],
    });
    await Promise.resolve();
    await Promise.resolve();

    expect(editor?.dataset.writerParagraphId).toBe("p2");
    expect(editor?.textContent).toBe("next paragraph");
  });

  it("renders the canonical shortened paragraph after Enter even when the old editor is active", async () => {
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(PARAGRAPH);
    let resolveSplit!: () => void;
    const splitPromise = new Promise<void>((resolve) => { resolveSplit = resolve; });
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection: vi.fn().mockReturnValue(false),
      captureSelection: vi.fn().mockReturnValue(null),
      clearTypingStyle: vi.fn(),
      splitParagraphFromEditor: vi.fn().mockReturnValue(splitPromise),
      commitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
      isCaretAtParagraphStart: vi.fn().mockReturnValue(false),
      mergeWithPreviousFromEditor: vi.fn().mockResolvedValue(undefined),
      copySelection: vi.fn(),
      cutSelection: vi.fn().mockResolvedValue(undefined),
      pasteSelection: vi.fn().mockResolvedValue(undefined),
    } as never;

    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(
      () => (
        <WriterParagraphEditor
          paragraph={paragraph()}
          controller={controller}
          language={new LanguageService("tr-TR")}
          canMergeWithPrevious={false}
          readOnly={false}
          renderScale={1}
          fontResolutions={[]}
        />
      ),
      root,
    );
    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
    editor.focus();
    editor.querySelector("span")!.textContent = "abcdef";
    editor.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Enter", bubbles: true, cancelable: true,
    }));
    // A canonical split result can have the same text as the original run
    // even though the browser has replaced the actual DOM text node.
    setParagraph({
      ...PARAGRAPH,
      runs: [{ ...PARAGRAPH.runs[0]! }],
      plainText: "abc",
    });
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("abc");
    resolveSplit();
    await splitPromise;
  });

  it("reconciles browser-inserted direct text without duplicating committed text", async () => {
    const marker = "Turkuaz Office belge: ğüşİöç";
    const empty = { ...PARAGRAPH, plainText: "", runs: [{ ...PARAGRAPH.runs[0]!, text: "" }] };
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(empty);
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      captureSelection: vi.fn().mockReturnValue(null),
      restoreSelection: vi.fn().mockReturnValue(true),
      commitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
    } as never;
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(
      () => <WriterParagraphEditor paragraph={paragraph()} controller={controller}
        language={new LanguageService("tr-TR")} canMergeWithPrevious={false}
        readOnly={false} renderScale={1} fontResolutions={[]} />,
      root,
    );
    await Promise.resolve();
    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
    editor.focus();
    // Native contenteditable can insert a direct text node next to an empty run.
    editor.append(document.createTextNode(marker));
    expect(editor.textContent).toBe(marker);
    setParagraph({ ...empty, plainText: marker, runs: [{ ...empty.runs[0]!, text: marker }] });
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe(marker);
    expect(editor.childNodes).toHaveLength(1);
    expect(editor.querySelector("[data-writer-run-id]")?.textContent).toBe(marker);
    expect(document.activeElement).toBe(editor);
  });

  it("removes browser-owned stale nodes when a new paragraph arrives", async () => {
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(PARAGRAPH);
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      captureSelection: vi.fn().mockReturnValue(null),
      restoreSelection: vi.fn().mockReturnValue(false),
      commitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
    } as never;
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(
      () => <WriterParagraphEditor paragraph={paragraph()} controller={controller}
        language={new LanguageService("tr-TR")} canMergeWithPrevious={false}
        readOnly={false} renderScale={1} fontResolutions={[]} />,
      root,
    );
    await Promise.resolve();
    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph")!;
    editor.append(document.createTextNode("stale"));
    setParagraph({ ...PARAGRAPH, id: "p2", plainText: "",
      runs: [{ ...PARAGRAPH.runs[0]!, id: "r2", text: "" }] });
    await Promise.resolve();
    await Promise.resolve();
    expect(editor.textContent).toBe("");
    expect(editor.childNodes).toHaveLength(1);
    expect(editor.querySelector("[data-writer-run-id]")?.getAttribute("data-writer-run-id")).toBe("r2");
  });

  it("delegates ArrowDown paragraph-boundary navigation and prevents native movement when handled", () => {
    const moveCaretVerticallyFromEditor = vi.fn().mockReturnValue(true);
    const controller = {
      registerRecoveryDraftFlusher: vi.fn().mockReturnValue(() => undefined),
      restoreSelection: vi.fn().mockReturnValue(false),
      captureSelection: vi.fn().mockReturnValue(null),
      clearTypingStyle: vi.fn(),
      splitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
      commitParagraphFromEditor: vi.fn().mockResolvedValue(undefined),
      isCaretAtParagraphStart: vi.fn().mockReturnValue(false),
      moveCaretVerticallyFromEditor,
      mergeWithPreviousFromEditor: vi.fn().mockResolvedValue(undefined),
      copySelection: vi.fn(),
      cutSelection: vi.fn().mockResolvedValue(undefined),
      pasteSelection: vi.fn().mockResolvedValue(undefined),
    } as never;

    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(
      () => (
        <WriterParagraphEditor
          paragraph={PARAGRAPH}
          controller={controller}
          language={new LanguageService("tr-TR")}
          canMergeWithPrevious={false}
          readOnly={false}
          renderScale={1}
          fontResolutions={[]}
        />
      ),
      root,
    );

    const editor = root.querySelector<HTMLDivElement>(".writer-paragraph");
    const event = new KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
      cancelable: true,
    });
    editor?.dispatchEvent(event);

    expect(moveCaretVerticallyFromEditor).toHaveBeenCalledWith(
      "p1",
      editor,
      "down",
    );
    expect(event.defaultPrevented).toBe(true);
  });
});
