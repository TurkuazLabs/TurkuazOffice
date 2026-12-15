// Dosya Yolu: REPO_ROOT/apps/desktop/src/models/pdf-viewer-model.ts
// Amac: PDF goruntuleme oturum kontratini tanimlar
// Modul - FileType: Model - TypeScript
// Version: 0.1.0
// Aciklama: Immutable metadata and preview state
// Bagimli Oldugu Katman: Model

export interface PdfDocumentView {
  readonly pageCount: number;
}

export interface PdfViewerPort {
  open(): Promise<PdfDocumentView | null>;
  render(pageIndex: number, zoom: number, antialias: boolean): Promise<string>;
  close(): Promise<void>;
}

export interface PdfViewerState {
  readonly document: PdfDocumentView | null;
  readonly pageIndex: number;
  readonly zoom: number;
  readonly antialias: boolean;
  readonly preview: string | null;
  readonly busy: boolean;
  readonly failed: boolean;
}
