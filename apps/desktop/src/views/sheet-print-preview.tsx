// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/sheet-print-preview.tsx
// Amac: Sheet read-only sayfalama, sistem yazdirma ve PDF yazici gorunumu
// Modul - FileType: View - TSX
// Version: 0.13.2
// Aciklama: A4 yatay/dikey preview, fokus modal siniri, hatalar ve sistem dialog komutu
// Bagimli Oldugu Katman: View -> Controller -> Repo -> Language
import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { SHEET_PRINT, SHEET_PRINT_GEOMETRY, SHEET_PRINT_DEFAULT_ORIENTATION, type SheetPrintOrientation } from "../config/sheet-print";
import type { SheetController } from "../controllers/sheet.controller";
import type { DesktopLabelKey } from "../language/labels";
import type { LanguageService } from "../language/language-service";
import type { SheetPrintError, SheetPrintMode } from "../models/sheet-print-model";
import type { SheetSessionRepository } from "../repositories/sheet-session.repository";
import { SheetReferenceTool } from "../tools/sheet-reference.tool";

const REFERENCE = new SheetReferenceTool();
const ERRORS: Record<SheetPrintError, DesktopLabelKey> = {
  busy: "sheetPrintBusyError", limit: "sheetPrintLimit", read: "sheetPrintReadError",
  stale: "sheetPrintStale", unavailable: "printFailed",
};

export function SheetPrintPreview(props: {
  controller: SheetController; repository: SheetSessionRepository; language: LanguageService;
  mode: SheetPrintMode; onClose: () => void;
}) {
  let root!: HTMLElement;
  let close!: HTMLButtonElement;
  const snapshot = props.repository.printPreview;
  const [orientation, setOrientation] = createSignal<SheetPrintOrientation>(SHEET_PRINT_DEFAULT_ORIENTATION);
  const geometry = () => SHEET_PRINT_GEOMETRY[snapshot()?.orientation ?? orientation()];
  const label = () => {
    const range = snapshot()?.range;
    return range ? REFERENCE.reference(range.startRow + 1, range.startColumn + 1) + ":" +
      REFERENCE.reference(range.endRow + 1, range.endColumn + 1) : "";
  };
  onMount(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const siblings = Array.from(root.parentElement?.children ?? []).filter((item): item is HTMLElement =>
      item instanceof HTMLElement && item !== root);
    const previousInert = siblings.map(item => item.inert);
    siblings.forEach(item => { item.inert = true; });
    close.focus();
    onCleanup(() => {
      siblings.forEach((item, index) => { item.inert = previousInert[index] ?? false; });
      if (previous?.isConnected) previous.focus();
    });
  });
  return (
    <section ref={root} class="sheet-print-preview" role="dialog" aria-modal="true"
      aria-label={props.language.text("printPreviewTitle")} onKeyDown={event => {
        if (event.key !== "Tab") return;
        const buttons = Array.from(root.querySelectorAll<HTMLElement>("button:not(:disabled),select:not(:disabled)"));
        const first = buttons[0], last = buttons[buttons.length - 1];
        if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last?.focus(); }
        else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus(); }
      }}>
      <header class="sheet-print-preview__toolbar">
        <div class="sheet-print-preview__summary">
          <strong>{props.language.text("printPreviewTitle")}</strong>
          <Show when={snapshot()}>
            <span>{snapshot()!.worksheetName} · {label()} · {snapshot()!.pages.length} {props.language.text("sheetPrintPages")} · A4</span>
            <span>{props.language.text(snapshot()!.selectionOnly ? "sheetPrintSelection" : "sheetPrintUsedArea")}</span>
          </Show>
          <span>{props.language.text("sheetPrintScopeHelp")}</span>
          <Show when={props.mode === "pdf"}><span>{props.language.text("sheetPrintPdfHelp")}</span></Show>
          <Show when={props.repository.printBusy()}><span role="status">{props.language.text("sheetPrintPreparing")}</span></Show>
          <Show when={props.repository.printError()}><span role="alert">{props.language.text(ERRORS[props.repository.printError()!])}</span></Show>
        </div>
        <div class="sheet-print-preview__actions">
          <label class="sheet-print-preview__orientation">
            <span>{props.language.text("sheetPrintOrientation")}</span>
            <select value={orientation()} disabled={props.repository.printBusy()}
              onChange={event => {
                const value = event.currentTarget.value;
                if (value !== "landscape" && value !== "portrait") return;
                setOrientation(value);
                void props.controller.openPrintPreview(value);
              }}>
              <option value="landscape">{props.language.text("sheetPrintLandscape")}</option>
              <option value="portrait">{props.language.text("sheetPrintPortrait")}</option>
            </select>
          </label>
          <button type="button" class="toolbar-button toolbar-button--primary"
            disabled={!snapshot() || props.repository.printBusy()}
            onClick={() => props.controller.printDocument()}>{props.language.text("printNow")}</button>
          <button ref={close} type="button" class="toolbar-button" onClick={props.onClose}>{props.language.text("close")}</button>
        </div>
      </header>
      <div class="sheet-print-preview__surface" aria-label={props.language.text("printPreviewDocumentAreaLabel")}>
        <For each={snapshot()?.pages ?? []}>{(page, index) =>
          <article class="sheet-print-page" style={{
            width: `${geometry().widthMm}mm`, "min-height": `${geometry().heightMm}mm`, padding: `${SHEET_PRINT.marginMm}mm`,
          }}>
            <header class="sheet-print-page__header"><strong>{snapshot()?.title}</strong><span>{snapshot()?.worksheetName}</span></header>
            <table style={{ width: `${SHEET_PRINT.rowHeaderWidthPx + page.columns.length * SHEET_PRINT.columnWidthPx}px` }}>
              <colgroup><col class="sheet-print-page__row-column" style={{ width: `${SHEET_PRINT.rowHeaderWidthPx}px` }}/><For each={page.columns}>{() => <col class="sheet-print-page__data-column" style={{ width: `${SHEET_PRINT.columnWidthPx}px` }}/>}</For></colgroup>
              <thead><tr><th scope="col"></th><For each={page.columns}>{column => <th scope="col">{column}</th>}</For></tr></thead>
              <tbody><For each={page.rows}>{row =>
                <tr><th scope="row">{row.number}</th><For each={row.cells}>{cell =>
                  <td style={{
                    "font-weight": cell.format?.bold ? "700" : "400",
                    "font-style": cell.format?.italic ? "italic" : "normal",
                    "text-decoration": cell.format?.underline ? "underline" : "none",
                    "text-align": cell.format?.horizontalAlignment && cell.format.horizontalAlignment !== "general"
                      ? cell.format.horizontalAlignment : cell.numeric ? "right" : "left",
                  }}>{cell.text}</td>
                }</For></tr>
              }</For></tbody>
            </table>
            <footer class="sheet-print-page__footer">{index() + 1} / {snapshot()?.pages.length}</footer>
          </article>
        }</For>
      </div>
    </section>
  );
}
