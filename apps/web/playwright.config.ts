// Dosya Yolu: REPO_ROOT/apps/web/playwright.config.ts
// Amac: Generated WASM browser smoke icin Chromium ve production preview kontrati
// Modul - FileType: Config - TypeScript
// Version: 0.4.0
// Aciklama: Yalniz loopback ve strict port; mevcut sunucu kullanilmaz
// Bagimli Oldugu Katman: Config | Test | CI

import { defineConfig, devices } from "@playwright/test";

const previewUrl = "http://127.0.0.1:4173";

export default defineConfig({
  testDir: "./tests/smoke",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: "line",
  timeout: 30_000,
  use: {
    ...devices["Desktop Chrome"],
    browserName: "chromium",
    baseURL: previewUrl,
  },
  webServer: {
    command: "npm run preview -- --host 127.0.0.1 --port 4173 --strictPort",
    url: previewUrl,
    reuseExistingServer: false,
    timeout: 30_000,
  },
});
