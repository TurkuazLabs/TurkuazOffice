<!--
Dosya Yolu: REPO_ROOT/docs/08-implementation/pdf-ingress-foundation.md
Amac: Bagimsiz PDF modulunun ilk girdi kontratini kaydeder
Modul - FileType: Documentation - Markdown
Version: 0.1.0
Aciklama: Bounded reader ve strict envelope preflight; parser/renderer kabul siniri
Bagimli Oldugu Katman: Documentation -> Service -> Model
-->

# PDF ingress foundation

Durum: Taslak; test ve CI kaniti bekleniyor. ADR 0022, PR #85'tedir.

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
- Byte'lar degistirilmez. Klasik xref veya stream yapisinin
  icerigi dogrulanmaz; onarim veya guess yoktur.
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
