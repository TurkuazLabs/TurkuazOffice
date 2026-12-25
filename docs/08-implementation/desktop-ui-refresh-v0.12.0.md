<!--
Dosya Yolu: REPO_ROOT/docs/08-implementation/desktop-ui-refresh-v0.12.0.md
Amac: Desktop UI yenileme ve ortak hizli aksiyon kontrati
Modul - FileType: Documentation - Markdown
Version: 0.13.0
Aciklama: Mevcut suite akisinda onaylanan sol hizli islem paneli, menu davranisi ve kabul sinirlari
Bagimli Oldugu Katman: View -> Controller -> Language -> Config
-->

# Desktop UI Refresh v0.12.0

Bu dilim Turkuaz Office masaustu deneyimini tek bir urun ailesi olarak yeniden duzenler. Degisiklik urun mantigini veya canonical document modelini degistirmez; ana hedef Start Center, Writer ve Sheet yuzeylerinin daha tutarli, daha ayirt edilebilir ve daha verimli hale gelmesidir.

## Baslangic Merkezi

Normal uygulama acilisi artik Writer'a dogrudan dusmez. Native launch hedefi varsayilan olarak `home` olur ve SolidJS composition root modern Start Center'i render eder.

Start Center:

- Writer ve Sheet icin gercek uygulama gecis kartlari sunar.
- Sunum ve PDF icin urun ailesi kartlarini gelecekteki modul olarak gosterir.
- Son Belgeler ve Sablonlar alanlarini urun tanitim dilinde sunar.
- `--module writer` ve `--module sheet` dogrudan baslatma kontratini korur.

## Uygulama kimligi

Writer ve Sheet ayni Turkuaz Office ailesinde kalir fakat ayni ikonu kullanmaz.

- Writer: mavi belge/page simgesi.
- Sheet: yesil spreadsheet/grid simgesi.
- Sunum: turuncu sunum simgesi.
- PDF: kirmizi belge simgesi.
- Start Center ve suite markasi: turkuaz ortak marka simgesi.

Ikonlar dependency-free inline SVG View olarak tutulur. Uygulama fonksiyonlari ikon dosyalarina baglanmaz.

## Writer

Writer ust menu sirasi klasik kelime islemci modeline cekilir:

`Dosya -> Duzenle -> Gorunum -> Ekle -> Bicim -> Tablo -> Araclar -> Yardim`

Mevcut calisan command toolbar korunur. Belge alani uc parcali hale gelir:

`Sayfalar -> Belge Canvas -> Ozellikler`

Sol panel aktif sayfa onizlemesini, sag panel font/paragraf ve belge bilgilerini sunar. Sag paneldeki B/I/U ve paragraph alignment butonlari mevcut WriterController komutlarini kullanir; View canonical state mutasyonu yapmaz.

## Sheet

Sheet menu sirasi spreadsheet kullanim modeline gore duzenlenir:

`Dosya -> Giris -> Ekle -> Bicim -> Veri -> Formuller -> Gorunum -> Yardim`

Mevcut cell/formula/table/query/chart komutlari korunur. Writer mavisinden ayri olarak Sheet icin yesil accent uygulanir.

## Mimari guvence

Bu dilimde:

- canonical Writer/Sheet modele yeni alan eklenmez;
- file format/schema degismez;
- Controller ve Service icine UI styling mantigi eklenmez;
- View katmani hesaplama/formula semantigini tekrar etmez;
- mevcut direct module launch ve installer shortcut davranislari korunur;
- UI metinleri typed Language kontratinda tutulur.

## Sonraki dilim

v0.12.0 sonrasinda Start Center Son Belgeler alaninin gercek recent-file read-modeli ile beslenmesi, Start Center sablon kartlarinin dogrudan template command'ina baglanmasi ve Sheet native Open/Save yetenegi ayri urun dilimleri olarak ele alinmalidir.

## P0.13 - Ortak hizli islemler paneli (Community UAT)

- GOAL: Onaylanan tek sutunlu sol hizli islem tasarimini mevcut Writer/Sheet yuzeylerine uygulamak ve Sheet popup cakismalarini gidermek.
- CANONICAL_ENTRYPOINT: Mevcut Desktop Start Center, Writer ve Sheet; alternatif shell veya yeni dosya akisi yoktur.
- DELIVERABLE: `SuiteQuickActions` ve ortak exclusive menubar View kontrati. Solda 54px, tema tokenlarindan gelen renk ve boyutlar; ustte baglamsal bicimlendirme, sagda mevcut ozellikler. Normal menuler klavye erisimi icin korunur.
- ACCEPTANCE: Yeni/ac/kaydet/farkli kaydet, geri al/yinele/bul komutlari mevcut Controller'lara gider. Writer yazdirma, baski onizleme ve PDF disariya aktarma ayri mevcut komutlardir. Sheet'in bu uc komutu henuz uygulanmadigi icin yerellestirilmis aciklama ile disabled. Temiz odakli hucre dosya aksiyonunu engellemez; aktif degismis draft korunur. Bir anda tek popup, dis tiklama/Escape/secim ile kapanma, IME ve klavye odagi korunur.
- IN_SCOPE: Desktop View, Language, CSS tokenlari ve ilgili testler; NON_GOALS: Installer, format/schema, Rust renderer, yeni release, Sunum/PDF modullerinin hazir oldugu iddiasi.
- REPO_BRANCH: TurkuazLabs/TurkuazOffice / integration/community-beta / draft PR #94; main merge veya release yoktur.
- BLOCKERS: Sheet baski/PDF ve tam uc-tema ayarlari, gercek Windows/Linux native UI goruntu kabul testi sonraki kapilardir. Mevcut sistem-temali CSS sag paneldeki sabit acik rengi kaldirir; Turkuaz secilebilir tema tamamlandi iddiasi yoktur.

Yerel TypeScript/Vite build ve 41 test dosyasi, 378 test PASS. Native WebView ve Windows kurulum kaniti yeni commit CI sonucuna baglidir. Yerel Chromium binary bulunmadigindan gercek browser/layout smoke NOT RUN; jsdom regresyonu native GUI kaniti degildir.

## P0.13.1 - Office gorunum tercihi

- Mevcut Desktop app container, typed Language, theme preference Service ve yerel platform Tool kullanilir. Ayri UI uygulamasi veya belge formati degisikligi yoktur.
- Pinned DevStandards v3.6.0 (`95f9ea8361a83fe71d93b470db725437115c9476`) tema token rolleri ve tema resolution fixture'i kullanilir. Kullanici onayli Turkuaz konsepti icin urune ozel koyu turkuaz chrome + acik belge yuzeyi ayristirilir; Light/Dark kendi paletleridir.
- Start Center ve Writer/Sheet titlebar'da gorunum ayari: Auto, Light, Dark, Turkuaz. Auto yerel saat (varsayilan 07:00-19:00), kullanici araligi/gece yarisi veya sistem tercihi; sistem kullanilamazsa saat fallback. Tercih dogrulanarak yerel saklanir, gorunum reset diger ayarlari etkilemez.
- Writer menu ARIA shortcut kontrati ve Sheet New shortcut geri korunur; gercek handler olmayan Sheet Open/Save icin ARIA kisayolu iddiasi yoktur.
- Yerel build ve 44 test dosyasi / 408 test PASS. Linux DEB native smoke'a uc tema, quick-action rail, tek popup ve ekran goruntuleri eklendi; yeni aday exact-head CI/Windows kurulum kaniti beklenir. Yerel GUI NOT RUN.
- P0.13'teki tema acigi kod ve unit test duzeyinde tamamlandi. Sheet baski/onizleme/PDF ayri yetenek kapisi olarak acik; production release yoktur.

## P0.13.2 - Sheet baski onizleme ve sistem print

- GOAL: Sheet sol hizli islem panelinde Preview, Print ve PDF yazici akislarini calisan canonical hucre verisine baglamak.
- CANONICAL_ENTRYPOINT: Mevcut SheetShell, SheetController, SheetSessionService, SheetSessionRepository ve ortak PrintTool. Bagimsiz belge/renderer modeli veya Rust IPC semasi degisikligi yoktur.
- DELIVERABLE: SheetPrintLayoutService -> read-only SheetPrintSnapshot -> SheetPrintPreview; mevcut getCellFormat/getEvaluatedCell komutlari, kullanici landscape/portrait secimi, sinirli satir/sutun sayfalama. Dolu worksheet dikdortgeni veya cok hucreli secim, bos worksheet A1. Formul hata kodlari TR/EN metne donusturulur. Dirty draft ve stale revision guard; print stale snapshot'i reddeder.
- ACCEPTANCE: Sol panel ve Dosya menu komutlari, Ctrl+P/Ctrl+Shift+P; modal fokus/Escape, open/close race korumasi; fiziksel A4 page rule, beyaz sayfa, sayfa numarasi; canonical hucre degerlerinin ve temel formatlarin korunmasi.
- IN_SCOPE: Desktop frontend, native Sheet WebView smoke ve test dokumani. 12,000 dikdortgen slotu, en fazla 2,000 dolu hucre / 80 sayfa / 320 scalar hucre metni; daha buyuk istekte typed limit error. Batch 16 IPC read, cancellation generation. Unicode wrapping ve orientation testleri.
- NON_GOALS: Dogrudan PDF export (PDF yazicisi sistem dialogunda varsa kullanilir), grafik/conditional color ve filter/sort gorunum aktarimi, custom paper/margin, printer discovery/spool garantisi. Print/PDF sonrasi kaynak belge degismez; format/schema veya paket dagitim yolu degismez.
- BLOCKERS: Yeni exact-head CI, native GUI ve gercek yazici/PDF cikti kabul testi. CI smoke fiziksel print komutu gondermez. Yerel build PASS; 45 test dosyasi, 424 test PASS; Python syntax PASS. Onceki tema adayi 173da47'de uc CI workflow PASS.
- REPO_BRANCH: TurkuazLabs/TurkuazOffice / integration/community-beta / draft PR #94. Main merge, tag, production release veya deploy yoktur.

## P0.13.1 tema paleti revizyonu (25 Aralık 2026)

- Yalnız semantik açık/koyu tema renkleri DevStandards v3.6.1 adayı `2afad1d1d34ce7cd88443aeee9f608d53dad33c0` ile güncellendi. Açık tema macOS, koyu tema Windows 11 esintili nötr tonlardır. Turkuaz tokenları, ürüne özel Turkuaz chrome, belge yazdırma/formatı, tema çözümleme ve saklama kontratı değişmedi.
- Web foundation mevcut sistem teması davranışını koruyarak aynı açık/koyu paletleri kullanır. Web tarafında yeni tercih yönetimi eklenmedi.
- Main merge, paket veya release yapılmaz. Native WebView ve Windows doğrulaması ayrı kapıdır.
