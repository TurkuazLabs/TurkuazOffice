<!--
Dosya Yolu: REPO_ROOT/docs/07-quality/compatibility-matrix.md
Amac: Platform ve format destek seviyelerini kanitla takip eder
Modul - Markdown
Version: 0.3.1
Aciklama: Kaynak, adapter, UI ve paketleme kanitlarini ayri tutar
Bagimli Oldugu Katman: Documentation
-->

# Uyumluluk Matrisi

Kaynak baseline: [69dd28e](https://github.com/TurkuazLabs/TurkuazOffice/commit/69dd28ed841b67225fbb238fe459a51b4fe5db64).
[Workspace CI](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/46081043612)
bu baseline icin Windows/Linux Rust testleri, Desktop/Web frontend kalite
kontrolleri ve WASM artifact uretimini basarili raporlar. Bu kosu gercek GUI,
installer lifecycle veya formatlar arasi tam uyumluluk kaniti degildir.

## Platform

| Platform | Foundation | Writer | Sheet | Runtime / dagitim siniri |
|---|---|---|---|---|
| Windows | Desktop baseline | M1 baseline | R2/R2.x baseline | Rust CI PASS; GUI ve installer lifecycle bu kosuda NOT RUN |
| Linux | Desktop baseline | M1 baseline | R2/R2.x baseline | Rust CI PASS; GUI ve installer lifecycle bu kosuda NOT RUN |
| macOS | Planlanan | Planlanan | Planlanan | Native kabul UNKNOWN |
| Web | M3 SolidJS/WASM | TKO codec/session foundation | Kullanici yuzeyi planlanan | Web build/unit/WASM CI PASS; gercek tarayici kabul bu kosuda NOT RUN |
| Android | Scaffold/planlanan | M5 planlanan | M5 planlanan | Native kabul UNKNOWN |
| iOS | Scaffold/planlanan | M5 planlanan | M5 planlanan | Native kabul UNKNOWN |

## Format

| Format | Import | Export | Sinir / hedef |
|---|---|---|---|
| TKO Writer | Native baseline | Native baseline | Writer Open/Save ve recovery; tam uyumluluk iddiasi yok |
| TKO Sheet | Planlanan | Planlanan | Native Sheet persistence R2 kapsam disi |
| TXT | Planlanan | Planlanan | M1 hedef kaydi; adapter kaniti UNKNOWN |
| HTML | Planlanan | Planlanan | Clipboard HTML destegi dosya adapteri degildir |
| DOCX | Kismi | Kismi | M1 paragraph/run/page minimum; desteklenmeyen ozellikler raporlanir veya reddedilir |
| PDF | N/A | Kismi | M1 text/paragraph/page minimum |
| CSV | Kismi | Kismi | M2 UTF-8 text import, typed value export; Sheet Desktop dosya akisi kaniti yok |
| XLSX | Kismi | Kismi | M2 value-only baseline + R2.x table/conditional-format metadata; formul destegi yok |
| PPTX | Planlanan | Planlanan | M6 |
| ODT | Gelecek | Gelecek | TBD |

XLSX adapteri canonical formul iceren hucreyi `UnsupportedFormula` ile
reddeder; Sheet icinde formul hesaplanabilmesi XLSX formul round-trip
destegi anlamina gelmez. Sheet adapter kapsami ile Desktop Open/Save
kapsami birbirinden ayridir.

## Dagitim ve surum

- Workspace/desktop paket surumu v0.3.1; v0.5.0-v0.12.0 feature dilimi
  etiketleri tek basina yeni yayinlanmis urun surumu degildir.
- R1 Windows NSIS tarihsel preview kapsamina aittir. Guncel Desktop
  `tauri:build:windows` komutu `tauri build --no-bundle` ile ham EXE
  uretir; bu komut tek basina imzali installer veya release kaniti degildir.
- Linux Desktop build komutu DEB/AppImage hedefler. Bu baseline CI kosusunda
  paketleme ve temiz kurulum kabul kaniti bulunmuyor.
- Acik PR ozellikleri main kapsaminda tamamlanmis sayilmaz.

## Kaynaklar

- [README](../../README.md)
- [Roadmap](../05-roadmap/roadmap.md)
- [Desktop package config](../../apps/desktop/package.json)
- [XLSX service](../../crates/turkuaz-office-format-adapters/src/services/sheet_xlsx_service.rs)

Bu tablo pazarlama veya release onayi degildir. Gercek format round-trip,
GUI, platform ve installer kanitlari ilgili aday SHA ile ayri dogrulanir.
