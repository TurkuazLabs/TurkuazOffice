// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/desktop-window.tool.ts
// Amac: Native window close event'ini uygulama karar kontratina baglar
// Modul - Tool TypeScript
// Version: 0.1.0
// Aciklama: Tauri onCloseRequested ve fail-closed event handling
// Bagimli Oldugu Katman: Tool -> Tauri

import { getCurrentWindow } from "@tauri-apps/api/window";

export class DesktopWindowTool {
  public guardClose(canClose: () => Promise<boolean>): Promise<() => void> {
    return getCurrentWindow().onCloseRequested(async (event) => {
      try {
        if (!(await canClose())) {
          event.preventDefault();
        }
      } catch {
        event.preventDefault();
      }
    });
  }
}
