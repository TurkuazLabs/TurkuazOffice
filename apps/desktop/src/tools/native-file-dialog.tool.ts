// # 📄 Dosya Yolu: E:/Projects/TurkuazOffice/apps/desktop/src/tools/native-file-dialog.tool.ts
// # 📌 Amac: Desktop native open/save/confirm dialoglarini Tauri plugin arkasinda kapsuller
// # 📌 Modul - FileType: Tool - TypeScript
// # Version: 0.2.1
// # Aciklama: Service katmanina platform dialog detaylarini sizdirmadan TKO dosya secimi ve discard onayi saglar
// Bagimli Oldugu Katman: Tool -> Config

import { confirm, message, open, save } from "@tauri-apps/plugin-dialog";

import { DOCX_FILE_EXTENSIONS, PDF_FILE_EXTENSIONS, TKO_FILE_EXTENSIONS } from "../config/file-format";

export type WriterCloseDecision = "save" | "discard" | "cancel";

export class NativeFileDialogTool {
  public async chooseWriterClose(
    text: string,
    title: string,
    labels: Readonly<{ save: string; discard: string; cancel: string }>,
  ): Promise<WriterCloseDecision> {
    const result = await message(text, {
      title, kind: "warning",
      buttons: { yes: labels.save, no: labels.discard, cancel: labels.cancel },
    });
    // Unrecognized results (including window dismissal) must never discard.
    return result === labels.save ? "save" : result === labels.discard ? "discard" : "cancel";
  }

  public openTko(filterName: string): Promise<string | null> {
    return open({
      multiple: false,
      directory: false,
      filters: [{ name: filterName, extensions: [...TKO_FILE_EXTENSIONS] }],
    });
  }

  public saveTko(filterName: string): Promise<string | null> {
    return save({
      filters: [{ name: filterName, extensions: [...TKO_FILE_EXTENSIONS] }],
    });
  }

  public openDocx(filterName: string): Promise<string | null> {
    return open({
      multiple: false,
      directory: false,
      filters: [{ name: filterName, extensions: [...DOCX_FILE_EXTENSIONS] }],
    });
  }

  public saveDocx(filterName: string): Promise<string | null> {
    return save({
      filters: [{ name: filterName, extensions: [...DOCX_FILE_EXTENSIONS] }],
    });
  }

  public savePdf(filterName: string): Promise<string | null> {
    return save({
      filters: [{ name: filterName, extensions: [...PDF_FILE_EXTENSIONS] }],
    });
  }

  public confirmDiscard(message: string, title: string): Promise<boolean> {
    return confirm(message, { title, kind: "warning" });
  }
}
