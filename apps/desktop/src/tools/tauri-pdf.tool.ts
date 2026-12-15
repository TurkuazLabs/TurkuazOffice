// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/tauri-pdf.tool.ts
// Amac: Binary PDF IPC ve onizleme adaptoru
// Modul - FileType: Tool - TypeScript
// Version: 0.1.0
// Aciklama: Native dialog and CSP-compatible data URL
// Bagimli Oldugu Katman: Tool -> Config -> Model

import { invoke } from "@tauri-apps/api/core";

import { IPC_COMMANDS } from "../config/ipc-commands";
import { PDF_VIEWER } from "../config/pdf-viewer";
import type { PdfDocumentView, PdfViewerPort } from "../models/pdf-viewer-model";

const INVALID_RESPONSE = "pdf.invalid_preview_response";
const PNG_SIGNATURE = [137, 80, 78, 71, 13, 10, 26, 10] as const;

export class TauriPdfTool implements PdfViewerPort {
  public open(): Promise<PdfDocumentView | null> {
    return invoke<PdfDocumentView | null>(IPC_COMMANDS.pdfOpenDocument);
  }

  public async render(pageIndex: number, zoom: number, antialias: boolean): Promise<string> {
    const png = await invoke<ArrayBuffer>(IPC_COMMANDS.pdfRenderPage, { pageIndex, zoom, antialias });
    if (!(png instanceof ArrayBuffer) || png.byteLength > PDF_VIEWER.maxPngBytes ||
      png.byteLength < PNG_SIGNATURE.length) {
      throw new Error(INVALID_RESPONSE);
    }
    const bytes = new Uint8Array(png);
    if (!PNG_SIGNATURE.every((byte, index) => bytes[index] === byte)) {
      throw new Error(INVALID_RESPONSE);
    }
    // The existing desktop CSP already admits image data URLs.
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onerror = () => reject(new Error(INVALID_RESPONSE));
      reader.onabort = () => reject(new Error(INVALID_RESPONSE));
      reader.onload = () => typeof reader.result === "string"
        ? resolve(reader.result)
        : reject(new Error(INVALID_RESPONSE));
      reader.readAsDataURL(new Blob([png], { type: PDF_VIEWER.mimeType }));
    });
  }

  public close(): Promise<void> {
    return invoke<void>(IPC_COMMANDS.pdfCloseDocument);
  }
}
