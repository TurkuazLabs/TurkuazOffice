// @vitest-environment jsdom

// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/dom-selection.tool.test.ts
// # 📌 Amac: Writer paragraphlar arasi dikey caret hedefini gorsel X sutunundan cozer
// # 📌 Modul - FileType: Test - TypeScript
// Version: 0.2.2
// Aciklama: DOM caret-from-point sonucunun logical offset ve paragraph selection modeline donusturulmesini dogrular
// Bagimli Oldugu Katman: Tool

import { afterEach, describe, expect, it, vi } from "vitest";

import { WRITER_PARAGRAPH_MARKER_VALUE } from "../config/dom-contract";
import { DomSelectionTool } from "./dom-selection.tool";
import { TextOffsetTool } from "./text-offset.tool";

const originalCaretRangeFromPoint = (
  document as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null }
).caretRangeFromPoint;

afterEach(() => {
  document.body.innerHTML = "";
  Object.defineProperty(document, "caretRangeFromPoint", {
    configurable: true,
    writable: true,
    value: originalCaretRangeFromPoint,
  });
  vi.restoreAllMocks();
});

describe("DomSelectionTool selection direction", () => {
  it("round-trips a backward Unicode selection across styled runs", () => {
    const root = document.createElement("div");
    root.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
    root.dataset.writerParagraphId = "p1";
    const left = document.createElement("span");
    const right = document.createElement("span");
    left.textContent = "A🙂";
    right.textContent = "çZ";
    root.append(left, right);
    document.body.append(root);
    const selection = window.getSelection()!;
    selection.setBaseAndExtent(right.firstChild!, 1, left.firstChild!, 1);
    const tool = new DomSelectionTool(new TextOffsetTool());
    const captured = tool.readParagraphSelection(root, "p1");
    expect(captured).toEqual({ paragraphId: "p1", startOffset: 1, endOffset: 3, direction: "backward" });
    selection.removeAllRanges();
    expect(tool.restoreParagraphSelection(root, captured!)).toBe(true);
    expect(selection.anchorNode).toBe(right.firstChild);
    expect(selection.focusNode).toBe(left.firstChild);
    expect(selection.toString()).toBe("🙂ç");
    expect(tool.restoreParagraphSelection(root, { paragraphId: "p1", startOffset: 3, endOffset: 1 })).toBe(false);
    expect(selection.toString()).toBe("🙂ç");
  });

  it("reads a backward cross-paragraph range with Unicode and empty middle paragraphs", () => {
    const parent = document.createElement("section");
    for (const [id, text] of [["p1", "A🙂"], ["p2", ""], ["p3", "çZ"]] as const) {
      const editor = document.createElement("div");
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = id;
      editor.textContent = text;
      parent.append(editor);
    }
    document.body.append(parent);
    window.getSelection()!.setBaseAndExtent(parent.children[2]!.firstChild!, 1,
      parent.children[0]!.firstChild!, 1);
    const tool = new DomSelectionTool(new TextOffsetTool());
    expect(tool.readCrossParagraphSelection()).toEqual([
      { paragraphId: "p1", liveText: "A🙂", startOffset: 1, endOffset: 2 },
      { paragraphId: "p2", liveText: "", startOffset: 0, endOffset: 0 },
      { paragraphId: "p3", liveText: "çZ", startOffset: 0, endOffset: 1 },
    ]);
  });

  it("extends and shrinks Shift selection across empty paragraphs and grapheme boundaries", () => {
    const page = document.createElement("section");
    const editors = [["p1", "A"], ["p2", ""], ["p3", "👩‍💻e\u0301Z"]].map(([id, text]) => {
      const editor = document.createElement("div");
      editor.tabIndex = 0;
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = id;
      editor.textContent = text ?? "";
      page.append(editor);
      return editor;
    });
    document.body.append(page);
    editors[0]!.focus();
    const selection = window.getSelection()!;
    selection.collapse(editors[0]!.firstChild!, 1);
    const tool = new DomSelectionTool(new TextOffsetTool());
    const ids = ["p1", "p2", "p3"];
    expect(tool.extendHorizontalSelection(ids, "right")).toBe(true);
    expect(tool.readCrossParagraphSelection()).toEqual([
      { paragraphId: "p1", liveText: "A", startOffset: 1, endOffset: 1 },
      { paragraphId: "p2", liveText: "", startOffset: 0, endOffset: 0 },
    ]);
    expect(tool.extendHorizontalSelection(ids, "right")).toBe(true);
    expect(tool.extendHorizontalSelection(ids, "right")).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(3);
    expect(tool.extendHorizontalSelection(ids, "right")).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(5);
    expect(selection.anchorNode).toBe(editors[0]!.firstChild);
    expect(selection.anchorOffset).toBe(1);
    expect(tool.extendHorizontalSelection(ids, "left")).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(3);
    expect(tool.extendHorizontalSelection(ids, "left")).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(0);
    expect(tool.extendHorizontalSelection(ids, "left")).toBe(true);
    expect(tool.extendHorizontalSelection(ids, "left")).toBe(true);
    expect(selection.isCollapsed).toBe(true);
    expect(selection.anchorNode).toBe(editors[0]!.firstChild);
    expect(selection.anchorOffset).toBe(1);
    expect(tool.extendHorizontalSelection(ids, "left")).toBe(false);
  });

  it("extends word selection across paragraph boundaries with Turkish and Unicode text", () => {
    const page = document.createElement("section");
    const first = document.createElement("div");
    const last = document.createElement("div");
    for (const [editor, id, text] of [[first, "p1", "Son"], [last, "p2", "İlk, 👩‍💻 söz."]] as const) {
      editor.tabIndex = 0;
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = id;
      editor.textContent = text;
      page.append(editor);
    }
    document.body.append(page);
    first.focus();
    const selection = window.getSelection()!;
    selection.collapse(first.firstChild!, 3);
    const tool = new DomSelectionTool(new TextOffsetTool());
    const ids = ["p1", "p2"];
    expect(tool.extendHorizontalSelection(ids, "right", true)).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(0);
    expect(tool.extendHorizontalSelection(ids, "right", true)).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(9);
    expect(tool.extendHorizontalSelection(ids, "right", true)).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(13);
    expect(selection.anchorNode).toBe(first.firstChild);
    expect(selection.anchorOffset).toBe(3);
    expect(tool.extendHorizontalSelection(ids, "left", true)).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(9);
    expect(tool.extendHorizontalSelection(ids, "left", true)).toBe(true);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(0);
    expect(tool.extendHorizontalSelection(ids, "left", true)).toBe(true);
    expect(selection.isCollapsed).toBe(true);
  });

  it("extends a backward selection without moving its anchor", () => {
    const page = document.createElement("section");
    const first = document.createElement("div");
    const last = document.createElement("div");
    for (const [editor, id, text] of [[first, "p1", "A🙂"], [last, "p2", "çZ"]] as const) {
      editor.tabIndex = 0;
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = id;
      editor.textContent = text;
      page.append(editor);
    }
    document.body.append(page);
    last.focus();
    const selection = window.getSelection()!;
    selection.collapse(last.firstChild!, 0);
    const tool = new DomSelectionTool(new TextOffsetTool());
    expect(tool.extendHorizontalSelection(["p1", "p2"], "left")).toBe(true);
    expect(tool.extendHorizontalSelection(["p1", "p2"], "left")).toBe(true);
    expect(tool.readCrossParagraphSelection()?.[0]?.startOffset).toBe(1);
    expect(selection.anchorNode).toBe(last.firstChild);
    expect(selection.anchorOffset).toBe(0);
    expect(tool.extendHorizontalSelection(["p1", "p2"], "right")).toBe(true);
    expect(tool.extendHorizontalSelection(["p1", "p2"], "right")).toBe(true);
    expect(selection.isCollapsed).toBe(true);
  });

  it("does not extend a keyboard range through an embedded non-text block or an incomplete render", () => {
    const page = document.createElement("section");
    const first = document.createElement("div");
    const last = document.createElement("div");
    for (const [editor, id] of [[first, "p1"], [last, "p2"]] as const) {
      editor.tabIndex = 0;
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = id;
      editor.textContent = "A";
    }
    page.append(first, document.createElement("figure"), last);
    document.body.append(page);
    first.focus();
    window.getSelection()!.collapse(first.firstChild!, 1);
    const tool = new DomSelectionTool(new TextOffsetTool());
    expect(tool.extendHorizontalSelection(["p1"], "right")).toBe(false);
    expect(tool.extendHorizontalSelection(["p1", "p2"], "right")).toBe(true);
    expect(window.getSelection()?.isCollapsed).toBe(true);
    expect(tool.readCrossParagraphSelection()).toBeNull();
  });

  it("selects the complete rendered text without capturing surrounding UI", () => {
    const page = document.createElement("section");
    const toolbar = document.createElement("button");
    toolbar.textContent = "Outside";
    document.body.append(toolbar, page);
    for (const [id, text] of [["p1", "A🙂"], ["p2", ""], ["p3", "çZ"]] as const) {
      const editor = document.createElement("div");
      editor.tabIndex = 0;
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = id;
      editor.textContent = text;
      page.append(editor);
    }
    (page.children[0] as HTMLElement).focus();
    const tool = new DomSelectionTool(new TextOffsetTool());
    expect(tool.selectDocumentText(["p1", "p2", "p3"])).toBe(true);
    expect(tool.readCrossParagraphSelection()).toEqual([
      { paragraphId: "p1", liveText: "A🙂", startOffset: 0, endOffset: 2 },
      { paragraphId: "p2", liveText: "", startOffset: 0, endOffset: 0 },
      { paragraphId: "p3", liveText: "çZ", startOffset: 0, endOffset: 2 },
    ]);
    expect(window.getSelection()?.toString()).not.toContain("Outside");
    expect(tool.selectDocumentText(["p1", "p3"])).toBe(false);
    expect(tool.readCrossParagraphSelection()).toHaveLength(3);
    toolbar.focus();
    expect(tool.selectDocumentText(["p1", "p2", "p3"])).toBe(false);
  });

  it("selects one paragraph using the existing local selection model", () => {
    const page = document.createElement("section");
    const editor = document.createElement("div");
    editor.tabIndex = 0;
    editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
    editor.dataset.writerParagraphId = "p1";
    editor.textContent = "A🙂ç";
    page.append(editor);
    document.body.append(page);
    editor.focus();
    const tool = new DomSelectionTool(new TextOffsetTool());
    expect(tool.selectDocumentText(["p1"])).toBe(true);
    expect(tool.readParagraphSelection(editor, "p1")).toEqual({
      paragraphId: "p1", startOffset: 0, endOffset: 3,
    });
  });

  it("does not restore history focus over an unrelated form control", () => {
    const input = document.createElement("input");
    document.body.append(input);
    input.focus();
    const tool = new DomSelectionTool(new TextOffsetTool());
    expect(tool.canRestoreHistoryFocus("p1")).toBe(false);
    input.blur();
    expect(tool.canRestoreHistoryFocus("p1")).toBe(true);
  });
});

describe("DomSelectionTool vertical range selection", () => {
  it("retains the desired page-relative column across a short line and horizontal scroll", () => {
    const page = document.createElement("section");
    const editors = ["abcdefgh", "x", "abcdefgh"].map((text, index) => {
      const editor = document.createElement("div");
      editor.tabIndex = 0;
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = "p" + (index + 1);
      editor.textContent = text;
      editor.style.lineHeight = "20px";
      page.append(editor);
      return editor;
    });
    document.body.append(page);
    const rect = (left: number, top: number, width: number, height: number) => ({
      left, top, width, height, right: left + width, bottom: top + height,
      x: left, y: top, toJSON: () => ({}),
    });
    let pageLeft = 100;
    vi.spyOn(page, "getBoundingClientRect").mockImplementation(() => rect(pageLeft, 100, 200, 100));
    editors.forEach((editor, index) => {
      vi.spyOn(editor, "getBoundingClientRect").mockImplementation(() =>
        rect(pageLeft, 100 + index * 40, 200, 20));
    });
    const createRange = document.createRange.bind(document);
    vi.spyOn(document, "createRange").mockImplementation(() => {
      const range = createRange();
      Object.defineProperty(range, "getBoundingClientRect", {
        value: () => {
          const index = editors.findIndex((editor) => editor.contains(range.startContainer));
          return rect(pageLeft + range.startOffset * 10, 100 + index * 40, 0, 20);
        },
      });
      return range;
    });
    const hit = vi.fn((x: number, y: number) => {
      const index = Math.round((y - 110) / 40);
      const editor = editors[index]!;
      const offset = Math.min(editor.textContent!.length, Math.round((x - pageLeft) / 10));
      const range = createRange();
      range.setStart(editor.firstChild!, offset);
      range.collapse(true);
      return range;
    });
    Object.defineProperty(document, "caretRangeFromPoint", { configurable: true, writable: true, value: hit });
    editors[0]!.focus();
    const selection = window.getSelection()!;
    selection.collapse(editors[0]!.firstChild!, 6);
    const tool = new DomSelectionTool(new TextOffsetTool());
    const ids = ["p1", "p2", "p3"];
    expect(tool.extendVerticalSelection(ids, "down")).toBe(true);
    expect(selection.focusOffset).toBe(1);
    pageLeft = 70;
    expect(tool.extendVerticalSelection(ids, "down")).toBe(true);
    expect(selection.focusNode).toBe(editors[2]!.firstChild);
    expect(selection.focusOffset).toBe(6);
    expect(hit.mock.calls.map(([x]) => x)).toEqual([160, 130]);
    expect(tool.extendVerticalSelection(ids, "up")).toBe(true);
    expect(tool.extendVerticalSelection(ids, "up")).toBe(true);
    expect(selection.isCollapsed).toBe(true);
    expect(selection.anchorOffset).toBe(6);
    // An external selection change must seed a new desired column.
    selection.collapse(editors[0]!.firstChild!, 2);
    expect(tool.extendVerticalSelection(ids, "down")).toBe(true);
    expect(hit.mock.calls.at(-1)?.[0]).toBe(90);
  });

  it("projects the focus column across adjacent paragraphs and preserves the original anchor", () => {
    const page = document.createElement("section");
    const source = document.createElement("div");
    const target = document.createElement("div");
    for (const [editor, id, text] of [[source, "p1", "abcdef"], [target, "p2", "A👩‍💻Z"]] as const) {
      editor.tabIndex = 0;
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = id;
      editor.textContent = text;
      editor.style.lineHeight = "20px";
      page.append(editor);
    }
    document.body.append(page);
    const rect = (left: number, top: number, width: number, height: number) => ({
      left, top, width, height, right: left + width, bottom: top + height,
      x: left, y: top, toJSON: () => ({}),
    });
    vi.spyOn(source, "getBoundingClientRect").mockReturnValue(rect(100, 100, 200, 20));
    vi.spyOn(target, "getBoundingClientRect").mockReturnValue(rect(100, 140, 200, 20));
    const createRange = document.createRange.bind(document);
    vi.spyOn(document, "createRange").mockImplementation(() => {
      const range = createRange();
      Object.defineProperty(range, "getBoundingClientRect", {
        value: () => rect(160, target.contains(range.startContainer) ? 140 : 100, 0, 20),
      });
      return range;
    });
    source.focus();
    const selection = window.getSelection()!;
    selection.collapse(source.firstChild!, 4);
    const hit = vi.fn((x: number, y: number) => {
      expect(x).toBe(160);
      const range = createRange();
      // Browser hit testing may point inside a combined emoji. Snap to a
      // grapheme boundary rather than splitting the user's character.
      range.setStart(y > 130 ? target.firstChild! : source.firstChild!, y > 130 ? 3 : 4);
      range.collapse(true);
      return range;
    });
    Object.defineProperty(document, "caretRangeFromPoint", { configurable: true, writable: true, value: hit });
    const tool = new DomSelectionTool(new TextOffsetTool());
    expect(tool.extendVerticalSelection(["p1", "p2"], "down")).toBe(true);
    expect(selection.anchorNode).toBe(source.firstChild);
    expect(selection.anchorOffset).toBe(4);
    expect(tool.readCrossParagraphSelection()?.at(-1)?.endOffset).toBe(1);
    expect(tool.extendVerticalSelection(["p1", "p2"], "up")).toBe(true);
    expect(selection.isCollapsed).toBe(true);
    expect(selection.anchorOffset).toBe(4);
    expect(hit).toHaveBeenCalledTimes(2);
  });

  it("keeps native movement within a single paragraph and blocks crossing an embedded object", () => {
    const page = document.createElement("section");
    const source = document.createElement("div");
    const target = document.createElement("div");
    for (const [editor, id] of [[source, "p1"], [target, "p2"]] as const) {
      editor.tabIndex = 0;
      editor.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
      editor.dataset.writerParagraphId = id;
      editor.textContent = "abc";
      editor.style.lineHeight = "20px";
    }
    page.append(source, document.createElement("figure"), target);
    document.body.append(page);
    const rect = (top: number, height: number) => ({
      left: 100, top, width: 200, height, right: 300, bottom: top + height,
      x: 100, y: top, toJSON: () => ({}),
    });
    vi.spyOn(source, "getBoundingClientRect").mockReturnValue(rect(100, 60));
    let caretTop = 100;
    const createRange = document.createRange.bind(document);
    vi.spyOn(document, "createRange").mockImplementation(() => {
      const range = createRange();
      Object.defineProperty(range, "getBoundingClientRect", { value: () => rect(caretTop, 20) });
      return range;
    });
    source.focus();
    window.getSelection()!.collapse(source.firstChild!, 1);
    const tool = new DomSelectionTool(new TextOffsetTool());
    expect(tool.extendVerticalSelection(["p1", "p2"], "down")).toBe(false);
    caretTop = 140;
    expect(tool.extendVerticalSelection(["p1", "p2"], "down")).toBe(true);
    expect(window.getSelection()?.isCollapsed).toBe(true);
  });
});

describe("DomSelectionTool adjacent paragraph selection", () => {
  it("projects the source caret X coordinate onto the target boundary line", () => {
    const source = document.createElement("div");
    source.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
    source.dataset.writerParagraphId = "p1";
    source.textContent = "abcdef";

    const target = document.createElement("div");
    target.dataset.writerParagraph = WRITER_PARAGRAPH_MARKER_VALUE;
    target.dataset.writerParagraphId = "p2";
    target.textContent = "uvwxyz";

    document.body.append(source, target);

    Object.defineProperty(source, "getBoundingClientRect", {
      value: () => ({
        x: 100,
        y: 100,
        left: 100,
        top: 100,
        right: 300,
        bottom: 130,
        width: 200,
        height: 30,
        toJSON: () => ({}),
      }),
    });
    Object.defineProperty(target, "getBoundingClientRect", {
      value: () => ({
        x: 100,
        y: 200,
        left: 100,
        top: 200,
        right: 300,
        bottom: 230,
        width: 200,
        height: 30,
        toJSON: () => ({}),
      }),
    });

    const sourceText = source.firstChild!;
    const selection = window.getSelection()!;
    const sourceRange = document.createRange();
    sourceRange.setStart(sourceText, 4);
    sourceRange.collapse(true);
    Object.defineProperty(sourceRange, "getBoundingClientRect", {
      value: () => ({
        x: 160,
        y: 104,
        left: 160,
        top: 104,
        right: 160,
        bottom: 124,
        width: 0,
        height: 20,
        toJSON: () => ({}),
      }),
    });
    selection.removeAllRanges();
    selection.addRange(sourceRange);

    const browserDocument = document as Document & {
      caretRangeFromPoint?: (x: number, y: number) => Range | null;
    };
    const caretRangeFromPoint = vi.fn((x: number, y: number) => {
      expect(x).toBe(160);
      expect(y).toBeGreaterThan(200);
      expect(y).toBeLessThan(230);
      const range = document.createRange();
      range.setStart(target.firstChild!, 2);
      range.collapse(true);
      return range;
    });
    browserDocument.caretRangeFromPoint = caretRangeFromPoint;

    const tool = new DomSelectionTool(new TextOffsetTool());
    const resolved = tool.adjacentParagraphSelection(source, "p2", "down");

    expect(caretRangeFromPoint).toHaveBeenCalledTimes(1);
    expect(resolved).toEqual({
      paragraphId: "p2",
      startOffset: 2,
      endOffset: 2,
    });
  });
});
