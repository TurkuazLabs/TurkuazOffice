// Dosya Yolu: REPO_ROOT/apps/desktop/src/services/pdf-viewer.service.test.ts
// Amac: PDF UI oturum akisini test eder
// Modul - FileType: Test - TypeScript
// Version: 0.1.0
// Aciklama: Navigation, cancellation, stale preview and overlapping operations
// Bagimli Oldugu Katman: Test -> Service

import { describe, expect, it, vi } from "vitest";

import { PdfViewerService } from "./pdf-viewer.service";

function setup() {
  const port = {
    open: vi.fn<() => Promise<{ pageCount: number } | null>>().mockResolvedValue({ pageCount: 2 }),
    render: vi.fn<(index: number, zoom: number, aa: boolean) => Promise<string>>().mockResolvedValue("data:image/png;base64,AA=="),
    close: vi.fn<() => Promise<void>>().mockResolvedValue(undefined),
  };
  return { port, service: new PdfViewerService(port) };
}

describe("PdfViewerService", () => {
  it("opens, navigates, zooms and toggles AA through one port", async () => {
    const { port, service } = setup();
    expect(await service.open()).toBe(true);
    await service.page(1);
    await service.page(1);
    await service.zoom(0.25);
    await service.antialias(false);
    expect(port.render.mock.calls).toEqual([[0, 1, true], [1, 1, true], [1, 1.25, true], [1, 1.25, false]]);
    expect(service.state().pageIndex).toBe(1);
  });

  it("preserves the previous snapshot on cancelled or failed open", async () => {
    const { port, service } = setup();
    await service.open();
    const before = service.state().preview;
    port.open.mockResolvedValueOnce(null);
    await service.open();
    expect(service.state().preview).toBe(before);
    port.open.mockRejectedValueOnce(new Error("invalid"));
    expect(await service.open()).toBe(false);
    expect(service.state().preview).toBe(before);
    expect(service.state().failed).toBe(true);
  });

  it("never shows an old page after render failure and clears on close", async () => {
    const { port, service } = setup();
    await service.open();
    port.render.mockRejectedValueOnce(new Error("unsupported"));
    expect(await service.page(1)).toBe(false);
    expect(service.state().preview).toBeNull();
    expect(service.state().pageIndex).toBe(1);
    expect(service.state().failed).toBe(true);
    await service.close();
    expect(service.state().document).toBeNull();
    expect(service.state().busy).toBe(false);
  });

  it("rejects overlapping commands before native open completes", async () => {
    const { port, service } = setup();
    let finish: (value: { pageCount: number } | null) => void = () => {};
    port.open.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const pending = service.open();
    expect(await service.close()).toBe(false);
    expect(port.close).not.toHaveBeenCalled();
    finish(null);
    expect(await pending).toBe(true);
  });
});
