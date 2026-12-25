// Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/desktop-window-close.tool.test.ts
// Amac: Native close isteklerinin tek onay kapisindan gecmesini dogrular
// Modul - FileType: Test - TypeScript
// Version: 0.1.1
// Aciklama: Eszamanli istek, iptal, onay ve destroy hatasi
// Bagimli Oldugu Katman: Tool

import { afterEach, describe, expect, it, vi } from "vitest";
import { DesktopWindowCloseTool } from "./desktop-window-close.tool";

const native = vi.hoisted(() => ({
  onCloseRequested: vi.fn(),
  destroy: vi.fn(),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => native,
}));

type CloseEvent = { preventDefault: () => void };
type CloseHandler = (event: CloseEvent) => Promise<void>;

async function register(approve: () => Promise<boolean>, reset: () => void): Promise<CloseHandler> {
  native.onCloseRequested.mockResolvedValue(() => undefined);
  native.destroy.mockResolvedValue(undefined);
  await new DesktopWindowCloseTool().register(approve, reset);
  expect(native.onCloseRequested).toHaveBeenCalledTimes(1);
  return native.onCloseRequested.mock.calls[0]![0] as CloseHandler;
}

afterEach(() => {
  vi.resetAllMocks();
  vi.restoreAllMocks();
});

describe("DesktopWindowCloseTool", () => {
  it("returns the native listener disposer to the suite", async () => {
    const dispose = vi.fn();
    native.onCloseRequested.mockResolvedValue(dispose);
    const result = await new DesktopWindowCloseTool().register(async () => true, vi.fn());
    expect(result).toBe(dispose);
    result();
    expect(dispose).toHaveBeenCalledOnce();
  });

  it("prevents every native close, serializes approval and permits a later retry", async () => {
    let decide!: (approved: boolean) => void;
    const approval = new Promise<boolean>((resolve) => { decide = resolve; });
    const approve = vi.fn().mockReturnValueOnce(approval).mockResolvedValueOnce(true);
    const reset = vi.fn();
    const close = await register(approve, reset);
    const first = { preventDefault: vi.fn() };
    const duplicate = { preventDefault: vi.fn() };
    const running = close(first);
    await close(duplicate);
    expect(first.preventDefault).toHaveBeenCalledTimes(1);
    expect(duplicate.preventDefault).toHaveBeenCalledTimes(1);
    expect(approve).toHaveBeenCalledTimes(1);
    expect(native.destroy).not.toHaveBeenCalled();
    expect(reset).not.toHaveBeenCalled();

    decide(false);
    await running;
    expect(reset).toHaveBeenCalledTimes(1);
    expect(native.destroy).not.toHaveBeenCalled();
    await close({ preventDefault: vi.fn() });
    expect(approve).toHaveBeenCalledTimes(2);
    expect(native.destroy).toHaveBeenCalledTimes(1);
    expect(reset).toHaveBeenCalledTimes(2);
  });

  it.each(["approval", "destroy"] as const)("resets the close gate after %s failure", async (failure) => {
    const log = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const approve = failure === "approval"
      ? vi.fn().mockRejectedValueOnce(new Error("approval failed")).mockResolvedValueOnce(true)
      : vi.fn().mockResolvedValue(true);
    const reset = vi.fn();
    const close = await register(approve, reset);
    if (failure === "destroy") {
      native.destroy.mockRejectedValueOnce(new Error("destroy failed"));
    }
    await expect(close({ preventDefault: vi.fn() })).resolves.toBeUndefined();
    expect(log).toHaveBeenCalledTimes(1);
    expect(reset).toHaveBeenCalledTimes(1);
    expect(native.destroy).toHaveBeenCalledTimes(failure === "destroy" ? 1 : 0);
    await close({ preventDefault: vi.fn() });
    expect(approve).toHaveBeenCalledTimes(2);
    expect(native.destroy).toHaveBeenCalledTimes(failure === "destroy" ? 2 : 1);
    expect(reset).toHaveBeenCalledTimes(2);
  });
});
