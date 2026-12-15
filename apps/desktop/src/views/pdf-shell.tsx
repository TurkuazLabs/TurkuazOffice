// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/pdf-shell.tsx
// Amac: Salt okunur PDF ekranini render eder
// Modul - FileType: View - TSX
// Version: 0.1.0
// Aciklama: Shared titlebar, navigation, zoom, AA and localized status
// Bagimli Oldugu Katman: View -> Service -> Language

import { Show } from "solid-js";

import { PDF_VIEWER } from "../config/pdf-viewer";
import type { LanguageService } from "../language/language-service";
import type { PdfViewerService } from "../services/pdf-viewer.service";
import { SuiteTitlebar } from "./suite-titlebar";
import "./pdf-shell.css";

interface PdfShellProps {
  readonly service: PdfViewerService;
  readonly language: LanguageService;
  readonly onHome: () => void;
}

export function PdfShell(props: PdfShellProps) {
  const state = props.service.state;
  const locked = () => state().busy || state().document === null;
  const home = async () => {
    if (await props.service.close()) props.onHome();
  };

  return (
    <main class="pdf-shell">
      <SuiteTitlebar
        moduleIcon="pdf"
        moduleName={props.language.text("startCenterPdf")}
        documentName={props.language.text(state().document === null ? "pdfNoDocument" : "pdfReadOnly")}
        language={props.language}
        onHome={() => void home()}
        homeDisabled={state().busy}
      />
      <nav class="pdf-shell__toolbar" aria-label={props.language.text("pdfToolbar")}>
        <button type="button" disabled={state().busy} onClick={() => void props.service.open()}>
          {props.language.text("pdfOpen")}
        </button>
        <button type="button" disabled={locked()} onClick={() => void props.service.close()}>
          {props.language.text("pdfClose")}
        </button>
        <button type="button" disabled={locked() || state().pageIndex === 0}
          onClick={() => void props.service.page(-1)}>{props.language.text("pdfPrevious")}</button>
        <span class="pdf-shell__counter" aria-live="polite">
          {props.language.text("pdfPage")} {state().document === null ? 0 : state().pageIndex + 1} / {state().document?.pageCount ?? 0}
        </span>
        <button type="button" disabled={locked() || state().pageIndex + 1 >= (state().document?.pageCount ?? 0)}
          onClick={() => void props.service.page(1)}>{props.language.text("pdfNext")}</button>
        <button type="button" disabled={locked() || state().zoom <= PDF_VIEWER.minZoom}
          onClick={() => void props.service.zoom(-PDF_VIEWER.zoomStep)}>{props.language.text("pdfZoomOut")}</button>
        <span>{Math.round(state().zoom * 100)}%</span>
        <button type="button" disabled={locked() || state().zoom >= PDF_VIEWER.maxZoom}
          onClick={() => void props.service.zoom(PDF_VIEWER.zoomStep)}>{props.language.text("pdfZoomIn")}</button>
        <label>
          <input type="checkbox" disabled={locked()} checked={state().antialias}
            onChange={(event) => void props.service.antialias(event.currentTarget.checked)} />
          {props.language.text("pdfAntialias")}
        </label>
      </nav>
      <section class="pdf-shell__canvas" aria-busy={state().busy} aria-label={props.language.text("pdfPreview")}>
        <Show when={state().preview} keyed fallback={
          <Show when={!state().busy && !state().failed && state().document === null}>
            <p>{props.language.text("pdfEmpty")}</p>
          </Show>
        }>
          {(src) => <img src={src} alt={props.language.text("pdfPreview")} />}
        </Show>
      </section>
      <footer class="pdf-shell__status" role="status">
        {props.language.text(state().busy ? "pdfLoading" : state().failed ? "pdfError" : "pdfReadOnly")}
      </footer>
    </main>
  );
}
