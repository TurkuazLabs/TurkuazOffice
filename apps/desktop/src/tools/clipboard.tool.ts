// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/clipboard.tool.ts
// # 📌 Amac: Browser ClipboardEvent ve DataTransfer API detaylarini Service katmanindan izole eder
// # 📌 Modul - FileType: Tool - TypeScript
// # Version: 0.2.0
// # Aciklama: Internal MIME, HTML ve plain-text representation okuma/yazma ile default event tuketimini yapar
// Bagimli Oldugu Katman: Tool -> Config -> Model

import {
  WRITER_CLIPBOARD_IMAGE_MEDIA_TYPES,
  WRITER_CLIPBOARD_MAX_IMAGE_BYTES,
  WRITER_CLIPBOARD_MIME,
} from "../config/clipboard";
import type {
  ClipboardImageModel,
  ClipboardTransferModel,
  ClipboardWriteModel,
} from "../models/clipboard-model";

export class ClipboardTool {
  public read(event: ClipboardEvent): ClipboardTransferModel | null {
    const clipboardData = event.clipboardData;
    if (clipboardData === null) {
      return null;
    }
    return {
      internalFragment: this.readType(clipboardData, WRITER_CLIPBOARD_MIME.internal),
      html: this.readType(clipboardData, WRITER_CLIPBOARD_MIME.html),
      plainText: this.readType(clipboardData, WRITER_CLIPBOARD_MIME.plainText),
    };
  }

  public async readImage(event: ClipboardEvent): Promise<ClipboardImageModel | null> {
    const clipboardData = event.clipboardData;
    if (clipboardData === null) {
      return null;
    }

    const itemFiles = Array.from(clipboardData.items)
      .filter((item) => item.kind === "file")
      .map((item) => item.getAsFile())
      .filter((file): file is File => file !== null);
    const candidates = itemFiles.length > 0
      ? itemFiles
      : Array.from(clipboardData.files);
    const file = candidates.find(
      (candidate) =>
        WRITER_CLIPBOARD_IMAGE_MEDIA_TYPES.has(candidate.type) &&
        candidate.size > 0 &&
        candidate.size <= WRITER_CLIPBOARD_MAX_IMAGE_BYTES,
    );
    if (file === undefined) {
      return null;
    }

    try {
      const data = new Uint8Array(await file.arrayBuffer());
      if (data.byteLength === 0 || data.byteLength > WRITER_CLIPBOARD_MAX_IMAGE_BYTES) {
        return null;
      }
      return {
        mediaType: file.type,
        data: Array.from(data),
      };
    } catch {
      return null;
    }
  }

  public write(event: ClipboardEvent, payload: ClipboardWriteModel): boolean {
    const clipboardData = event.clipboardData;
    if (clipboardData === null) {
      return false;
    }

    const wrote = this.writeType(clipboardData, WRITER_CLIPBOARD_MIME.plainText, payload.plainText);
    if (!wrote) {
      return false;
    }
    if (payload.html !== "") {
      this.writeType(clipboardData, WRITER_CLIPBOARD_MIME.html, payload.html);
    }
    if (payload.internalFragment !== "") {
      this.writeType(clipboardData, WRITER_CLIPBOARD_MIME.internal, payload.internalFragment);
    }
    event.preventDefault();
    return true;
  }

  public consume(event: ClipboardEvent): void {
    event.preventDefault();
  }

  private readType(clipboardData: DataTransfer, mime: string): string {
    try {
      return clipboardData.getData(mime);
    } catch {
      return "";
    }
  }

  private writeType(clipboardData: DataTransfer, mime: string, value: string): boolean {
    try {
      clipboardData.setData(mime, value);
      return true;
    } catch {
      return false;
    }
  }
}
