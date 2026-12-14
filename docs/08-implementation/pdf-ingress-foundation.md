<!--
Dosya Yolu: REPO_ROOT/docs/08-implementation/pdf-ingress-foundation.md
Amac: Bagimsiz PDF modulunun ilk girdi kontratini kaydeder
Modul - FileType: Documentation - Markdown
Version: 0.3.1
Aciklama: Bounded reader ve strict envelope preflight; parser/renderer kabul siniri
Bagimli Oldugu Katman: Documentation -> Service -> Model
-->

# PDF ingress foundation

Durum: Ilk envelope preflight 1eb1f18 icin dogrulandi. ADR 0022, PR #85'tedir. Klasik xref okuma dilimi yeni CI bekliyor.

GOAL: Writer export adapterini degistirmeden PDF okuma icin ayri
workspace crate ve guvenli ilk girdi siniri. Kanonik giris:
turkuaz-office-pdf::read_pdf_envelope(Read). UI veya dosya association
aktif edilmez. Yeni harici dependency yok.

Strict preflight:
- 32 MiB girdi siniri, en fazla limit + 1 byte okunur.
- Offset 0'da PDF 1.0-1.7 veya 2.0 header; CR/LF/CRLF.
- Son 1024 byte icinde final startxref, decimal byte offset ve
  EOF marker. Offset header sonrasinda, final trailer oncesinde.
- Hatali IO, boyut, version, footer ve offset typed hata.
- Byte'lar degistirilmez. Envelope API klasik xref veya stream yapisinin
  icerigini dogrulamaz; onarim veya guess yoktur.
- PDF header, catalog tarafindan override edilebilir; bu API
  yalniz header versiyonunu raporlar.

ACCEPTANCE: public API unit/integration, fmt/check/clippy ve tam
workspace CI. Kaynak: PDF Association ISO 32000-2:2020 clause 7
errata https://pdf-issues.pdfa.org/32000-2-2020/clause07.html .

BLOCKERS: Bu API gecerli PDF, guvenli PDF veya render izni vermez.
Parser dependency/lisans/advisory audit, encrypted file policy,
object/xref graph, stream expansion budget, CPU/time limit,
sandboxed rendering, page count, metadata, real PDF fixtures
ve Windows/Linux native kabul sonraki zorunlu asamalardir.
Read implementasyonu blocking olabilir; ingress byte limit bir
timeout veya mutlak memory budget degildir. Strict profile bazi
tolerant reader'larin kabul ettigi dosyalari reddedebilir.
Writer PDF export ve Desktop composition degismedi.

## P-PDF.02 - Bounded classic xref inspection

10 Aralik 2026 baseline: modules/pdf 1eb1f18, workspace 48485688112,
preview 48485688140, audit 48485688126 PASS. Windows ve Linux ayri
envelope_tests 8/8 PASS. PR #87 draft, develop hedefi korunur.

Yeni API read_classic_xref(&PdfEnvelope) yalniz final klasik xref
section icindeki fixed-width kayitlari okur. Kaynak ISO 32000-2:2020
7.5.4 ve 7.5.5 errata:
https://pdf-issues.pdfa.org/32000-2-2020/clause07.html

- 100000 kayit, 64 byte control-line/prefix limiti. Girdi envelope
  siniri 32 MiB korunur. Sparse object ID icin dense buffer yoktur.
- Subsection count/range, duplicate ID, generation, flag ve 20 byte
  entry bicimi checked arithmetic ile dogrulanir.
- In-use offset header sonrasinda ve xref section oncesinde olmalidir;
  free entry next-free ID olarak ayrilir. Obje icerigi okunmaz.
- Final startxref siniri disina cikilmaz; trailer dictionary prefix
  aranir ama dictionary ayrismaz. Onceki revision'lar takip edilmez.
- Xref stream typed unsupported; incremental/hybrid/encryption,
  trailer /Size ve /Root, free-chain, object identity/graph,
  decompression ve renderer validation henuz yoktur.
- Sonuc sadece bu section kayitlaridir, PDF validity, encryption-free
  guarantee veya render izni DEGILDIR. Tam ISO uyumlulugu iddia edilmez.

10 yeni public API testi: object offsets, EOL, sparse range, xref
stream, count overflow, entry budget, malformed records, offset range,
overlap ve trailer prefix. Yeni testler CI bekliyor. Yeni dependency,
workspace/lock degisikligi, IPC, UI, Writer veya diger modul degisikligi yok.

## P-PDF.03 - Classic xref compiler-backed acceptance

14 Aralik 2026, 9415d70: Linux Rust job 151661353491 ve Windows
Rust job 151661353748, classic_xref_tests 10/10 ve envelope_tests
8/8 PASS. Preview 49291929903 ve audit 49291930189 PASS.
Workspace 49291929879 FAIL: Rust quality job 151661353456 Format
adiminda sekiz rustfmt diff'i; check/clippy bu job'da calismadi.
Iki dosyaya CI'nin sekiz exact format hunk'i uygulandi. Davranis,
test sayisi, dependency, public API ve diger modul degismedi.
Yeni exact SHA quality CI bekleniyor; local Rust toolchain mevcut degil.

## P-PDF.04 - Indirect object header inspection

P-PDF.03 exact SHA 600460b: workspace 49295506913, preview
49295506851, audit 49295506925 all PASS. Windows job 151673708494
and Linux job 151673708707 each confirm 18/18 PDF tests; Rust quality
151673709048 passed.

New read_classic_object_headers(&PdfEnvelope) uses the existing
read_classic_xref entry point on the same immutable envelope. Only
in-use records are inspected. Each prefix is limited to 128 bytes
and cannot cross the final xref boundary. Exact unsigned object ID,
generation and obj token boundary are required; mismatches fail with
typed errors. The result contains locations and header ends sorted
by object number, not a parsed body or trusted object range.

Eight public API tests cover a synthetic one-page catalog/page-tree/
page/content-stream fixture, generation/whitespace, free records,
identity mismatches, malformed tokens and offsets, prefix budget,
aliases, and propagated xref errors. The one-page fixture is not
rendered and does not prove page-tree parsing. Comments between header
tokens are outside this strict initial profile. Previous xref sections,
compressed objects, trailer dictionary, encryption, object body/stream
parsing, page graph validation and sandboxed renderer remain open.
No dependency, workspace, IPC, Writer or Sheet changes. New tests and
quality gates require exact-SHA CI; local Rust toolchain unavailable.

## P-PDF.05 - Object header compiler-backed acceptance

14 Aralik 2026, 4847a5c: Windows Rust job 151786034653 ve Linux
Rust job 151786034622, object_header_tests 8/8, classic_xref_tests
10/10, envelope_tests 8/8 PASS. Preview 49327145167 ve audit
49327145593 PASS. Workspace 49327145196 FAIL: Rust quality job
151786034803 Format adiminda dort rustfmt diff'i; bu job'in sonraki
check/clippy adimlari calismadi. Iki dosyada dort exact CI format
hunk'i uygulandi. Davranis, public API ve test sayisi degismedi.
Yeni exact SHA CI bekleniyor. Yerel Rust toolchain yok; belge body,
trailer dictionary, page tree, encryption ve renderer henuz acik.
