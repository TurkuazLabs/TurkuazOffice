// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/native-file-dialog.tool.test.ts
// Amac: Kapatma onayinin yerellestirilmis dugme sonucunu guvenli yorumlar
// Modul - FileType: Test - TypeScript
// Version: 0.1.0
// Aciklama: Acik Save/Discard secimi disindaki sonuc Cancel olarak kalir
// Bagimli Oldugu Katman: Tool

import { afterEach, describe, expect, it, vi } from "vitest";
import { NativeFileDialogTool } from "./native-file-dialog.tool";

const native = vi.hoisted(() => ({ message: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  message: native.message,
  confirm: vi.fn(),
  open: vi.fn(),
  save: vi.fn(),
}));
afterEach(() => vi.resetAllMocks());

describe("NativeFileDialogTool close decision", () => {
  const labels = { save: "Kaydet", discard: "Kaydetme", cancel: "İptal" };
  it.each([
    ["Kaydet", "save"], ["Kaydetme", "discard"], ["İptal", "cancel"],
    ["Cancel", "cancel"], ["No", "cancel"], ["", "cancel"], [null, "cancel"],
  ] as const)("maps %s to %s without accidental discard", async (result, expected) => {
    native.message.mockResolvedValue(result);
    const tool = new NativeFileDialogTool();
    await expect(tool.chooseWriterClose("Değişiklikler kaydedilsin mi?", "Kapat", labels)).resolves.toBe(expected);
    expect(native.message).toHaveBeenCalledExactlyOnceWith("Değişiklikler kaydedilsin mi?", {
      title: "Kapat", kind: "warning",
      buttons: { yes: labels.save, no: labels.discard, cancel: labels.cancel },
    });
  });

  it("propagates dialog failure to the fail-closed service boundary", async () => {
    native.message.mockRejectedValue(new Error("dialog failed"));
    await expect(new NativeFileDialogTool().chooseWriterClose("Close?", "Close", labels)).rejects.toThrow("dialog failed");
  });
});
