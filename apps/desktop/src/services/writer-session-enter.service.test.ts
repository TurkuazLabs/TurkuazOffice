// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/services/writer-session-enter.service.test.ts
// # 📌 Amac: Writer Enter akisi sonrasi yeni paragraf secimini ve caret gecisini regression testiyle sabitler
// # 📌 Modul - FileType: Test - TypeScript
// Version: 0.2.2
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
      { kind: "text", text: "ç🙂" }, { kind: "enter" }, { kind: "text", text: "x" },
    ];
    await service.splitParagraphFromEditor("p1", editor, pending);
    expect(splitParagraph).toHaveBeenNthCalledWith(2, "writer-document-1", "p2", 2, "ç🙂DEF", null);
    expect(replaceParagraphText).toHaveBeenNthCalledWith(2, "writer-document-1", "p3", "xDEF", null);
    expect(pending).toEqual([]);
    expect(repository.document()).toBe(final);
    expect(repository.selection()).toEqual({ paragraphId: "p3", startOffset: 1, endOffset: 1 });
    expect(focusAndRestoreParagraphSelection).toHaveBeenCalledTimes(1);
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
        activeWriterParagraph: vi.fn().mockImplementation(() => ({
          dataset: { writerParagraphId: activeParagraphId },
        })),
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

    activeParagraphId = "p9";
    repository.setSelection({
      paragraphId: "p9",
      startOffset: 2,
      endOffset: 2,
    });
    resolveSplit(split);
    await operation;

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
