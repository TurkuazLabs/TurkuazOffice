// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/views/writer-recovery-panel.tsx
// # 📌 Amac: Startup recovery adaylarini Recover, Compare ve Discard aksiyonlariyla sunar
// # 📌 Modul - FileType: View - TSX
// # Version: 0.2.2
// # Aciklama: Recovery read-modelini mutate etmeden kullanici kararini Controller katmanina aktarir
// Bagimli Oldugu Katman: View -> Controller -> Repo -> Language

import { createMemo, createSignal, For, Show, type Accessor } from "solid-js";

import type { WriterController } from "../controllers/writer.controller";
import type { LanguageService } from "../language/language-service";
import type { WriterSessionRepository } from "../repositories/writer-session.repository";
import type { RecoveryComparisonView, RecoverySnapshotView } from "./writer-types";

interface WriterRecoveryPanelProps {
  readonly controller: WriterController;
  readonly repository: WriterSessionRepository;
  readonly language: LanguageService;
}

export function WriterRecoveryPanel(props: WriterRecoveryPanelProps) {
  const [busy, setBusy] = createSignal(false);
  const run = async (action: () => Promise<void>): Promise<void> => {
    if (busy()) {
      return;
    }
    setBusy(true);
    try {
      await action();
    } finally {
      setBusy(false);
    }
  };
  // Group only by the canonical document ID, never by a shared title or
  // source path. Keep all verified snapshots available without deleting any.
  const snapshotGroups = createMemo(() => {
    const sorted = [...props.repository.recoveryCandidates()].sort((a, b) =>
      b.createdAtUnixMs - a.createdAtUnixMs || b.recoveryRevision - a.recoveryRevision,
    );
    const groups = new Map<string, RecoverySnapshotView[]>();
    for (const snapshot of sorted) {
      const existing = groups.get(snapshot.documentId);
      if (existing === undefined) {
        groups.set(snapshot.documentId, [snapshot]);
      } else {
        existing.push(snapshot);
      }
    }
    return [...groups.values()].map((snapshots) => ({
      latest: snapshots[0]!,
      older: snapshots.slice(1),
    }));
  });
  const snapshotTime = (snapshot: RecoverySnapshotView): string => {
    const date = new Date(snapshot.createdAtUnixMs);
    return Number.isFinite(date.getTime())
      ? new Intl.DateTimeFormat(props.language.locale(), { dateStyle: "short", timeStyle: "medium" }).format(date)
      : "—";
  };
  const SnapshotRow = (row: { readonly snapshot: RecoverySnapshotView }) => (
    <div class="writer-recovery__item">
      <div>
        <strong>{row.snapshot.title || props.language.text("untitledDocument")}</strong>
        <div>{props.language.text("recoverySource")}: {row.snapshot.sourcePath ?? props.language.text("recoveryNeverSaved")}</div>
        <div>{props.language.text("recoveryTime")}: {snapshotTime(row.snapshot)}</div>
        <div>{props.language.text("savedRevision")}: {row.snapshot.persistedRevision}</div>
        <div>{props.language.text("recoveryRevision")}: {row.snapshot.recoveryRevision}</div>
      </div>
      <div class="writer-recovery__actions">
        <button class="toolbar-button toolbar-button--primary" disabled={busy()} onClick={() => void run(() => props.controller.recoverSnapshot(row.snapshot.snapshotId))}>
          {props.language.text("recover")}
        </button>
        <button class="toolbar-button" disabled={busy()} onClick={() => void run(() => props.controller.compareRecoverySnapshot(row.snapshot.snapshotId))}>
          {props.language.text("compare")}
        </button>
        <button class="toolbar-button" disabled={busy()} onClick={() => void run(() => props.controller.discardRecoverySnapshot(row.snapshot.snapshotId))}>
          {props.language.text("discard")}
        </button>
      </div>
    </div>
  );
  return (
    <main class="writer-recovery" aria-labelledby="writer-recovery-title">
      <section class="writer-recovery__card">
        <h1 id="writer-recovery-title">{props.language.text("recoveryTitle")}</h1>
        <p>{props.language.text("recoveryDescription")}</p>

        <Show
          when={props.repository.recoveryComparison()}
          fallback={
            <div class="writer-recovery__list">
              <For each={props.repository.journalSegments()}>
                {(segment) => (
                  <article class="writer-recovery__item">
                    <div>
                      <Show when={segment.candidate} fallback={
                        <div role="status">{props.language.text("journalUnavailable")}: {segment.errorCode}</div>
                      }>
                        {(candidate) => (
                          <>
                            <strong>{candidate().title || props.language.text("untitledDocument")}</strong>
                            <div>{props.language.text("journalRecovery")}</div>
                            <div>{props.language.text("recoveryRevision")}: {candidate().revision}</div>
                            <Show when={candidate().highestSeenRevision !== candidate().revision}>
                              <div role="status">{props.language.text("journalNewerIncomplete")}: {candidate().highestSeenRevision}</div>
                            </Show>
                            <button class="toolbar-button" disabled={busy()} onClick={() => void run(
                              () => props.controller.prepareJournalRecovery(segment.segmentId, candidate()),
                            )}>{props.language.text("journalPrepare")}</button>
                          </>
                        )}
                      </Show>
                    </div>
                  </article>
                )}
              </For>
              <For each={snapshotGroups()}>
                {(group) => (
                  <article class="writer-recovery__group">
                    <SnapshotRow snapshot={group.latest} />
                    <Show when={group.older.length > 0}>
                      <details class="writer-recovery__history">
                        <summary>{props.language.text("recoveryOlderVersions")} ({group.older.length})</summary>
                        <For each={group.older}>
                          {(snapshot) => <SnapshotRow snapshot={snapshot} />}
                        </For>
                      </details>
                    </Show>
                  </article>
                )}
              </For>
              <div class="writer-recovery__actions">
                <button class="toolbar-button" disabled={busy()} onClick={() => void run(() => props.controller.refreshJournalSegments())}>
                  {props.language.text("journalRefresh")}
                </button>
                <button class="toolbar-button" disabled={busy()} onClick={() => void run(() => props.controller.continueWithoutRecovery())}>
                  {props.language.text("journalDefer")}
                </button>
              </div>
            </div>
          }
        >
          {(comparison: Accessor<RecoveryComparisonView>) => (
            <>
              <p>{props.language.text("recoveryRevision")}: {comparison().snapshot.recoveryRevision} · {snapshotTime(comparison().snapshot)}</p>
              <div class="writer-recovery__comparison">
              <div>
                <h2>{props.language.text("diskCopy")}</h2>
                <pre>{comparison().sourcePlainText ?? props.language.text(comparison().snapshot.sourcePath === null ? "recoveryNeverSaved" : "sourceUnavailable")}</pre>
              </div>
              <div>
                <h2>{props.language.text("recoveryCopy")}</h2>
                <pre>{comparison().recoveryPlainText}</pre>
              </div>
              </div>
              <div class="writer-recovery__actions">
                <button class="toolbar-button toolbar-button--primary" disabled={busy()} onClick={() => void run(() => props.controller.recoverSnapshot(comparison().snapshot.snapshotId))}>
                  {props.language.text("recover")}
                </button>
                <button class="toolbar-button" disabled={busy()} onClick={() => props.controller.closeRecoveryComparison()}>
                  {props.language.text("close")}
                </button>
              </div>
            </>
          )}
        </Show>
        <Show when={props.repository.recoveryErrorCode() !== null}>
          <p role="alert">{props.language.text("autosaveRecoveryFailed")}: {props.repository.recoveryErrorCode()}</p>
        </Show>
      </section>
    </main>
  );
}
