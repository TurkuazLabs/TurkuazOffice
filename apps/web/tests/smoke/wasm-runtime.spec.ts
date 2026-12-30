// Dosya Yolu: REPO_ROOT/apps/web/tests/smoke/wasm-runtime.spec.ts
// Amac: Aggregate Rust WASM bindinginin gercek Chromium runtimeinda yuklenmesini dogrular
// Modul - FileType: Test - TypeScript
// Version: 0.4.0
// Aciklama: Gercek JS/WASM response, kesin Core capability degerleri ve browser hatalari
// Bagimli Oldugu Katman: Tool -> Service -> Controller -> View

import { expect, test } from "@playwright/test";

test("loads generated aggregate Rust WASM instead of browser fallback", async ({ page, baseURL }) => {
  if (!baseURL) throw new Error("Production preview baseURL is required");

  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  page.on("pageerror", (error) => errors.push(error.message));

  const jsUrl = new URL("/wasm/turkuaz_office_web_bridge.js", baseURL).href;
  const wasmUrl = new URL("/wasm/turkuaz_office_web_bridge_bg.wasm", baseURL).href;
  const [jsResponse, wasmResponse, navigation] = await Promise.all([
    page.waitForResponse((response) => response.url() === jsUrl),
    page.waitForResponse((response) => response.url() === wasmUrl),
    page.goto("/"),
  ]);

  expect(navigation?.ok()).toBe(true);
  expect(jsResponse.ok()).toBe(true);
  expect(wasmResponse.ok()).toBe(true);
  expect(await wasmResponse.headerValue("content-type")).toContain("application/wasm");

  const valueFor = (label: RegExp) =>
    page.locator(".status-grid > div").filter({
      has: page.locator("dt").filter({ hasText: label }),
    }).locator("dd");

  await expect(valueFor(/^Core bridge$/)).toHaveText("rust-wasm");
  await expect(valueFor(/^Core ABI$/)).toHaveText("1");
  await expect(valueFor(/^Native dosya sistemi$/)).toHaveText("Kapali");
  await expect(page.locator(".status-card")).not.toContainText("browser-contract");
  expect(errors).toEqual([]);
});
