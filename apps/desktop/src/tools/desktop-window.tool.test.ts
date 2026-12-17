// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/desktop-window.tool.test.ts
// Amac: Native close request kararinin fail-closed contract testi
// Modul - Test TypeScript
// Version: 0.1.0
// Aciklama: Tauri callback mock; gercek native window acceptance ayridir
// Bagimli Oldugu Katman: Tool -> Tauri

import { describe, expect, it, vi } from "vitest";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { DesktopWindowTool } from "./desktop-window.tool";

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: vi.fn() }));

describe("Desktop native close guard", () => {
  it.each([true, false])("respects the application close decision %s", async (allowed) => {
    const preventDefault = vi.fn();
    const unlisten = vi.fn();
    const onCloseRequested = vi.fn(async (handler: (event: { preventDefault: () => void }) => Promise<void>) => {
      await handler({ preventDefault });
      return unlisten;
    });
    vi.mocked(getCurrentWindow).mockReturnValue({ onCloseRequested } as unknown as ReturnType<typeof getCurrentWindow>);
    const dispose = await new DesktopWindowTool().guardClose(async () => allowed);
    expect(preventDefault).toHaveBeenCalledTimes(allowed ? 0 : 1);
    dispose();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it("prevents native close when the decision fails", async () => {
    const preventDefault = vi.fn();
    const onCloseRequested = vi.fn(async (handler: (event: { preventDefault: () => void }) => Promise<void>) => {
      await handler({ preventDefault });
      return vi.fn();
    });
    vi.mocked(getCurrentWindow).mockReturnValue({ onCloseRequested } as unknown as ReturnType<typeof getCurrentWindow>);
    await new DesktopWindowTool().guardClose(async () => { throw new Error("unavailable"); });
    expect(preventDefault).toHaveBeenCalledOnce();
  });
});
