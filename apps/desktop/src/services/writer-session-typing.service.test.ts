// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/services/writer-session-typing.service.test.ts
// # 📌 Amac: Writer canli yazim sirasinda canonical revision ve dirty durumunu dogrular
// # 📌 Modul - FileType: Test - TypeScript
// Version: 0.2.17
// Aciklama: Her basarili native commit kaydedilir; sonraki hata dirty durumunu silmez
// Bagimli Oldugu Katman: Service -> Repo -> Tool

import { describe, expect, it, vi } from "vitest";

import { WriterSessionRepository } from "../repositories/writer-session.repository";
import { TextOffsetTool } from "../tools/text-offset.tool";
import type { WriterDocumentView, WriterParagraphView } from "../views/writer-types";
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

function paragraph(text: string): WriterParagraphView {
  return {
    id: "p1",
    plainText: text,
    style: { alignment: "left" },
    runs: [{ id: "r1", text, style: STYLE }],
  };
}

function document(revision: number, text: string): WriterDocumentView {
  return {
    id: "writer-typing-test",
    title: "Typing",
    revision,
    plainText: text,
    sectionCount: 1,
    pageSettings: PAGE_SETTINGS,
    paragraphs: [paragraph(text)],
    images: [],
  };
}

describe("WriterSessionService live typing synchronization", () => {
  it.each([false, true])("keeps canonical typing revisions when next write fails=%s", async (failSecond) => {
    const repository = new WriterSessionRepository();
    const initial = document(0, "a");
    repository.setNewDocument(initial);

    let liveText = "ab";
    const editor = {
      dataset: { writerParagraphId: "p1" },
    } as unknown as HTMLElement;

    let resolveFirst!: (value: WriterDocumentView) => void;
    const firstPromise = new Promise<WriterDocumentView>((resolve) => {
      resolveFirst = resolve;
    });

    let resolveSecond!: (value: WriterDocumentView) => void;
    let rejectSecond!: (reason: Error) => void;
    const secondPromise = new Promise<WriterDocumentView>((resolve, reject) => {
      resolveSecond = resolve;
      rejectSecond = reject;
    });

    const replaceParagraphText = vi
      .fn()
      .mockReturnValueOnce(firstPromise)
      .mockReturnValueOnce(secondPromise);

    const service = new WriterSessionService(
      repository,
      { replaceParagraphText } as never,
      new TextOffsetTool(),
      {
        plainText: vi.fn().mockImplementation(() => liveText),
        readParagraphSelection: vi.fn().mockImplementation(() => ({
          paragraphId: "p1",
          startOffset: liveText.length,
          endOffset: liveText.length,
        })),
        activeWriterParagraph: vi.fn().mockReturnValue(editor),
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

    const firstCommit = service.commitParagraphFromEditor("p1", editor);
    await vi.waitFor(() => {
      expect(replaceParagraphText).toHaveBeenCalledTimes(1);
    });

    liveText = "abc";
    const secondCommit = service.commitParagraphFromEditor("p1", editor);

    resolveFirst(document(1, "ab"));
    await firstCommit;

    expect(repository.document()?.revision).toBe(1);
    expect(repository.document()?.paragraphs[0]?.plainText).toBe("ab");
    expect(repository.dirty()).toBe(true);

    await vi.waitFor(() => {
      expect(replaceParagraphText).toHaveBeenCalledTimes(2);
    });
    if (failSecond) {
      rejectSecond(new Error("write failed"));
    } else {
      resolveSecond(document(2, "abc"));
    }
    await secondCommit;

    expect(replaceParagraphText).toHaveBeenNthCalledWith(
      1,
      "writer-typing-test",
      "p1",
      "ab",
      null,
    );
    expect(replaceParagraphText).toHaveBeenNthCalledWith(
      2,
      "writer-typing-test",
      "p1",
      "abc",
      null,
    );
    expect(repository.document()?.revision).toBe(failSecond ? 1 : 2);
    expect(repository.document()?.paragraphs[0]?.plainText).toBe(failSecond ? "ab" : "abc");
    expect(repository.dirty()).toBe(true);
  });

  it.each([
    "saveDocument", "saveDocumentAs", "createDocument", "openDocument",
    "exportDocx", "exportPdf", "openPrintPreview", "printDocument",
  ] as const)("blocks %s while focused text is unacknowledged and permits explicit save retry", async (command) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const liveText = "abç🙂";
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const accepted = document(1, liveText);
    const replaceParagraphText = vi.fn()
      .mockRejectedValueOnce({ code: "write-failed" })
      .mockResolvedValueOnce(accepted);
    const saveDocument = vi.fn().mockResolvedValue({ document: accepted, path: "fixture.tko" });
    const createDocument = vi.fn();
    const openDocument = vi.fn();
    const exportDocx = vi.fn();
    const exportPdf = vi.fn();
    const saveTko = vi.fn().mockResolvedValue("fixture.tko");
    const openTko = vi.fn();
    const saveDocx = vi.fn();
    const savePdf = vi.fn();
    const confirmDiscard = vi.fn();
    const print = vi.fn();
    const service = new WriterSessionService(
      repository,
      { replaceParagraphText, saveDocument, createDocument, openDocument, exportDocx, exportPdf,
        getFileSession: vi.fn().mockResolvedValue(null), recordRecentFile: vi.fn().mockResolvedValue([]) } as never,
      new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(editor),
        plainText: vi.fn().mockReturnValue(liveText), readParagraphSelection: vi.fn().mockReturnValue(null) } as never,
      { saveTko, openTko, saveDocx, savePdf, confirmDiscard } as never,
      {} as never, { print } as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      { text: vi.fn().mockReturnValue("fixture") } as never,
    );

    await service[command]();
    for (const operation of [saveDocument, createDocument, openDocument, exportDocx, exportPdf,
      saveTko, openTko, saveDocx, savePdf, confirmDiscard, print]) {
      expect(operation).not.toHaveBeenCalled();
    }
    expect(repository.document()?.revision).toBe(0);
    expect(repository.status()).toBe("error");
    expect(repository.errorCode()).toBe("write-failed");
    expect(repository.printPreviewLayout()).toBeNull();

    // Retry the original canonical commit path with the still-focused draft.
    await service.saveDocument();
    expect(replaceParagraphText).toHaveBeenCalledTimes(2);
    expect(replaceParagraphText).toHaveBeenNthCalledWith(2, "writer-typing-test", "p1", liveText, null);
    expect(saveDocument).toHaveBeenCalledExactlyOnceWith("writer-typing-test", "fixture.tko");
    expect(repository.document()?.plainText).toBe(liveText);
    expect(repository.savedRevision()).toBe(1);
    expect(repository.dirty()).toBe(false);
  });

  it.each([false, true])("flushes a focused draft before undo and aborts on failed write=%s", async (failWrite) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    let liveText = "ab";
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const replaceParagraphText = failWrite
      ? vi.fn().mockRejectedValue(new Error("write failed"))
      : vi.fn().mockResolvedValue(document(1, "ab"));
    const undo = vi.fn().mockImplementation(async () => {
      liveText = "a";
      return document(2, "a");
    });
    const redo = vi.fn().mockImplementation(async () => {
      liveText = "ab";
      return document(3, "ab");
    });
    const service = new WriterSessionService(
      repository, { replaceParagraphText, undo, redo } as never, new TextOffsetTool(),
      {
        plainText: vi.fn().mockImplementation(() => liveText),
        readParagraphSelection: vi.fn().mockReturnValue(null),
        activeWriterParagraph: vi.fn().mockReturnValue(editor),
      } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const backward = service.undo();
    const forward = service.redo();
    await Promise.all([backward, forward]);

    expect(replaceParagraphText).toHaveBeenCalledTimes(1);
    if (failWrite) {
      expect(undo).not.toHaveBeenCalled();
      expect(redo).not.toHaveBeenCalled();
      expect(repository.document()?.revision).toBe(0);
      expect(repository.status()).toBe("error");
      expect(liveText).toBe("ab");
    } else {
      expect(undo).toHaveBeenCalledWith("writer-typing-test");
      expect(redo).toHaveBeenCalledWith("writer-typing-test");
      expect(repository.document()?.revision).toBe(3);
      expect(repository.document()?.plainText).toBe("ab");
    }
  });

  it.each([true, false])("restores the split caret without stealing focus=%s", async (canFocus) => {
    const repository = new WriterSessionRepository();
    const before = {
      ...document(1, "A🙂"),
      plainText: "A🙂\nçZ",
      paragraphs: [paragraph("A🙂"), { ...paragraph("çZ"), id: "p2" }],
    };
    repository.setNewDocument(before);
    repository.setSelection({ paragraphId: "p2", startOffset: 0, endOffset: 0 });
    const restored = document(2, "A🙂çZ");
    const undo = vi.fn().mockResolvedValue(restored);
    const focusAndRestoreParagraphSelection = vi.fn().mockReturnValue(true);
    const service = new WriterSessionService(
      repository, { undo } as never, new TextOffsetTool(),
      {
        activeWriterParagraph: vi.fn().mockReturnValue(null),
        canRestoreHistoryFocus: vi.fn().mockReturnValue(canFocus),
        focusAndRestoreParagraphSelection,
      } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    await service.undo(true);
    expect(repository.document()).toBe(restored);
    expect(repository.selection()).toEqual({ paragraphId: "p1", startOffset: 2, endOffset: 2 });
    expect(focusAndRestoreParagraphSelection).toHaveBeenCalledTimes(canFocus ? 1 : 0);
  });

  it("clamps a backward selection on shorter history text", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(1, "A🙂çZ"));
    repository.setSelection({ paragraphId: "p1", startOffset: 1, endOffset: 4, direction: "backward" });
    const undo = vi.fn().mockResolvedValue(document(2, "A🙂"));
    const service = new WriterSessionService(
      repository, { undo } as never, new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(null) } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    await service.undo();
    expect(repository.selection()).toEqual({ paragraphId: "p1", startOffset: 1, endOffset: 2, direction: "backward" });
  });

  it.each([false, true])("guards a clipboard edit behind a pending draft flush (write fails=%s)", async (failWrite) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "AB"));
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const replaceParagraphText = failWrite
      ? vi.fn().mockRejectedValue(new Error("write failed"))
      : vi.fn().mockResolvedValue(document(1, "A🙂çB"));
    const replaceRangeWithStyledRuns = vi.fn().mockResolvedValue(document(2, "AB"));
    const service = new WriterSessionService(
      repository, { replaceParagraphText, replaceRangeWithStyledRuns } as never, new TextOffsetTool(),
      { plainText: vi.fn().mockReturnValue("A🙂çB"), readParagraphSelection: vi.fn().mockReturnValue(null) } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const flush = service.commitParagraphFromEditor("p1", editor);
    const cut = service.replaceSelectionWithStyledRuns("p1", 1, 3, [],
      { documentId: "writer-typing-test", paragraphText: "A🙂çB" });
    await Promise.all([flush, cut]);
    if (failWrite) {
      expect(replaceRangeWithStyledRuns).not.toHaveBeenCalled();
      expect(repository.document()?.revision).toBe(0);
      expect(repository.status()).toBe("error");
    } else {
      expect(replaceRangeWithStyledRuns).toHaveBeenCalledWith("writer-typing-test", "p1", 1, 3, [], 1);
      expect(repository.document()?.revision).toBe(2);
      expect(repository.selection()).toEqual({ paragraphId: "p1", startOffset: 1, endOffset: 1 });
    }
  });

  it.each([false, true])("deletes a canonical multi-paragraph range and rejects stale text=%s", async (dirty) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument({
      ...document(0, "A🙂"),
      plainText: "A🙂\nçZ",
      paragraphs: [paragraph("A🙂"), { ...paragraph("çZ"), id: "p2" }],
    });
    const deleteCrossParagraphRange = vi.fn().mockResolvedValue(document(1, "AZ"));
    const service = new WriterSessionService(
      repository, { deleteCrossParagraphRange } as never, new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(null) } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    await service.deleteCrossParagraphSelection([
      { paragraphId: "p1", liveText: "A🙂", startOffset: 1, endOffset: 2 },
      { paragraphId: "p2", liveText: dirty ? "xZ" : "çZ", startOffset: 0, endOffset: 1 },
    ]);
    if (dirty) {
      expect(deleteCrossParagraphRange).not.toHaveBeenCalled();
      expect(repository.document()?.revision).toBe(0);
      expect(repository.status()).toBe("error");
    } else {
      expect(deleteCrossParagraphRange).toHaveBeenCalledWith("writer-typing-test", "p1", 1, "p2", 1, 0);
      expect(repository.document()?.plainText).toBe("AZ");
      expect(repository.selection()).toEqual({ paragraphId: "p1", startOffset: 1, endOffset: 1 });
    }
  });

  it.each(["success", "initial", "replay"] as const)("preserves buffered cross-range typing when outcome is %s", async (outcome) => {
    const repository = new WriterSessionRepository();
    const initial = {
      ...document(0, "A🙂"),
      plainText: "A🙂\nçZ",
      paragraphs: [paragraph("A🙂"), { ...paragraph("çZ"), id: "p2" }],
    };
    repository.setNewDocument(initial);
    const slices = [
      { paragraphId: "p1", liveText: "A🙂", startOffset: 1, endOffset: 2 },
      { paragraphId: "p2", liveText: "çZ", startOffset: 0, endOffset: 1 },
    ];
    let resolveFirst!: (value: WriterDocumentView) => void;
    let rejectFirst!: (reason: Error) => void;
    const first = new Promise<WriterDocumentView>((resolve, reject) => {
      resolveFirst = resolve;
      rejectFirst = reject;
    });
    let resolveReplay!: (value: WriterDocumentView) => void;
    let rejectReplay!: (reason: Error) => void;
    const replay = new Promise<WriterDocumentView>((resolve, reject) => {
      resolveReplay = resolve;
      rejectReplay = reject;
    });
    const replaceCrossParagraphRange = vi.fn().mockReturnValue(first);
    const replaceRangeWithStyledRuns = vi.fn().mockReturnValueOnce(replay)
      .mockResolvedValueOnce(document(3, "Aç🙂xyZ"));
    const service = new WriterSessionService(
      repository, { replaceCrossParagraphRange, replaceRangeWithStyledRuns } as never, new TextOffsetTool(),
      {
        activeWriterParagraph: vi.fn().mockReturnValue(null),
        readCrossParagraphSelection: vi.fn().mockReturnValue(slices),
      } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const pending = ["ç"];
    const operation = service.typeOverCrossParagraphSelection(pending);
    expect(operation).not.toBeNull();
    await vi.waitFor(() => expect(replaceCrossParagraphRange).toHaveBeenCalledTimes(1));
    pending.push("🙂", "x");
    if (outcome === "initial") {
      rejectFirst(new Error("initial write failed"));
      await operation;
      expect(pending).toEqual(["ç", "🙂", "x"]);
      expect(repository.document()).toBe(initial);
      expect(replaceRangeWithStyledRuns).not.toHaveBeenCalled();
      return;
    }
    resolveFirst(document(1, "AçZ"));
    await vi.waitFor(() => expect(replaceRangeWithStyledRuns).toHaveBeenCalledTimes(1));
    expect(replaceRangeWithStyledRuns).toHaveBeenNthCalledWith(
      1, "writer-typing-test", "p1", 2, 2, [{ text: "🙂x", style: STYLE }], 1,
    );
    pending.push("y");
    if (outcome === "replay") {
      rejectReplay(new Error("replay failed"));
      await operation;
      expect(pending).toEqual(["🙂", "x", "y"]);
      expect(repository.document()?.plainText).toBe("AçZ");
      expect(repository.status()).toBe("error");
    } else {
      resolveReplay(document(2, "Aç🙂xZ"));
      await operation;
      expect(replaceRangeWithStyledRuns).toHaveBeenNthCalledWith(
        2, "writer-typing-test", "p1", 4, 4, [{ text: "y", style: STYLE }], 2,
      );
      expect(pending).toEqual([]);
      expect(repository.document()?.plainText).toBe("Aç🙂xyZ");
      expect(repository.selection()).toEqual({ paragraphId: "p1", startOffset: 5, endOffset: 5 });
    }
  });

  it("replaces a cross-paragraph selection and positions the caret before the suffix", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument({
      ...document(0, "A🙂"),
      plainText: "A🙂\nçZ",
      paragraphs: [paragraph("A🙂"), { ...paragraph("çZ"), id: "p2" }],
    });
    const result = {
      ...document(1, "Ax"),
      plainText: "Ax\n🙂Z",
      paragraphs: [paragraph("Ax"), { ...paragraph("🙂Z"), id: "p3" }],
    };
    const replaceCrossParagraphRange = vi.fn().mockResolvedValue(result);
    const service = new WriterSessionService(
      repository, { replaceCrossParagraphRange } as never, new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(null) } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const runs = [{ text: "x\n🙂", style: STYLE }];
    await service.replaceCrossParagraphSelection([
      { paragraphId: "p1", liveText: "A🙂", startOffset: 1, endOffset: 2 },
      { paragraphId: "p2", liveText: "çZ", startOffset: 0, endOffset: 1 },
    ], runs);
    expect(replaceCrossParagraphRange).toHaveBeenCalledWith("writer-typing-test", "p1", 1, "p2", 1, runs, 0);
    expect(repository.document()).toBe(result);
    expect(repository.selection()).toEqual({ paragraphId: "p3", startOffset: 1, endOffset: 1 });
  });

  it("restores the caret before the suffix of a multiline paste", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "AB"));
    const pasted = {
      ...document(1, "A🙂"),
      plainText: "A🙂\n\nçB",
      paragraphs: [
        paragraph("A🙂"),
        { ...paragraph(""), id: "p2" },
        { ...paragraph("çB"), id: "p3" },
      ],
    };
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const replaceRangeWithStyledRuns = vi.fn().mockResolvedValue(pasted);
    const focusAndRestoreParagraphSelection = vi.fn().mockReturnValue(true);
    const service = new WriterSessionService(
      repository, { replaceRangeWithStyledRuns } as never, new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(editor), focusAndRestoreParagraphSelection } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const runs = [{ text: "🙂\n\nç", style: STYLE }];
    await service.replaceSelectionWithStyledRuns("p1", 1, 1, runs,
      { documentId: "writer-typing-test", paragraphText: "AB" });
    expect(replaceRangeWithStyledRuns).toHaveBeenCalledWith("writer-typing-test", "p1", 1, 1, runs, 0, true);
    expect(repository.selection()).toEqual({ paragraphId: "p3", startOffset: 1, endOffset: 1 });
    expect(focusAndRestoreParagraphSelection).toHaveBeenCalledWith({ paragraphId: "p3", startOffset: 1, endOffset: 1 });
  });

  it("does not apply clipboard edits to another document with the same paragraph ID", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "AB"));
    const replaceRangeWithStyledRuns = vi.fn();
    const insertImageData = vi.fn();
    const service = new WriterSessionService(
      repository, { replaceRangeWithStyledRuns, insertImageData } as never, new TextOffsetTool(),
      {} as never, {} as never, {} as never, {} as never, {} as never, {} as never,
    );
    const guard = { documentId: "writer-typing-test", paragraphText: "AB" };
    const cut = service.replaceSelectionWithStyledRuns("p1", 0, 1, [], guard);
    const image = service.insertImageData("p1", "image/png", [1], "", guard);
    repository.setNewDocument({ ...document(0, "AB"), id: "other-document" });
    await Promise.all([cut, image]);
    expect(replaceRangeWithStyledRuns).not.toHaveBeenCalled();
    expect(insertImageData).not.toHaveBeenCalled();
  });

  it("does not apply queued history to a different document", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const undo = vi.fn();
    const redo = vi.fn();
    const service = new WriterSessionService(
      repository, { undo, redo } as never, new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(null) } as never,
      {} as never, {} as never, {} as never, {} as never, {} as never,
    );
    const pendingUndo = service.undo();
    const pendingRedo = service.redo();
    repository.setNewDocument({ ...document(0, "different"), id: "other-document" });
    await Promise.all([pendingUndo, pendingRedo]);
    expect(undo).not.toHaveBeenCalled();
    expect(redo).not.toHaveBeenCalled();
    expect(repository.document()?.plainText).toBe("different");
  });

  it.each([false, true])("flushes the mounted debounce before recovery and reports a failed draft=%s", async (failWrite) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const replaceParagraphText = failWrite
      ? vi.fn().mockRejectedValue(new Error("write failed"))
      : vi.fn().mockResolvedValue(document(1, "aç🙂"));
    const createRecoverySnapshot = vi.fn().mockResolvedValue({
      snapshotId: "snapshot-1", documentId: "writer-typing-test", title: "Typing",
      sourcePath: null, persistedRevision: 0, recoveryRevision: 1, createdAtUnixMs: 1,
    });
    const service = new WriterSessionService(
      repository, { replaceParagraphText, createRecoverySnapshot } as never, new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(editor),
        plainText: vi.fn().mockReturnValue("aç🙂"), readParagraphSelection: vi.fn().mockReturnValue(null) } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const flush = vi.fn().mockImplementationOnce(() => {
      void service.commitParagraphFromEditor("p1", editor, "word-group");
      return { paragraphId: "p1", text: "aç🙂" };
    }).mockReturnValue(null);
    const unregister = service.registerRecoveryDraftFlusher(editor, flush);
    const firstTick = service.autosaveRecovery();
    const secondTick = service.autosaveRecovery();
    expect(secondTick).toBe(firstTick);
    await Promise.all([firstTick, secondTick]);
    expect(replaceParagraphText).toHaveBeenCalledExactlyOnceWith("writer-typing-test", "p1", "aç🙂", null, "word-group");
    if (failWrite) {
      expect(createRecoverySnapshot).not.toHaveBeenCalled();
      expect(repository.recoveryRevision()).toBeNull();
      expect(repository.recoveryErrorCode()).not.toBeNull();
    } else {
      expect(createRecoverySnapshot).toHaveBeenCalledExactlyOnceWith("writer-typing-test", null, 0);
      expect(repository.recoveryRevision()).toBe(1);
      expect(repository.recoveryErrorCode()).toBeNull();
    }
    expect(flush).toHaveBeenCalledTimes(1);
    await service.autosaveRecovery();
    expect(flush).toHaveBeenCalledTimes(2);
    unregister();
    await service.autosaveRecovery();
    expect(flush).toHaveBeenCalledTimes(2);
  });

  it("keeps journal degradation separate from ordinary recovery and clears it on success", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    repository.setDocument(document(1, "ab"));
    const snapshot = (revision: number, journalDegraded: boolean) => ({
      snapshotId: "snapshot-" + revision, documentId: "writer-typing-test", title: "Typing",
      sourcePath: null, persistedRevision: 0, recoveryRevision: revision, createdAtUnixMs: 1,
      journalDegraded,
    });
    const createRecoverySnapshot = vi.fn()
      .mockResolvedValueOnce(snapshot(1, true))
      .mockResolvedValueOnce(snapshot(2, false));
    const service = new WriterSessionService(
      repository, { createRecoverySnapshot } as never, new TextOffsetTool(),
      {} as never, {} as never, {} as never, {} as never, {} as never, {} as never,
    );
    await service.autosaveRecovery();
    expect(repository.recoveryRevision()).toBe(1);
    expect(repository.recoveryErrorCode()).toBeNull();
    expect(repository.journalDegraded()).toBe(true);
    repository.setDocument(document(2, "abc"));
    await service.autosaveRecovery();
    expect(repository.recoveryRevision()).toBe(2);
    expect(repository.journalDegraded()).toBe(false);
  });

  it.each([false, true])("coalesces slow recovery ticks and permits the next revision after failure=%s", async (failSnapshot) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    repository.setDocument(document(1, "ab"));
    const snapshot = (revision: number) => ({
      snapshotId: "snapshot-" + revision, documentId: "writer-typing-test", title: "Typing",
      sourcePath: null, persistedRevision: 0, recoveryRevision: revision, createdAtUnixMs: 1,
    });
    let resolveFirst!: (value: ReturnType<typeof snapshot>) => void;
    let rejectFirst!: (reason: Error) => void;
    const pending = new Promise<ReturnType<typeof snapshot>>((resolve, reject) => {
      resolveFirst = resolve;
      rejectFirst = reject;
    });
    const createRecoverySnapshot = vi.fn().mockReturnValueOnce(pending).mockResolvedValueOnce(snapshot(2));
    const service = new WriterSessionService(
      repository, { createRecoverySnapshot } as never, new TextOffsetTool(),
      {} as never, {} as never, {} as never, {} as never, {} as never, {} as never,
    );
    const first = service.autosaveRecovery();
    await vi.waitFor(() => expect(createRecoverySnapshot).toHaveBeenCalledTimes(1));
    for (let index = 0; index < 20; index += 1) {
      expect(service.autosaveRecovery()).toBe(first);
    }
    if (failSnapshot) {
      rejectFirst(new Error("snapshot failed"));
    } else {
      resolveFirst(snapshot(1));
    }
    await first;
    expect(createRecoverySnapshot).toHaveBeenCalledTimes(1);
    expect(repository.recoveryRevision()).toBe(failSnapshot ? null : 1);
    repository.setDocument(document(2, "abc"));
    await service.autosaveRecovery();
    expect(createRecoverySnapshot).toHaveBeenCalledTimes(2);
    expect(repository.recoveryRevision()).toBe(2);
    expect(repository.recoveryErrorCode()).toBeNull();
  });

  it.each([false, true])("checks autosave after the first queued edit (write fails=%s)", async (failWrite) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    let resolveWrite!: (value: WriterDocumentView) => void;
    let rejectWrite!: (reason: Error) => void;
    const write = new Promise<WriterDocumentView>((resolve, reject) => {
      resolveWrite = resolve;
      rejectWrite = reject;
    });
    const replaceParagraphText = vi.fn().mockReturnValue(write);
    const createRecoverySnapshot = vi.fn().mockResolvedValue({
      snapshotId: "snapshot-1",
      documentId: "writer-typing-test",
      title: "Typing",
      sourcePath: null,
      persistedRevision: 0,
      recoveryRevision: 1,
      createdAtUnixMs: 1,
    });
    const service = new WriterSessionService(
      repository,
      { replaceParagraphText, createRecoverySnapshot } as never,
      new TextOffsetTool(),
      {
        plainText: vi.fn().mockReturnValue("ab"),
        readParagraphSelection: vi.fn().mockReturnValue(null),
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

    await service.autosaveRecovery();
    expect(createRecoverySnapshot).not.toHaveBeenCalled();
    const edit = service.commitParagraphFromEditor("p1", editor);
    await vi.waitFor(() => expect(replaceParagraphText).toHaveBeenCalledTimes(1));
    expect(repository.dirty()).toBe(false);

    const autosave = service.autosaveRecovery();
    const duplicateTick = service.autosaveRecovery();
    expect(createRecoverySnapshot).not.toHaveBeenCalled();
    if (failWrite) {
      rejectWrite(new Error("write failed"));
    } else {
      resolveWrite(document(1, "ab"));
    }
    await Promise.all([edit, autosave, duplicateTick]);

    if (failWrite) {
      expect(createRecoverySnapshot).not.toHaveBeenCalled();
      expect(repository.recoveryRevision()).toBeNull();
    } else {
      expect(createRecoverySnapshot).toHaveBeenCalledTimes(1);
      expect(createRecoverySnapshot).toHaveBeenCalledWith("writer-typing-test", null, 0);
      expect(repository.recoveryRevision()).toBe(1);
    }
  });
});

describe("WriterSessionService graceful window close", () => {
  it.each(["cancel", "discard", "cleanup-failure", "save", "save-cancel", "save-failure", "clean", "recovery-review"] as const)(
    "handles %s without losing unapproved recovery data", async (scenario) => {
      const repository = new WriterSessionRepository();
      const accepted = document(1, "abç🙂");
      if (scenario !== "recovery-review") {
        repository.setNewDocument(document(0, "a"));
        if (scenario !== "clean") {
          repository.setDocument(accepted);
          repository.markRecovery({
            snapshotId: "snapshot-1", documentId: accepted.id, title: accepted.title,
            sourcePath: null, persistedRevision: 0, recoveryRevision: 1, createdAtUnixMs: 1,
          });
        }
      }
      if (scenario === "recovery-review") {
        repository.setRecoveryCandidates([{
          snapshotId: "review-1", documentId: accepted.id, title: accepted.title,
          sourcePath: null, persistedRevision: 0, recoveryRevision: 1, createdAtUnixMs: 1,
        }]);
        expect(repository.recoveryBlocking()).toBe(true);
      }
      const choice = scenario.startsWith("save") ? "save" :
        scenario === "discard" || scenario === "cleanup-failure" ? "discard" : "cancel";
      const chooseWriterClose = vi.fn().mockResolvedValue(choice);
      const clearDocumentRecovery = scenario === "cleanup-failure"
        ? vi.fn().mockRejectedValue({ code: "cleanup-failed" })
        : vi.fn().mockResolvedValue(undefined);
      const saveTko = vi.fn().mockResolvedValue(scenario === "save-cancel" ? null : "fixture.tko");
      const saveDocument = scenario === "save-failure"
        ? vi.fn().mockRejectedValue({ code: "save-failed" })
        : vi.fn().mockResolvedValue({ document: accepted, path: "fixture.tko" });
      const service = new WriterSessionService(
        repository,
        { clearDocumentRecovery, saveDocument,
          getFileSession: vi.fn().mockResolvedValue(null), recordRecentFile: vi.fn().mockResolvedValue([]) } as never,
        new TextOffsetTool(),
        { activeWriterParagraph: vi.fn().mockReturnValue(null) } as never,
        { chooseWriterClose, saveTko } as never,
        {} as never, {} as never,
        { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
        { text: vi.fn((key: string) => key) } as never,
      );
      const allowed = await service.prepareWindowClose();
      expect(allowed).toBe(["discard", "save", "clean", "recovery-review"].includes(scenario));
      if (scenario === "clean" || scenario === "recovery-review") {
        expect(chooseWriterClose).not.toHaveBeenCalled();
      } else {
        expect(chooseWriterClose).toHaveBeenCalledTimes(1);
      }
      if (choice === "discard") {
        expect(clearDocumentRecovery).toHaveBeenCalledExactlyOnceWith(accepted.id);
        expect(repository.recoveryRevision()).toBeNull();
        expect(repository.dirty()).toBe(true);
      } else {
        expect(clearDocumentRecovery).not.toHaveBeenCalled();
      }
      if (scenario === "save") {
        expect(saveDocument).toHaveBeenCalledExactlyOnceWith(accepted.id, "fixture.tko");
        expect(repository.dirty()).toBe(false);
      } else if (scenario !== "save-failure") {
        expect(saveDocument).not.toHaveBeenCalled();
      }
      if (scenario === "cancel" || scenario === "save-cancel" || scenario === "save-failure") {
        expect(repository.recoveryRevision()).toBe(1);
        expect(repository.document()?.plainText).toBe(accepted.plainText);
        expect(repository.dirty()).toBe(true);
      }
      service.cancelWindowClose();
    },
  );
});

describe("WriterSessionService close and autosave concurrency", () => {
  it("awaits in-flight recovery, pauses new snapshots, and rejects stale discard approval", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    repository.setDocument(document(1, "ab"));
    const snapshot = {
      snapshotId: "snapshot-1", documentId: "writer-typing-test", title: "Typing",
      sourcePath: null, persistedRevision: 0, recoveryRevision: 1, createdAtUnixMs: 1,
    };
    let finishSnapshot!: (value: typeof snapshot) => void;
    const inFlight = new Promise<typeof snapshot>((resolve) => { finishSnapshot = resolve; });
    const createRecoverySnapshot = vi.fn().mockReturnValueOnce(inFlight)
      .mockResolvedValueOnce({ ...snapshot, snapshotId: "snapshot-2", recoveryRevision: 2 });
    let decide!: (value: "discard") => void;
    const choice = new Promise<"discard">((resolve) => { decide = resolve; });
    const chooseWriterClose = vi.fn().mockReturnValue(choice);
    const clearDocumentRecovery = vi.fn().mockResolvedValue(undefined);
    const service = new WriterSessionService(
      repository, { createRecoverySnapshot, clearDocumentRecovery } as never,
      new TextOffsetTool(), { activeWriterParagraph: vi.fn().mockReturnValue(null) } as never,
      { chooseWriterClose } as never, {} as never, {} as never,
      {} as never, { text: vi.fn((key: string) => key) } as never,
    );

    const autosave = service.autosaveRecovery();
    await vi.waitFor(() => expect(createRecoverySnapshot).toHaveBeenCalledTimes(1));
    const close = service.prepareWindowClose();
    expect(await service.prepareWindowClose()).toBe(false);
    await service.autosaveRecovery();
    expect(chooseWriterClose).not.toHaveBeenCalled();
    expect(createRecoverySnapshot).toHaveBeenCalledTimes(1);

    finishSnapshot(snapshot);
    await autosave;
    await vi.waitFor(() => expect(chooseWriterClose).toHaveBeenCalledTimes(1));
    expect(repository.recoveryRevision()).toBe(1);
    // Model another acknowledged mutation while the modal decision is pending.
    // The original approval cannot authorize deletion of this newer revision.
    repository.setDocument(document(2, "abc"));
    await service.autosaveRecovery();
    expect(createRecoverySnapshot).toHaveBeenCalledTimes(1);
    decide("discard");
    expect(await close).toBe(false);
    expect(clearDocumentRecovery).not.toHaveBeenCalled();
    expect(repository.document()?.plainText).toBe("abc");

    await service.autosaveRecovery();
    expect(createRecoverySnapshot).toHaveBeenCalledTimes(2);
    expect(repository.recoveryRevision()).toBe(2);
  });
});

describe("WriterSessionService recovery after close failure", () => {
  it.each([false, true])("recreates a cleared recovery snapshot if close or cleanup fails=%s", async (cleanupFails) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const accepted = document(1, "abç🙂");
    repository.setDocument(accepted);
    const snapshot = {
      snapshotId: "old-snapshot", documentId: accepted.id, title: accepted.title,
      sourcePath: null, persistedRevision: 0, recoveryRevision: 1, createdAtUnixMs: 1,
    };
    repository.markRecovery(snapshot);
    const clearDocumentRecovery = cleanupFails
      ? vi.fn().mockRejectedValue(new Error("cleanup failed"))
      : vi.fn().mockResolvedValue(undefined);
    const replacement = { ...snapshot, snapshotId: "replacement-snapshot", createdAtUnixMs: 2 };
    const createRecoverySnapshot = vi.fn().mockResolvedValue(replacement);
    const service = new WriterSessionService(
      repository, { clearDocumentRecovery, createRecoverySnapshot } as never,
      new TextOffsetTool(), { activeWriterParagraph: vi.fn().mockReturnValue(null) } as never,
      { chooseWriterClose: vi.fn().mockResolvedValue("discard") } as never,
      {} as never, {} as never, {} as never, { text: vi.fn((key: string) => key) } as never,
    );
    expect(await service.prepareWindowClose()).toBe(!cleanupFails);
    expect(clearDocumentRecovery).toHaveBeenCalledExactlyOnceWith(accepted.id);
    expect(repository.recoveryRevision()).toBeNull();
    expect(repository.document()?.plainText).toBe(accepted.plainText);
    if (!cleanupFails) {
      // Simulate the window adapter retaining the window after destroy failure.
      await service.autosaveRecovery();
      expect(createRecoverySnapshot).not.toHaveBeenCalled();
      service.cancelWindowClose();
    }
    await service.autosaveRecovery();
    expect(createRecoverySnapshot).toHaveBeenCalledExactlyOnceWith(accepted.id, null, 0);
    expect(repository.recoveryRevision()).toBe(1);
    expect(repository.dirty()).toBe(true);
  });

  it("blocks file operations for an unfocused draft, then saves after focused retry", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const accepted = document(1, "abç");
    let focused: HTMLElement | null = null;
    const replaceParagraphText = vi.fn().mockResolvedValue(accepted);
    const saveDocument = vi.fn().mockResolvedValue({ document: accepted, path: "fixture.tko" });
    const saveTko = vi.fn().mockResolvedValue("fixture.tko");
    const service = new WriterSessionService(
      repository, { replaceParagraphText, saveDocument,
        getFileSession: vi.fn().mockResolvedValue(null), recordRecentFile: vi.fn().mockResolvedValue([]) } as never,
      new TextOffsetTool(),
      { activeWriterParagraph: vi.fn(() => focused), plainText: vi.fn().mockReturnValue("abç"),
        readParagraphSelection: vi.fn().mockReturnValue(null) } as never,
      { saveTko } as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      { text: vi.fn((key: string) => key) } as never,
    );
    const unregister = service.registerRecoveryDraftFlusher(editor, () => null);
    await service.saveDocument();
    expect(saveTko).not.toHaveBeenCalled();
    expect(saveDocument).not.toHaveBeenCalled();
    expect(repository.status()).toBe("error");
    expect(repository.document()?.revision).toBe(0);
    focused = editor;
    await service.saveDocument();
    expect(replaceParagraphText).toHaveBeenCalledExactlyOnceWith(accepted.id, "p1", "abç", null);
    expect(saveDocument).toHaveBeenCalledExactlyOnceWith(accepted.id, "fixture.tko");
    expect(repository.document()?.plainText).toBe("abç");
    expect(repository.dirty()).toBe(false);
    unregister();
  });

  it("blocks closing when a mounted unfocused paragraph has unacknowledged text", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    const chooseWriterClose = vi.fn();
    const clearDocumentRecovery = vi.fn();
    const service = new WriterSessionService(
      repository, { clearDocumentRecovery } as never, new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(null), plainText: vi.fn().mockReturnValue("abç") } as never,
      { chooseWriterClose } as never, {} as never, {} as never, {} as never, {} as never,
    );
    const unregister = service.registerRecoveryDraftFlusher(editor, () => null);
    expect(await service.prepareWindowClose()).toBe(false);
    expect(repository.status()).toBe("error");
    expect(repository.document()?.plainText).toBe("a");
    expect(chooseWriterClose).not.toHaveBeenCalled();
    expect(clearDocumentRecovery).not.toHaveBeenCalled();
    unregister();
  });
});

describe("WriterSessionService discard cleanup race", () => {
  it.each([false, true])("does not close over a queued write during recovery cleanup (failure=%s)", async (failWrite) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const original = document(1, "ab");
    repository.setDocument(original);
    const snapshot = {
      snapshotId: "old-snapshot", documentId: original.id, title: original.title,
      sourcePath: null, persistedRevision: 0, recoveryRevision: 1, createdAtUnixMs: 1,
    };
    repository.markRecovery(snapshot);

    let completeCleanup!: () => void;
    const cleanup = new Promise<void>((resolve) => { completeCleanup = resolve; });
    const clearDocumentRecovery = vi.fn().mockReturnValue(cleanup);
    let finishWrite!: (value: WriterDocumentView) => void;
    let rejectWrite!: (error: Error) => void;
    const pendingWrite = new Promise<WriterDocumentView>((resolve, reject) => {
      finishWrite = resolve;
      rejectWrite = reject;
    });
    const replaceParagraphText = vi.fn().mockReturnValue(pendingWrite);
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    let liveText = "ab";
    const createRecoverySnapshot = vi.fn().mockResolvedValue({
      ...snapshot, snapshotId: "new-snapshot", recoveryRevision: failWrite ? 1 : 2,
    });
    const service = new WriterSessionService(
      repository, { clearDocumentRecovery, replaceParagraphText, createRecoverySnapshot } as never,
      new TextOffsetTool(), {
        activeWriterParagraph: vi.fn().mockReturnValue(null),
        plainText: vi.fn(() => liveText), readParagraphSelection: vi.fn().mockReturnValue(null),
      } as never,
      { chooseWriterClose: vi.fn().mockResolvedValue("discard") } as never,
      {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      { text: vi.fn((key: string) => key) } as never,
    );

    const unregister = service.registerRecoveryDraftFlusher(editor, () => null);
    const finished = vi.fn();
    const close = service.prepareWindowClose().then((allowed) => {
      finished(allowed);
      return allowed;
    });
    await vi.waitFor(() => expect(clearDocumentRecovery).toHaveBeenCalledExactlyOnceWith(original.id));
    expect(repository.recoveryRevision()).toBeNull();

    liveText = "abcç";
    const write = service.commitParagraphFromEditor("p1", editor);
    await vi.waitFor(() => expect(replaceParagraphText).toHaveBeenCalledExactlyOnceWith(original.id, "p1", liveText, null));
    completeCleanup();
    // Cleanup is complete but the close decision must still await the write.
    await Promise.resolve();
    await Promise.resolve();
    expect(finished).not.toHaveBeenCalled();
    if (failWrite) {
      rejectWrite(new Error("write failed"));
    } else {
      finishWrite(document(2, liveText));
    }
    await write;
    expect(await close).toBe(false);
    expect(repository.document()?.plainText).toBe(failWrite ? "ab" : liveText);
    expect(repository.status()).toBe(failWrite ? "error" : "ready");
    expect(liveText).toBe("abcç");

    await service.autosaveRecovery();
    expect(createRecoverySnapshot).toHaveBeenCalledExactlyOnceWith(original.id, null, 0);
    expect(repository.recoveryRevision()).toBe(failWrite ? 1 : 2);
    unregister();
  });
});

describe("WriterSessionService history with mounted unfocused drafts", () => {
  it.each(["undo", "redo"] as const)("blocks %s until the unfocused draft is acknowledged", async (direction) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const before = { ...document(1, "a"), plainText: "a\nb", paragraphs: [
      paragraph("a"), { ...paragraph("b"), id: "p2" },
    ] };
    repository.setDocument(before);
    const editor = { dataset: { writerParagraphId: "p2" } } as unknown as HTMLElement;
    let liveText = "bç🙂";
    let focused: HTMLElement | null = null;
    const accepted = { ...before, revision: 2, plainText: "a\nbç🙂", paragraphs: [
      paragraph("a"), { ...paragraph("bç🙂"), id: "p2" },
    ] };
    const afterHistory = document(3, "a");
    const history = vi.fn().mockResolvedValue(afterHistory);
    const replaceParagraphText = vi.fn().mockResolvedValue(accepted);
    const service = new WriterSessionService(
      repository, { undo: history, redo: history, replaceParagraphText } as never,
      new TextOffsetTool(), {
        activeWriterParagraph: vi.fn(() => focused),
        plainText: vi.fn(() => liveText), readParagraphSelection: vi.fn().mockReturnValue(null),
      } as never,
      {} as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      {} as never,
    );
    const unregister = service.registerRecoveryDraftFlusher(editor, () => null);
    await service[direction]();
    expect(history).not.toHaveBeenCalled();
    expect(replaceParagraphText).not.toHaveBeenCalled();
    expect(repository.document()).toBe(before);
    expect(repository.status()).toBe("error");
    expect(liveText).toBe("bç🙂");
    focused = editor;
    await service[direction]();
    expect(replaceParagraphText).toHaveBeenCalledExactlyOnceWith(before.id, "p2", liveText, null);
    expect(history).toHaveBeenCalledExactlyOnceWith(before.id);
    expect(repository.document()).toBe(afterHistory);
    unregister();
  });
});

describe("WriterSessionService recovery coverage for mounted drafts", () => {
  it.each(["before-snapshot", "during-snapshot"] as const)("reports unacknowledged text %s without losing the canonical snapshot", async (timing) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    repository.setDocument(document(1, "ab"));
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    let liveText = timing === "before-snapshot" ? "abç🙂" : "ab";
    const firstSnapshot = {
      snapshotId: "first", documentId: "writer-typing-test", title: "Typing",
      sourcePath: null, persistedRevision: 0, recoveryRevision: 1, createdAtUnixMs: 1,
    };
    let finishSnapshot!: (value: typeof firstSnapshot) => void;
    const pendingSnapshot = new Promise<typeof firstSnapshot>((resolve) => { finishSnapshot = resolve; });
    const createRecoverySnapshot = vi.fn().mockReturnValueOnce(pendingSnapshot)
      .mockResolvedValueOnce({ ...firstSnapshot, snapshotId: "second", recoveryRevision: 2 });
    const service = new WriterSessionService(
      repository, { createRecoverySnapshot } as never, new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(null),
        plainText: vi.fn(() => liveText) } as never,
      {} as never, {} as never, {} as never, {} as never, {} as never,
    );
    const unregister = service.registerRecoveryDraftFlusher(editor, () => null);
    const autosave = service.autosaveRecovery();
    await vi.waitFor(() => expect(createRecoverySnapshot).toHaveBeenCalledTimes(1));
    liveText = "abç🙂";
    finishSnapshot(firstSnapshot);
    await autosave;
    expect(repository.recoveryRevision()).toBe(1);
    expect(repository.recoveryErrorCode()).not.toBeNull();
    expect(repository.document()?.plainText).toBe("ab");
    expect(liveText).toBe("abç🙂");
    await service.autosaveRecovery();
    expect(createRecoverySnapshot).toHaveBeenCalledTimes(1);
    expect(repository.recoveryErrorCode()).not.toBeNull();
    repository.setDocument(document(2, liveText));
    await service.autosaveRecovery();
    expect(createRecoverySnapshot).toHaveBeenCalledTimes(2);
    expect(repository.recoveryRevision()).toBe(2);
    expect(repository.recoveryErrorCode()).toBeNull();
    unregister();
  });
});

describe("WriterSessionService save dialog revalidation", () => {
  it.each([
    ["saveDocument", "different-document"], ["saveDocumentAs", "different-document"],
    ["saveDocument", "unacknowledged-draft"], ["saveDocumentAs", "unacknowledged-draft"],
    ["saveDocument", "acknowledged-edit"], ["saveDocumentAs", "acknowledged-edit"],
  ] as const)("revalidates %s after %s while Save As is open", async (command, change) => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(document(0, "a"));
    const original = document(1, "ab");
    repository.setDocument(original);
    const later = document(2, "abç🙂");
    const replacement = { ...document(0, "different"), id: "replacement-document" };
    const editor = { dataset: { writerParagraphId: "p1" } } as unknown as HTMLElement;
    let liveText = "ab";
    let choosePath!: (path: string) => void;
    const pendingPath = new Promise<string>((resolve) => { choosePath = resolve; });
    const saveTko = vi.fn().mockReturnValue(pendingPath);
    const saveDocument = vi.fn().mockResolvedValue({ document: later, path: "fixture.tko" });
    const service = new WriterSessionService(
      repository, { saveDocument,
        getFileSession: vi.fn().mockResolvedValue(null), recordRecentFile: vi.fn().mockResolvedValue([]) } as never,
      new TextOffsetTool(),
      { activeWriterParagraph: vi.fn().mockReturnValue(null),
        plainText: vi.fn(() => liveText) } as never,
      { saveTko } as never, {} as never, {} as never,
      { pageLayout: vi.fn().mockReturnValue(null), resolveDocumentFonts: vi.fn().mockReturnValue([]) } as never,
      { text: vi.fn((key: string) => key) } as never,
    );
    const unregister = service.registerRecoveryDraftFlusher(editor, () => null);
    const save = service[command]();
    await vi.waitFor(() => expect(saveTko).toHaveBeenCalledTimes(1));
    if (change === "different-document") {
      repository.setNewDocument(replacement);
      liveText = replacement.plainText;
    } else {
      liveText = later.plainText;
      if (change === "acknowledged-edit") {
        repository.setDocument(later);
      }
    }
    choosePath("fixture.tko");
    await save;

    if (change === "acknowledged-edit") {
      expect(saveDocument).toHaveBeenCalledExactlyOnceWith(original.id, "fixture.tko");
      expect(repository.document()).toEqual(later);
      expect(repository.dirty()).toBe(false);
    } else {
      expect(saveDocument).not.toHaveBeenCalled();
      expect(repository.filePath()).toBeNull();
      expect(repository.document()).toBe(change === "different-document" ? replacement : original);
      expect(repository.dirty()).toBe(change === "unacknowledged-draft");
      if (change === "unacknowledged-draft") {
        expect(repository.status()).toBe("error");
        expect(liveText).toBe(later.plainText);
      }
    }
    unregister();
  });
});
