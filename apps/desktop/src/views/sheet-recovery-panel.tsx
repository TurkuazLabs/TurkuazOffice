// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/sheet-recovery-panel.tsx
// Amac: Sheet kurtarma adaylarini guvenli secim ile sunar
// Modul - View TSX
// Version: 0.1.0
// Aciklama: Native scan ve restore komutlari; source file degistirilmez
// Bagimli Oldugu Katman: View -> Repository -> Language

import { For, Show } from "solid-js";
import type { LanguageService } from "../language/language-service";
import { sheetDiagnosticCode, sheetErrorMessage } from "../language/sheet-error-message";
import type { SheetSessionRepository } from "../repositories/sheet-session.repository";

interface SheetRecoveryPanelProps {
  readonly repository: SheetSessionRepository;
  readonly language: LanguageService;
  readonly onRefresh: () => void;
  readonly onRestore: (snapshotId: string) => void;
  readonly onClose: () => void;
}

export function SheetRecoveryPanel(props: SheetRecoveryPanelProps) {
  return (
    <main class="writer-recovery sheet-recovery-panel" aria-labelledby="sheet-recovery-title">
      <section class="writer-recovery__card">
        <header class="sheet-recovery-panel__header">
          <h1 id="sheet-recovery-title">{props.language.text("sheetRecoveryTitle")}</h1>
          <div class="writer-recovery__actions">
            <button type="button" class="toolbar-button" disabled={props.repository.recoveryBusy()} onClick={props.onRefresh}>
              {props.language.text("sheetRecoveryRefresh")}
            </button>
            <button type="button" class="toolbar-button" disabled={props.repository.recoveryBusy()} onClick={props.onClose}>
              {props.language.text("close")}
            </button>
          </div>
        </header>
        <p>{props.language.text("sheetRecoveryHint")}</p>
        <Show when={props.repository.recoveryBusy()}>
          <p role="status">{props.language.text("sheetRecoveryScanning")}</p>
        </Show>
        <Show when={props.repository.recoveryError() !== null}>
          <p role="alert" data-error-code={sheetDiagnosticCode(props.repository.recoveryError())}>{props.language.text("sheetRecoveryError")}: {sheetErrorMessage(props.language, props.repository.recoveryError())}</p>
        </Show>
        <Show when={!props.repository.recoveryBusy() && props.repository.recoveryScan()?.candidates.length === 0}>
          <p>{props.language.text("sheetRecoveryEmpty")}</p>
        </Show>
        <Show when={(props.repository.recoveryScan()?.invalidEntries ?? 0) > 0}>
          <p>{props.language.text("sheetRecoveryInvalid")}: {props.repository.recoveryScan()?.invalidEntries}</p>
        </Show>
        <div class="writer-recovery__list">
          <For each={props.repository.recoveryScan()?.candidates ?? []}>
            {(candidate) => (
              <article class="writer-recovery__item">
                <div>
                  <strong>{candidate.title || props.language.text("untitledDocument")}</strong>
                  <div>{props.language.text("recoverySource")}: {candidate.sourcePath ?? props.language.text("untitledDocument")}</div>
                  <div>{props.language.text("savedRevision")}: {candidate.persistedRevision}</div>
                  <div>{props.language.text("recoveryRevision")}: {candidate.recoveryRevision}</div>
                  <div>{new Date(candidate.createdAtUnixMs).toLocaleString(props.language.locale())}</div>
                  <Show when={candidate.pastRetentionAge}>
                    <div>{props.language.text("sheetRecoveryOld")}</div>
                  </Show>
                </div>
                <button type="button" class="toolbar-button toolbar-button--primary" disabled={props.repository.recoveryBusy()} onClick={() => props.onRestore(candidate.snapshotId)}>
                  {props.language.text("recover")}
                </button>
              </article>
            )}
          </For>
        </div>
      </section>
    </main>
  );
}
