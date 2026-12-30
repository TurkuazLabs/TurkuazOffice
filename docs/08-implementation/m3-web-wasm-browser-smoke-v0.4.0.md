<!--
Dosya Yolu: REPO_ROOT/docs/08-implementation/m3-web-wasm-browser-smoke-v0.4.0.md
Amac: Generated aggregate Rust WASM browser kabulunu tanimlar
Modul - FileType: Docs - Markdown
Version: 0.4.0
Aciklama: PR #32 kontratini guncel Web bridge ve lockfile ile uzlastirir
Bagimli Oldugu Katman: Tool | Service | Controller | View | CI
-->

# M3 Web WASM Browser Smoke v0.4.0

PR #32'deki Chromium smoke amaci korunur; eski bagimliliklar ve Core-only
artifact yolu geri getirilmez. Mevcut `turkuaz-office-web-bridge` Rust crate'i
ve wasm-bindgen 0.2.129 aggregate bindingi build edilir. Production Vite
build generated JS/WASM'i icerir. Loopback strict-port preview'da Chromium
iki gercek response, WASM MIME, tam bridge/ABI/native filesystem degerleri
ve console/pageerror kontrolleriyle runtime zincirini denetler.

Playwright 1.63.0, onceki locked npm graph'i koruyan gercek cozumleyici
ciktisindan eklenir. [Kilit uretim kaniti](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/50146105268)
`6b9d49d8ca6b0848de2c6c2bbecf9814e9b2e231` adayinin artifact
17158926319 ve SHA256SUMS dosyalaridir. Girdi manifest/lock SHA256'lari
eslesir; uc Playwright paketi disinda mevcut paket kaydi degismez.
Gecici kilit cozucu kaldirilir ve tum `npm ci` kapilari korunur.

`Web WASM artifact` job'u generated build sonrasinda `npm ci`, pinli
Playwright Chromium kurulumu, production build ve `npm run smoke:wasm`
calistirir. Vitest varsayilan exclude listesi korunur; sadece browser
smoke ayri discovery kullanir. Yeni aday CI'si gerekli; bu dokuman
basarili runtime veya stable release iddiasi degildir.

Mevcut IndexedDB ve TKO composition kodu degismez. Belge import/export,
persistence ve native paket uyumlulugu kendi kabul kapsaminda kalir.
