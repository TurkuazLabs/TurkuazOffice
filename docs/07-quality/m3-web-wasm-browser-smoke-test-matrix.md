<!--
Dosya Yolu: REPO_ROOT/docs/07-quality/m3-web-wasm-browser-smoke-test-matrix.md
Amac: M3 Web aggregate WASM browser runtime kabul matrisini tanimlar
Modul - FileType: Quality - Markdown
Version: 0.4.0
Aciklama: Gercek Chromium ve generated binding kalite kapisi
Bagimli Oldugu Katman: Tool | View | CI
-->

# M3 Web WASM Browser Smoke Test Matrix

| Alan | Dogrulama | Beklenen |
| --- | --- | --- |
| Kurulum | npm ci; Playwright 1.63.0 | Kilitli bagimlilik |
| Build | Gercek aggregate WASM + Vite production | Basarili |
| Browser | Loopback strict-port Chromium | Basarili |
| Network | Aggregate JS ve WASM response | Basarili; WASM MIME |
| Core bridge | Yalniz ilgili dt/dd degeri | rust-wasm |
| Core ABI | Yalniz ilgili dt/dd degeri | 1 |
| Native FS | Yalniz ilgili dt/dd degeri | Kapali |
| Console / pageerror | Runtime hata kaydi | Yok |
| Fallback | Status card | browser-contract yok |

Sonuc: Yeni aday SHA icin CI tamamlanmadan PASS yazilmaz.
Bu smoke, Writer TKO import/export veya IndexedDB belge round-trip testi
yerine gecmez ve production release onayi degildir.
