// Dosya Yolu: REPO_ROOT/apps/desktop/src/services/pdf-viewer.service.ts
// Amac: PDF oturumunda tekil islem ve gezinmeyi yonetir
// Modul - FileType: Service - TypeScript
// Version: 0.1.0
// Aciklama: Serialized operations, cancellation and stale-preview prevention
// Bagimli Oldugu Katman: Service -> Model -> Tool

import { createSignal } from "solid-js";

import { PDF_VIEWER } from "../config/pdf-viewer";
import type { PdfViewerPort, PdfViewerState } from "../models/pdf-viewer-model";

function initialState(): PdfViewerState {
  return {
    document: null, pageIndex: 0, zoom: PDF_VIEWER.initialZoom,
    antialias: PDF_VIEWER.initialAntialias, preview: null, busy: false, failed: false,
  };
}

export class PdfViewerService {
  private readonly signal = createSignal<PdfViewerState>(initialState());
  public readonly state = this.signal[0];

  public constructor(private readonly port: PdfViewerPort) {}

  private patch(change: Partial<PdfViewerState>): void {
    this.signal[1]((current) => ({ ...current, ...change }));
  }

  // @dev-id TO-PDF-UI-001
  // One active operation, including native selection and rendering.
  private async run(operation: () => Promise<void>): Promise<boolean> {
    if (this.state().busy) return false;
    this.patch({ busy: true, failed: false });
    try {
      await operation();
      return true;
    } catch {
      this.patch({ failed: true });
      return false;
    } finally {
      this.patch({ busy: false });
    }
  }

  private async refresh(): Promise<void> {
    this.patch({ preview: null });
    const { pageIndex, zoom, antialias } = this.state();
    const preview = await this.port.render(pageIndex, zoom, antialias);
    this.patch({ preview });
  }

  public open(): Promise<boolean> {
    return this.run(async () => {
      const document = await this.port.open();
      if (document === null) return;
      this.patch({
        document, pageIndex: 0, zoom: PDF_VIEWER.initialZoom,
        antialias: PDF_VIEWER.initialAntialias, preview: null,
      });
      await this.refresh();
    });
  }

  public page(delta: number): Promise<boolean> {
    return this.run(async () => {
      const { document, pageIndex } = this.state();
      if (document === null) return;
      const next = pageIndex + delta;
      if (!Number.isInteger(next) || next < 0 || next >= document.pageCount || next === pageIndex) return;
      this.patch({ pageIndex: next });
      await this.refresh();
    });
  }

  public zoom(delta: number): Promise<boolean> {
    return this.run(async () => {
      if (this.state().document === null) return;
      const next = Math.min(PDF_VIEWER.maxZoom, Math.max(PDF_VIEWER.minZoom, this.state().zoom + delta));
      if (!Number.isFinite(next) || next === this.state().zoom) return;
      this.patch({ zoom: next });
      await this.refresh();
    });
  }

  public antialias(enabled: boolean): Promise<boolean> {
    return this.run(async () => {
      if (this.state().document === null || this.state().antialias === enabled) return;
      this.patch({ antialias: enabled });
      await this.refresh();
    });
  }

  public close(): Promise<boolean> {
    return this.run(async () => {
      await this.port.close();
      this.signal[1]({ ...initialState(), busy: true });
    });
  }
}
