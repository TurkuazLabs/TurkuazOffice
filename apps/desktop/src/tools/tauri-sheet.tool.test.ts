// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/tauri-sheet.tool.test.ts
// Amac: Sheet persistence ve history IPC request kontratini dogrular
// Modul - Test TypeScript
// Version: 0.1.0
// Aciklama: Mock invoke ile command/argument eslesmesi ve error propagation
// Bagimli Oldugu Katman: Tool -> Config

import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import { TauriSheetTool } from "./tauri-sheet.tool";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const mockedInvoke = vi.mocked(invoke);

describe("Sheet native IPC contract", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("routes native file operations with expected revisions and explicit discard", async () => {
    const tool = new TauriSheetTool();
    mockedInvoke.mockResolvedValue(null);
    await tool.openDocument("book.tko");
    await tool.saveDocument("sheet-1", 12, "book.tko");
    await tool.saveDocumentAs("sheet-1", 12, "copy.tko");
    await tool.closeDocument("sheet-1", 12, false);
    expect(mockedInvoke.mock.calls).toEqual([
      ["sheet_open_document", { path: "book.tko" }],
      ["sheet_save_document", { documentId: "sheet-1", expectedRevision: 12, path: "book.tko" }],
      ["sheet_save_document_as", { documentId: "sheet-1", expectedRevision: 12, path: "copy.tko" }],
      ["sheet_close_document", { documentId: "sheet-1", expectedRevision: 12, discardUnsaved: false }],
    ]);
  });

  it("routes history and recovery without writing source files from the frontend", async () => {
    const tool = new TauriSheetTool();
    mockedInvoke.mockResolvedValue(null);
    await tool.historyAvailability("sheet-1");
    await tool.undo("sheet-1", 12);
    await tool.redo("sheet-1", 13);
    await tool.autosaveDocument("sheet-1", 14);
    await tool.scanRecovery();
    await tool.restoreRecovery("100-2-0", 14);
    expect(mockedInvoke.mock.calls).toEqual([
      ["sheet_history_availability", { documentId: "sheet-1" }],
      ["sheet_undo", { documentId: "sheet-1", expectedRevision: 12 }],
      ["sheet_redo", { documentId: "sheet-1", expectedRevision: 13 }],
      ["sheet_autosave_document", { documentId: "sheet-1", expectedRevision: 14 }],
      ["sheet_scan_recovery"],
      ["sheet_restore_recovery", { snapshotId: "100-2-0", expectedRevision: 14 }],
    ]);
  });

  it("preserves backend error and successful save receipt", async () => {
    const tool = new TauriSheetTool();
    const error = { code: "sheet.revision_conflict" };
    mockedInvoke.mockRejectedValueOnce(error);
    await expect(tool.saveDocument("sheet-1", 11, "book.tko")).rejects.toEqual(error);
    const receipt = {
      path: "book.tko",
      revision: 12,
      lockOwned: true,
      previousLockReleased: true,
      recoveryCleared: false,
    };
    mockedInvoke.mockResolvedValueOnce(receipt);
    await expect(tool.saveDocument("sheet-1", 12, "book.tko")).resolves.toEqual(receipt);
  });
});
