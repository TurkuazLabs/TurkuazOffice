// @vitest-environment jsdom

// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/writer-recovery-panel.test.tsx
// Amac: Kurtarma ekraninda belge kimligi ve snapshot secimini dogrular
// Modul - FileType: Test - TSX
// Version: 0.1.1
// Aciklama: Son kopya, saklanan gecmis ve kaydedilmemis belge karsilastirmasi
// Bagimli Oldugu Katman: View -> Controller -> Repo -> Language

import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { LanguageService } from "../language/language-service";
import { WriterSessionRepository } from "../repositories/writer-session.repository";
import { WriterRecoveryPanel } from "./writer-recovery-panel";
import type { RecoverySnapshotView } from "./writer-types";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
});

function snapshot(documentId: string, revision: number, time: number): RecoverySnapshotView {
  return {
    documentId, snapshotId: documentId + "-" + revision, title: "Adsız Belge",
    sourcePath: null, persistedRevision: 0, recoveryRevision: revision, createdAtUnixMs: time,
  };
}

describe("WriterRecoveryPanel", () => {
  it("shows newest per document and keeps same-title documents and previous copies distinct", async () => {
    const repo = new WriterSessionRepository();
    const old = snapshot("a", 1, 1000);
    const latest = snapshot("a", 14, 3000);
    const other = snapshot("b", 8, 2000);
    const candidates = [old, other, latest];
    repo.setRecoveryCandidates(candidates);
    const recoverSnapshot = vi.fn().mockResolvedValue(undefined);
    const discardRecoverySnapshot = vi.fn().mockResolvedValue(undefined);
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => <WriterRecoveryPanel repository={repo}
      controller={{ recoverSnapshot, discardRecoverySnapshot } as never}
      language={new LanguageService("tr-TR")} />, root);

    const groups = root.querySelectorAll(".writer-recovery__group");
    expect(groups).toHaveLength(2);
    expect(groups[0]?.firstElementChild?.textContent).toContain("Kurtarma Revizyonu: 14");
    expect(groups[1]?.firstElementChild?.textContent).toContain("Kurtarma Revizyonu: 8");
    const details = groups[0]?.querySelector("details");
    expect(details?.open).toBe(false);
    expect(details?.textContent).toContain("Kurtarma Revizyonu: 1");
    expect(repo.recoveryCandidates()).toEqual(candidates);
    expect(discardRecoverySnapshot).not.toHaveBeenCalled();
    details!.open = true;
    details!.querySelector<HTMLButtonElement>("button")!.click();
    await Promise.resolve();
    expect(recoverSnapshot).toHaveBeenCalledExactlyOnceWith(old.snapshotId);
  });

  it("identifies an unsaved source and recovers the exact compared copy", async () => {
    const repo = new WriterSessionRepository();
    const selected = snapshot("a", 14, 3000);
    repo.setRecoveryCandidates([selected]);
    repo.setRecoveryComparison({ snapshot: selected, sourcePlainText: null, sourceRevision: null, recoveryPlainText: "Türkçe" });
    const recoverSnapshot = vi.fn().mockResolvedValue(undefined);
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => <WriterRecoveryPanel repository={repo}
      controller={{ recoverSnapshot } as never} language={new LanguageService("tr-TR")} />, root);
    expect(root.querySelector("pre")?.textContent).toBe("Henüz dosyaya kaydedilmedi");
    expect(root.querySelectorAll("pre")[1]?.textContent).toBe("Türkçe");
    expect(root.textContent).toContain("Kurtarma Revizyonu: 14");
    root.querySelector<HTMLButtonElement>(".toolbar-button--primary")!.click();
    await Promise.resolve();
    expect(recoverSnapshot).toHaveBeenCalledExactlyOnceWith(selected.snapshotId);
  });
});
