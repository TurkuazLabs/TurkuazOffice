// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/desktop-window-close.tool.ts
// Amac: Main Tauri window close eventini onayli oturum kapanisina baglar
// Modul - FileType: Tool - TypeScript
// Version: 0.1.1
// Aciklama: Tek bekleyen close istegi, onay ve hata halinde iptal
// Bagimli Oldugu Katman: Tool

import { getCurrentWindow } from "@tauri-apps/api/window";

export class DesktopWindowCloseTool {
  public async register(
    approve: () => Promise<boolean>,
    reset: () => void,
  ): Promise<() => void> {
    const mainWindow = getCurrentWindow();
    let pending = false;
    return mainWindow.onCloseRequested(async (event) => {
      // Tauri's helper otherwise destroys the window after the callback.
      event.preventDefault();
      if (pending) {
        return;
      }
      pending = true;
      try {
        if (await approve()) {
          await mainWindow.destroy();
        }
      } catch (error: unknown) {
        console.error("Office window close failed", error);
      } finally {
        reset();
        pending = false;
      }
    });
  }
}
