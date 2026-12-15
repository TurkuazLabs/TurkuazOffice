<!--
Dosya Yolu: REPO_ROOT/docs/06-adr/0022-parallel-module-development.md
Amac: Monorepo icindeki paralel modul dallari ve entegrasyon sorumlulugunu tanimlar
Modul - FileType: Architecture - Markdown
Version: 0.2.0
Aciklama: Mevcut adaylari korur; bagimsiz gelistirme, ortak kontrat ve kabul kapilarini sabitler
Bagimli Oldugu Katman: Documentation -> CI -> Core
-->

# ADR 0022 - Parallel module development

Durum: Onerilen; kullanici paralel gelistirme yonunu onayladi. Bu PR
mevcut workspace-ci icine odakli Rust modul kontrolu ekler. Runtime
ve mevcut tam CI kapilari degismez.

## GOAL

Tek monorepo, tek canonical Core, ayri modul gelistirme hatlari.
ADR-0001 ve ADR-0021 korunur. Branch ayrimi kaynak/CI ayriminin
tamamlandigi anlamina gelmez.

## Dogrulanmis baslangic noktalari

| Dal | Baslangic SHA | Sorumluluk |
| --- | --- | --- |
| main | 69dd28ed841b67225fbb238fe459a51b4fe5db64 | Onayli suite |
| develop | 69dd28ed841b67225fbb238fe459a51b4fe5db64 | Ortak entegrasyon |
| modules/writer | 665857059b00acc531337f8acda41da413d67a91 | Writer, PR #70/#73 zinciri |
| modules/sheet | edbb9c43b26fedc2eb1a0a1200692ab3fd8fac78 | Sheet, PR #83/#84 zinciri |
| modules/presentation | 69dd28ed841b67225fbb238fe459a51b4fe5db64 | Yeni slide motoru |
| modules/pdf | 69dd28ed841b67225fbb238fe459a51b4fe5db64 | Yeni PDF uygulamasi |
| modules/core | 69dd28ed841b67225fbb238fe459a51b4fe5db64 | Ortak altyapi |

Git ref prefix cakismasi nedeniyle develop/writer yerine modules/writer
ve ayni namespace kullanilir. Yukaridaki SHA'lar tarihsel baslangic
kayitlaridir; aktif HEAD her is paketinde uzaktan tekrar okunur.

## Kaynak sorumlulugu

- Writer: mevcut crates/turkuaz-office-writer; Writer'a ait desktop
  view/controller/service/tool/repository. DOCX ve Writer PDF export
  adapterleri mevcut format-adapters icinde korunur.
- Sheet: mevcut crates/turkuaz-office-sheet ve Sheet'a ait desktop
  katmanlari. TKO ortak paket kontrati Core ile koordineli gelisir.
- Presentation: onerilen crates/turkuaz-office-presentation; ilk
  uygulama slide scene modeli, stable ID, revision ve typed mutation.
  Crate ancak test edilen gercek public API ile workspace'e eklenir.
- PDF: onerilen crates/turkuaz-office-pdf; PDF okuma/render/duzenleme
  siniri. Mevcut Writer PDF export, ayri PDF editor veya parser DEGILDIR.
  Ilk kabul read-only, bounded input ve safe renderer adapteridir.
- Core: mevcut core, format-adapters'in paylasilan kontratlari, web
  bridge, desktop composition, Cargo workspace/lock, tema, locale,
  installer ve CI. Paylasilan dosyaya dokunan modul PR'i Core review
  gerektirir. Ortak dosyalar kopyalanmaz.
- Yeni runtime capability hazir olmadan Start Center karti, dosya
  association veya installer secenegi aktif edilmez.

## Gelistirme ve entegrasyon

1. Bir is paketi yalniz atanmis module branch'inde (veya ondan acilan
   kisa omurlu feature branch'inde) gelistirilir.
2. Mevcut PR #70/#73, #83/#84 ve ortak #79-#82 zincirleri korunur.
   Ayni commit'ler alternatif PR ile iki kez merge edilmez. Eski PR
   tabanlari degistirilmeden once diff/ancestry ve status checks kontrol
   edilir; merge/close karari kullanici onayina tabidir.
3. Modul -> develop PR'i ortak degisiklikleri, Cargo.lock ve native IPC
   kayitlarini semantik olarak cozer. Entegrasyon sonrasi develop -> modul
   senkronizasyonu kontrollu merge ile yapilir; force push yoktur.
4. develop -> main yalniz kullanici onayi ve son aday SHA icin tam CI,
   native runtime, kurulum, veri butunlugu ve guvenlik kapisi ile.
5. Module ve suite surumleri ilk etapta workspace v0.3.1 metadata
   kaynagini korur. Ayri urun versiyonu ve kurulum bilesenleri ayri
   kontrat/ADR gerektirir; simdilik version fork veya release yoktur.

## CI ve ACCEPTANCE

Mevcut workspace-ci, community-preview, code-reachability-audit
required gate'leri kaldirilmaz. Mevcut workflow'lar PR bazinda
calisir; modules/* push tek basina yeni CI sozlesmesi degildir.

Ilk odakli gate: workspace-ci Module Rust quality isi, modules/*
PR'larinda tam eslesmeli branch-to-crate secimi, cargo fmt/check/clippy/test
ve en az bir kesfedilen test kontrolu. Yalniz Linux hizli domain kanitidir;
Windows, frontend ve tam workspace/paketleme mevcut islerde kalir.
Ilk dogrulama modules/core PR'indadir. Diger dallar bu CI degisikligini
entegrasyonla aldiktan sonra ayni kapiya girer. Ilgili frontend odakli
secimi sonraki pakettir. Yeni
crate'in test sayisi sifirsa FAIL/NOT RUN; yok olan crate PASS degildir.
Paylasilan kontrat, lockfile, IPC veya installer degisirse tam workspace
ve gercek platform matrix gerekir. Son aday SHA icin required gate
her zaman korunur. Yeni workflow eklenirken action SHA pinleri,
least privilege ve hosted runner uygulanir. Mevcut mutable action
referanslarinin migration'i ayri kontrollu pakettir.

## Ilk kabul kapilari

- Writer: PR #70/#73 exact SHA CI kaniti, tek-undo Replace All,
  read-only ve revision guard. Gercek native UI kabulunde acik eksikler
  yeniden kaydedilir.
- Sheet: PR #84 exact SHA CI kaniti; P1.11 reddedilen taslak,
  retry, stale operation ve native install/uninstall henuz NOT RUN.
- Presentation: model ve mutation, invalid dimension/ID/overflow
  rejection; kayipsiz roundtrip; sonraki asama gercek renderer, PPTX.
- PDF: yerel input byte/page/decompression budget, bozuk/encrypted
  dosya typed hata, renderer sandbox ve lisans incelemesi.
  JavaScript, embedded file, external action, network ve macro default
  kapali; redaction/imza destegi kanitsiz vaat edilmez.
- Core: ortak tema ve locale; gercek installer component manifest,
  clean install/uninstall, data retention ve cross-module regression.

## BLOCKERS

Kaynak ayrimi tamamlanmadi. Ilk Rust modul CI isi eklendi; exact SHA
sonucu bekleniyor. Diger modul dallarina henuz entegre edilmedi. Writer/Sheet
adaylarinin ortak version verifier/Cargo/desktop sinirlari develop
entegrasyonunda uzlastirilmalidir. PDF ve Presentation dependency
secimi, lisans ve guvenlik incelemesi aciktir.
DevStandards merkezi v3.3.0 (941348f74838b1af09500431caea36504aaf8d23)
okundu; proje AGENTS mevcut v3.0.0 pin'ini korur. #79 uzerinden
standart adoption ayri degisikliktir.
