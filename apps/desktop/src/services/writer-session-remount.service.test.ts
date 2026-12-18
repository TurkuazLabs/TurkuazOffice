// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/services/writer-session-remount.service.test.ts
// # 📌 Amac: Desktop Writer oturumunun modul remount sirasinda korunmasini regression testiyle dogrular
// # 📌 Modul - FileType: Test - TypeScript
// Version: 0.2.2
// Aciklama: Mevcut Writer document varsa initializeSession akisinin yeni belge olusturmadan erken donmesini dogrular
// Bagimli Oldugu Katman: Service -> Repo

import { describe, expect, it, vi } from "vitest";

import { WriterSessionRepository } from "../repositories/writer-session.repository";
import type { JournalSegmentView, WriterDocumentView } from "../views/writer-types";
import { WriterSessionService } from "./writer-session.service";

const DOCUMENT: WriterDocumentView = {
  id: "writer-document-1",
  title: "Korunan Oturum",
  revision: 7,
  plainText: "Mevcut belge",
  sectionCount: 1,
  pageSettings: {
    widthTwips: 11906,
    heightTwips: 16838,
    marginTopTwips: 1440,
    marginRightTwips: 1440,
    marginBottomTwips: 1440,
    marginLeftTwips: 1440,
  },
  paragraphs: [],
  images: [],
};

describe("WriterSessionService remount", () => {
  it("keeps an existing writer document during initializeSession", async () => {
    const repository = new WriterSessionRepository();
    repository.setNewDocument(DOCUMENT);

    const service = new WriterSessionService(
      repository,
      {} as never,
      {} as never,
      {} as never,
      {} as never,
      {} as never,
      {} as never,
      {} as never,
      {} as never,
    );

    await service.initializeSession();

    expect(repository.document()).toBe(DOCUMENT);
    expect(repository.document()?.revision).toBe(7);
  });
});

describe("WriterSessionService journal recovery picker", () => {
  it.each([false, true])("prepares once without opening a document (failure=%s)", async (fail) => {
    const repository = new WriterSessionRepository();
    const candidate = {
      documentId: DOCUMENT.id, title: DOCUMENT.title, revision: "7",
      sha256: "a".repeat(64), highestSeenRevision: "8",
    };
    const segment: JournalSegmentView = { segmentId: "segment-1-2-3", candidate, errorCode: null };
    const snapshot = {
      snapshotId: "prepared", documentId: DOCUMENT.id, title: DOCUMENT.title,
      sourcePath: null, persistedRevision: 0, recoveryRevision: 7, createdAtUnixMs: 1,
    };
    const prepareJournalRecovery = vi.fn().mockImplementation(async () => {
      if (fail) {
        throw { code: "journal-test-failure" };
      }
      return snapshot;
    });
    const createDocument = vi.fn();
    const service = new WriterSessionService(
      repository,
      {
        listTemplates: vi.fn().mockResolvedValue([]),
        listRecentFiles: vi.fn().mockResolvedValue([]),
        listRecoverySnapshots: vi.fn().mockResolvedValue([]),
        listJournalSegments: vi.fn().mockResolvedValue([segment]),
        prepareJournalRecovery, createDocument,
      } as never,
      {} as never, {} as never, {} as never, {} as never, {} as never, {} as never, {} as never,
    );
    await service.initializeSession();
    expect(repository.recoveryBlocking()).toBe(true);
    expect(repository.journalSegments()).toEqual([segment]);
    expect(createDocument).not.toHaveBeenCalled();
    if (fail) {
      await service.prepareJournalRecovery(segment.segmentId, candidate);
      expect(repository.recoveryErrorCode()).toBe("journal-test-failure");
      expect(repository.journalSegments()).toEqual([segment]);
      expect(repository.recoveryCandidates()).toEqual([]);
    } else {
      await Promise.all([
        service.prepareJournalRecovery(segment.segmentId, candidate),
        service.prepareJournalRecovery(segment.segmentId, candidate),
      ]);
      expect(prepareJournalRecovery).toHaveBeenCalledTimes(1);
      expect(repository.recoveryCandidates()).toEqual([snapshot]);
      await service.refreshJournalSegments();
      expect(repository.journalSegments()).toEqual([]);
    }
    expect(repository.document()).toBeNull();
    expect(repository.recoveryBlocking()).toBe(true);
  });
});
