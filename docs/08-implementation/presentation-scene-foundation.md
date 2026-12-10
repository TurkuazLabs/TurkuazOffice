<!--
Dosya Yolu: REPO_ROOT/docs/08-implementation/presentation-scene-foundation.md
Amac: M6 Presentation ilk platform bagimsiz scene modelini kaydeder
Modul - FileType: Documentation - Markdown
Version: 0.2.0
Aciklama: Stable identity, revision, geometry ve text budget kabul kontrati
Bagimli Oldugu Katman: Documentation -> Model -> Service
-->

# M6 - Presentation scene foundation

Durum: Ilk scene foundation 3cef9ab054c87da21db9e451b8f8222a50ab32b6
icin workspace, preview ve reachability CI PASS. Element editing adayi
icin yeni CI bekleniyor. ADR 0022 ortak entegrasyon taslagi PR #85'tedir.

GOAL: Test edilebilir, OS bagimsiz slide scene domain API.
Kanonik giris: turkuaz-office-presentation public crate API. UI,
installer veya dosya association bu asamada eklenmez.

- Slide ve text element ID'leri belge yerel, monotonic, tekrar kullanilmaz.
- Geometry 1/1000 point unsigned integer; rectangle slide icinde kalir.
- Revision precondition ve checked geometry; gecersiz islem atomic no-op.
- Kaynak limitleri: 1000 slide, slide basina 1000 element,
  element basina 64 KiB UTF-8, toplam text 16 MiB.
- Slide reorder, remove, text append ve replace. No-op revision korunur.
- Element rectangle degisikligi (move/resize), back-to-front stacking
  sirasi ve element silme. Stable ID, text ve diger elementler korunur.
- Yanlis slide/element, stale revision, invalid geometry/index atomik
  reddedilir. Silinen elementin text budget'i geri kazanilir; ID tekrar
  kullanilmaz. Bes yeni public API regression testi.
- Yeni harici dependency yok. Workspace package version v0.3.1 korunur.

ACCEPTANCE: cargo fmt/check/clippy, cargo test -p
turkuaz-office-presentation, full workspace CI. Testler public API
uzerinden. Gercek test sonucu exact SHA ile CI'da kaydedilir.

BLOCKERS: Serialization, undo/redo, asset modeli, renderer, native UI,
PPTX/ODP ve installer yok. ID'ler process icindeki modelde stabil;
kalici roundtrip henuz dogrulanmadi. PDF ve Writer kaynaklari degismez.
