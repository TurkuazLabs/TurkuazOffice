// @vitest-environment jsdom

// # 📄 Dosya Yolu: E:/Projects/TurkuazOffice/apps/desktop/src/views/writer-paragraph.test.tsx
// # 📌 Amac: Writer Enter focus gecisinde stale blur commit tekrarini engeller
// # 📌 Modul - FileType: Test - TSX
// Version: 0.2.5
// Aciklama: Enter ile split basladiginda eski contenteditable paragraf blur olsa bile ikinci kez commit edilmedigini dogrular
// Bagimli Oldugu Katman: View -> Controller

import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { LanguageService } from "../language/language-service";
import type { WriterParagraphView } from "./writer-types";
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
  it("does not re-commit stale paragraph DOM when split focus causes blur", async () => {
    let resolveSplit!: () => void;
    const splitPromise = new Promise<void>((resolve) => {
      resolveSplit = resolve;
    });
    const splitParagraphFromEditor = vi.fn().mockReturnValue(splitPromise);
    const commitParagraphFromEditor = vi.fn().mockResolvedValue(undefined);

    const controller = {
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

    expect(commitParagraphFromEditor).not.toHaveBeenCalled();

    resolveSplit();
    await splitPromise;
    await Promise.resolve();
  });

  it("keeps newer live DOM text when an older paragraph snapshot arrives", async () => {
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(PARAGRAPH);
    const controller = {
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

    await Promise.resolve();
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


  it("reconciles browser-inserted direct text without duplicating committed text", async () => {
    const marker = "Turkuaz Office belge: ğüşİöç";
    const empty = { ...PARAGRAPH, plainText: "", runs: [{ ...PARAGRAPH.runs[0]!, text: "" }] };
    const [paragraph, setParagraph] = createSignal<WriterParagraphView>(empty);
    const controller = {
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
