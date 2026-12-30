// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/services/writer-session-enter.service.test.ts
// # 📌 Amac: Writer Enter akisi sonrasi yeni paragraf secimini ve caret gecisini regression testiyle sabitler
// # 📌 Modul - FileType: Test - TypeScript
// Version: 0.2.3
// Aciklama: DOM metni ve split tek native islemde tamamlandiktan sonra yeni paragrafin basina selection/focus tasindigini dogrular
// Bagimli Oldugu Katman: Service -> Repo -> Tool

import { describe, expect, it, vi } from "vitest";

import { WriterSessionRepository } from "../repositories/writer-session.repository";
import { TextOffsetTool } from "../tools/text-offset.tool";
import type {
  WriterDocumentView, WriterParagraphView, WriterPendingSplitInput,
} from "../views/writer-types";
import { WriterSessionService } from "./writer-session.service";

const STYLE = {
  bold: false,
  italic: false,
  underline: false,
  fontFamily: "Arial",
  fontSizeHalfPoints: 22,
} as const;

const PAGE_SETTINGS = {
  widthTwips: 11906,
  heightTwips: 16838,
  marginTopTwips: 1440,
  marginRightTwips: 1440,
  marginBottomTwips: 1440,
  marginLeftTwips: 1440,
} as const;

function paragraph(id: string, runId: string, text: string): WriterParagraphView {
  return {
    id,
    plainText: text,
    style: { alignment: "left" },
    runs: [{ id: runId, text, style: STYLE }],
  };
}

function document(
  revision: number,
  paragraphs: readonly WriterParagraphView[],
): WriterDocumentView {
  return {
    id: "writer-document-1",
    title: "Enter Test",
    revision,
    plainText: paragraphs.map((item) => item.plainText).join("\n"),
    sectionCount: 1,
    pageSettings: PAGE_SETTINGS,
    paragraphs,
    images: [],
  };
}

describe("WriterSessionService Enter paragraph split", () => {
  it("moves the session selection and browser caret to the new paragraph", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, [paragraph("p1", "r1", "")]));

    const split = document(1, [
      paragraph("p1", "r1", "abc"),
      paragraph("p2", "r2", ""),
    ]);

    const replaceParagraphText = vi.fn();
    const splitParagraph = vi.fn().mockResolvedValue(split);
    const focusAndRestoreParagraphSelection = vi.fn().mockReturnValue(true);
    const editor = {
      dataset: { writerParagraphId: "p1" },
    } as unknown as HTMLElement;

    const service = new WriterSessionService(
      repository,
      { replaceParagraphText, splitParagraph } as never,
      new TextOffsetTool(),
      {
        readParagraphSelection: vi.fn().mockReturnValue({
          paragraphId: "p1",
          startOffset: 3,
          endOffset: 3,
        }),
        plainText: vi.fn().mockReturnValue("abc"),
        activeWriterParagraph: vi.fn().mockReturnValue(editor),
        focusAndRestoreParagraphSelection,
      } as never,
      {} as never,
      {} as never,
      {} as never,
      {
        pageLayout: vi.fn().mockReturnValue({
          pageWidthPx: 794,
          pageHeightPx: 1123,
          marginTopPx: 96,
          marginRightPx: 96,
          marginBottomPx: 96,
          marginLeftPx: 96,
          scale: 1,
          zoomPercent: 100,
        }),
        resolveDocumentFonts: vi.fn().mockReturnValue([]),
      } as never,
      {} as never,
    );

    await service.splitParagraphFromEditor("p1", editor);

    expect(replaceParagraphText).not.toHaveBeenCalled();
    expect(splitParagraph).toHaveBeenCalledTimes(1);
    expect(splitParagraph).toHaveBeenCalledWith("writer-document-1", "p1", 3, "abc", null);
    expect(repository.document()).toBe(split);
    expect(repository.selection()).toEqual({
      paragraphId: "p2",
      startOffset: 0,
      endOffset: 0,
    });
    expect(focusAndRestoreParagraphSelection).toHaveBeenCalledTimes(1);
    expect(focusAndRestoreParagraphSelection).toHaveBeenCalledWith({
      paragraphId: "p2",
      startOffset: 0,
      endOffset: 0,
    });
  });

  it("replays buffered text and repeated Enter in order before moving the caret", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, [paragraph("p1", "r1", "abcDEF")]));
    const first = document(1, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "DEF")]);
    const typed = document(2, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "ç🙂DEF")]);
    const second = document(3, [
      paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "ç🙂"), paragraph("p3", "r3", "DEF"),
    ]);
    const final = document(4, [
      paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "ç🙂"), paragraph("p3", "r3", "xDEF"),
    ]);
    const splitParagraph = vi.fn().mockResolvedValueOnce(first).mockResolvedValueOnce(second);
    const replaceParagraphText = vi.fn().mockResolvedValueOnce(typed).mockResolvedValueOnce(final);
    const focusAndRestoreParagraphSelection = vi.fn().mockReturnValue(true);
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const service = new WriterSessionService(
      repository, { splitParagraph, replaceParagraphText } as never, new TextOffsetTool(),
      {
        readParagraphSelection: vi.fn().mockReturnValue({ paragraphId: "p1", startOffset: 3, endOffset: 3 }),
        plainText: vi.fn().mockReturnValue("abcDEF"),
        activeWriterParagraph: vi.fn().mockReturnValue(editor),
        focusAndRestoreParagraphSelection,
      } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const pending: WriterPendingSplitInput[] = [
      { kind: "text", text: "ç" }, { kind: "text", text: "🙂" },
      { kind: "enter" }, { kind: "text", text: "x" },
    ];
    await service.splitParagraphFromEditor("p1", editor, pending);
    expect(splitParagraph).toHaveBeenNthCalledWith(2, "writer-document-1", "p2", 2, "ç🙂DEF", null);
    expect(replaceParagraphText).toHaveBeenCalledTimes(2);
    expect(replaceParagraphText).toHaveBeenNthCalledWith(1, "writer-document-1", "p2", "ç🙂DEF", null);
    expect(replaceParagraphText).toHaveBeenNthCalledWith(2, "writer-document-1", "p3", "xDEF", null);
    expect(pending).toEqual([]);
    expect(repository.document()).toBe(final);
    expect(repository.selection()).toEqual({ paragraphId: "p3", startOffset: 1, endOffset: 1 });
    expect(focusAndRestoreParagraphSelection).toHaveBeenCalledTimes(1);
  });

  it.each([false, true])("keeps arrivals during grouped native typing and preserves failures=%s", async (failWrite) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, [paragraph("p1", "r1", "abcDEF")]));
    const first = document(1, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "DEF")]);
    const typed = document(2, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "ç🙂DEF")]);
    const final = document(3, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "ç🙂xDEF")]);
    let resolveWrite!: (value: WriterDocumentView) => void;
    let rejectWrite!: (reason: Error) => void;
    const write = new Promise<WriterDocumentView>((resolve, reject) => {
      resolveWrite = resolve;
      rejectWrite = reject;
    });
    const splitParagraph = vi.fn().mockResolvedValue(first);
    const replaceParagraphText = vi.fn().mockReturnValueOnce(write).mockResolvedValueOnce(final);
    const focusAndRestoreParagraphSelection = vi.fn().mockReturnValue(true);
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const service = new WriterSessionService(
      repository, { splitParagraph, replaceParagraphText } as never, new TextOffsetTool(),
      {
        readParagraphSelection: vi.fn().mockReturnValue({ paragraphId: "p1", startOffset: 3, endOffset: 3 }),
        plainText: vi.fn().mockReturnValue("abcDEF"),
        activeWriterParagraph: vi.fn().mockReturnValue(editor),
        focusAndRestoreParagraphSelection,
      } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const pending: WriterPendingSplitInput[] = [
      { kind: "text", text: "ç" }, { kind: "text", text: "🙂" },
    ];
    const operation = service.splitParagraphFromEditor("p1", editor, pending);
    await vi.waitFor(() => expect(replaceParagraphText).toHaveBeenCalledTimes(1));
    expect(replaceParagraphText).toHaveBeenNthCalledWith(1, "writer-document-1", "p2", "ç🙂DEF", null);
    pending.push({ kind: "text", text: "x" });
    expect(pending).toHaveLength(3);
    if (failWrite) {
      rejectWrite(new Error("group write failed"));
    } else {
      resolveWrite(typed);
    }
    await operation;
    if (failWrite) {
      expect(pending).toEqual([
        { kind: "text", text: "ç" }, { kind: "text", text: "🙂" }, { kind: "text", text: "x" },
      ]);
      expect(repository.document()).toBe(first);
      expect(repository.status()).toBe("error");
      expect(replaceParagraphText).toHaveBeenCalledTimes(1);
      expect(focusAndRestoreParagraphSelection).not.toHaveBeenCalled();
    } else {
      expect(pending).toEqual([]);
      expect(replaceParagraphText).toHaveBeenCalledTimes(2);
      expect(replaceParagraphText).toHaveBeenNthCalledWith(2, "writer-document-1", "p2", "ç🙂xDEF", null);
      expect(repository.document()).toBe(final);
      expect(repository.selection()).toEqual({ paragraphId: "p2", startOffset: 3, endOffset: 3 });
    }
  });

  it.each([false, true])("preserves repeated Enter and new input during a pending split (failure=%s)", async (failSplit) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, [paragraph("p1", "r1", "abcDEF")]));
    const first = document(1, [
      paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "DEF"),
    ]);
    const second = document(2, [
      paragraph("p1", "r1", "abc"), paragraph("p2", "r2", ""),
      paragraph("p3", "r3", "DEF"),
    ]);
    const third = document(3, [
      paragraph("p1", "r1", "abc"), paragraph("p2", "r2", ""),
      paragraph("p3", "r3", ""), paragraph("p4", "r4", "DEF"),
    ]);
    const final = document(4, [
      paragraph("p1", "r1", "abc"), paragraph("p2", "r2", ""),
      paragraph("p3", "r3", ""), paragraph("p4", "r4", "ç🙂DEF"),
    ]);
    let resolveSplit!: (value: WriterDocumentView) => void;
    let rejectSplit!: (reason: Error) => void;
    const delayed = new Promise<WriterDocumentView>((resolve, reject) => {
      resolveSplit = resolve;
      rejectSplit = reject;
    });
    const splitParagraph = vi.fn()
      .mockResolvedValueOnce(first).mockReturnValueOnce(delayed).mockResolvedValueOnce(third);
    const replaceParagraphText = vi.fn().mockResolvedValue(final);
    const focusAndRestoreParagraphSelection = vi.fn().mockReturnValue(true);
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const service = new WriterSessionService(
      repository, { splitParagraph, replaceParagraphText } as never, new TextOffsetTool(),
      {
        readParagraphSelection: vi.fn().mockReturnValue({ paragraphId: "p1", startOffset: 3, endOffset: 3 }),
        plainText: vi.fn().mockReturnValue("abcDEF"),
        activeWriterParagraph: vi.fn().mockReturnValue(editor),
        focusAndRestoreParagraphSelection,
      } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const pending: WriterPendingSplitInput[] = [{ kind: "enter" }];
    const operation = service.splitParagraphFromEditor("p1", editor, pending);
    await vi.waitFor(() => expect(splitParagraph).toHaveBeenCalledTimes(2));
    expect(repository.document()).toBe(first);
    expect(splitParagraph).toHaveBeenNthCalledWith(2, "writer-document-1", "p2", 0, "DEF", null);
    // Arrivals while the structural IPC is outstanding must stay ordered.
    pending.push({ kind: "enter" }, { kind: "text", text: "ç🙂" });
    const flush = service.flushFocusedParagraph();
    expect(flush).toBe(operation);
    expect(replaceParagraphText).not.toHaveBeenCalled();
    if (failSplit) {
      rejectSplit(new Error("pending split failed"));
    } else {
      resolveSplit(second);
    }
    await Promise.all([operation, flush]);
    if (failSplit) {
      expect(repository.document()).toBe(first);
      expect(repository.status()).toBe("error");
      expect(pending).toEqual([
        { kind: "enter" }, { kind: "enter" }, { kind: "text", text: "ç🙂" },
      ]);
      expect(splitParagraph).toHaveBeenCalledTimes(2);
      expect(replaceParagraphText).not.toHaveBeenCalled();
      expect(focusAndRestoreParagraphSelection).not.toHaveBeenCalled();
    } else {
      expect(splitParagraph).toHaveBeenCalledTimes(3);
      expect(splitParagraph).toHaveBeenNthCalledWith(3, "writer-document-1", "p3", 0, "DEF", null);
      expect(replaceParagraphText).toHaveBeenCalledTimes(1);
      expect(replaceParagraphText).toHaveBeenCalledWith("writer-document-1", "p4", "ç🙂DEF", null);
      expect(pending).toEqual([]);
      expect(repository.document()).toBe(final);
      expect(repository.selection()).toEqual({ paragraphId: "p4", startOffset: 2, endOffset: 2 });
      expect(focusAndRestoreParagraphSelection).toHaveBeenCalledTimes(1);
    }
  });

  it("deletes complete graphemes and merges at the paragraph boundary during replay", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, [paragraph("p1", "r1", "abc👩‍💻Z")]));
    const first = document(1, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "👩‍💻Z")]);
    const typed = document(2, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "e\u0301👩‍💻Z")]);
    const backward = document(3, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "👩‍💻Z")]);
    const forward = document(4, [paragraph("p1", "r1", "abc"), paragraph("p2", "r2", "Z")]);
    const merged = document(5, [paragraph("p1", "r1", "abcZ")]);
    const splitParagraph = vi.fn().mockResolvedValue(first);
    const replaceParagraphText = vi.fn().mockResolvedValue(typed);
    const replaceRangeWithStyledRuns = vi.fn().mockResolvedValueOnce(backward).mockResolvedValueOnce(forward);
    const mergeWithPrevious = vi.fn().mockResolvedValue(merged);
    const focusAndRestoreParagraphSelection = vi.fn().mockReturnValue(true);
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const service = new WriterSessionService(
      repository, { splitParagraph, replaceParagraphText, replaceRangeWithStyledRuns, mergeWithPrevious } as never,
      new TextOffsetTool(),
      {
        readParagraphSelection: vi.fn().mockReturnValue({ paragraphId: "p1", startOffset: 3, endOffset: 3 }),
        plainText: vi.fn().mockReturnValue("abc👩‍💻Z"),
        activeWriterParagraph: vi.fn().mockReturnValue(editor),
        focusAndRestoreParagraphSelection,
      } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const pending: WriterPendingSplitInput[] = [
      { kind: "text", text: "e\u0301" }, { kind: "backspace" },
      { kind: "delete" }, { kind: "backspace" },
    ];
    await service.splitParagraphFromEditor("p1", editor, pending);
    expect(replaceRangeWithStyledRuns).toHaveBeenNthCalledWith(1, "writer-document-1", "p2", 0, 2, [], 2);
    expect(replaceRangeWithStyledRuns).toHaveBeenNthCalledWith(2, "writer-document-1", "p2", 0, 3, [], 3);
    expect(mergeWithPrevious).toHaveBeenCalledWith("writer-document-1", "p2");
    expect(pending).toEqual([]);
    expect(repository.document()).toBe(merged);
    expect(repository.selection()).toEqual({ paragraphId: "p1", startOffset: 3, endOffset: 3 });
  });

  it("preserves a newer focus choice while the split request is pending", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, [paragraph("p1", "r1", "")]));

    const split = document(1, [
      paragraph("p1", "r1", "abc"),
      paragraph("p2", "r2", ""),
    ]);

    let resolveSplit!: (value: WriterDocumentView) => void;
    const splitPromise = new Promise<WriterDocumentView>((resolve) => {
      resolveSplit = resolve;
    });
    const replaceParagraphText = vi.fn();
    const splitParagraph = vi.fn().mockReturnValue(splitPromise);
    const focusAndRestoreParagraphSelection = vi.fn().mockReturnValue(true);
    let activeParagraphId = "p1";
    const editor = {
      dataset: { writerParagraphId: "p1" },
    } as unknown as HTMLElement;

    const service = new WriterSessionService(
      repository,
      { replaceParagraphText, splitParagraph } as never,
      new TextOffsetTool(),
      {
        readParagraphSelection: vi.fn().mockReturnValue({
          paragraphId: "p1",
          startOffset: 3,
          endOffset: 3,
        }),
        plainText: vi.fn().mockReturnValue("abc"),
        activeWriterParagraph: vi.fn().mockImplementation(() =>
          activeParagraphId === "p1" ? editor : { dataset: { writerParagraphId: activeParagraphId } },
        ),
        focusAndRestoreParagraphSelection,
      } as never,
      {} as never,
      {} as never,
      {} as never,
      {
        pageLayout: vi.fn().mockReturnValue({
          pageWidthPx: 794,
          pageHeightPx: 1123,
          marginTopPx: 96,
          marginRightPx: 96,
          marginBottomPx: 96,
          marginLeftPx: 96,
          scale: 1,
          zoomPercent: 100,
        }),
        resolveDocumentFonts: vi.fn().mockReturnValue([]),
      } as never,
      {} as never,
    );

    const operation = service.splitParagraphFromEditor("p1", editor);
    await vi.waitFor(() => {
      expect(splitParagraph).toHaveBeenCalledTimes(1);
    });

    // A file command flushing the still-active source editor must await
    // the split rather than queue a stale full-text replacement behind it.
    const flush = service.flushFocusedParagraph();
    expect(flush).toBe(operation);
    activeParagraphId = "p9";
    repository.setSelection({
      paragraphId: "p9",
      startOffset: 2,
      endOffset: 2,
    });
    resolveSplit(split);
    await Promise.all([operation, flush]);

    expect(replaceParagraphText).not.toHaveBeenCalled();
    expect(repository.document()).toBe(split);
    expect(repository.selection()).toEqual({
      paragraphId: "p9",
      startOffset: 2,
      endOffset: 2,
    });
    expect(focusAndRestoreParagraphSelection).not.toHaveBeenCalled();
  });
});
