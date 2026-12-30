<!--
📄 Dosya Yolu: REPO_ROOT/docs/07-quality/clipboard-styled-fragment-test-matrix.md
📌 Amac: Clipboard styled-fragment canonical mutation acceptance senaryolarini tanimlar
📌 Modul - FileType: Docs - Markdown
Version: 0.2.1
Aciklama: Styled paste, cut, style preservation, undo ve sinir hata senaryolarini listeler

Bagimli Oldugu Katman: Documentation
-->

# Clipboard Styled Fragment Test Matrix

| ID | Senaryo | Beklenen |
|---|---|---|
| STYLED-01 | Ayni paragrafta styled fragment replace | Range disindaki prefix ve suffix text/stilleri korunur |
| STYLED-02 | Birden fazla farkli stilli fragment run | Her non-empty run kendi CharacterStyle degeriyle canonical belgeye girer |
| STYLED-03 | Secili tum paragrafi empty fragment ile cut | Paragraf bosalir ve tek editable bos TextRun kalir |
| STYLED-04 | Styled paste sonrasi undo | Tek undo ile command oncesi snapshot geri gelir |
| STYLED-05 | Collapsed range + empty fragment | EmptyCommand ile reddedilir |
| STYLED-06 | Cross-paragraph styled replace | Acik CrossParagraphFragmentReplaceNotSupported hatasi verir |
| STYLED-07 | Read-only file session mutation | Desktop Service ensure_writable guard islemi reddeder |
| STYLED-08 | IPC payload | DTO text + CharacterStyle disinda canonical olmayan state tasimaz |

## M1 kabul siniri

Bu matrix atomic canonical mutation dilimini kapsar. OS clipboard event, sanitizer, internal MIME ve external application interoperability matrix'i Clipboard Minimum entegrasyon diliminde ayrica kapatilacaktir.


## Desktop runtime acceptance

| Senaryo | Beklenen |
|---|---|
| Turkuaz -> Turkuaz styled copy/paste | Internal MIME secilir, run stilleri korunur |
| Browser/Word basic rich HTML paste | Script/resource taglari atilir, B/I/U/font family/font size whitelist ile map edilir |
| Internal MIME bozuk schema | HTML varsa HTML, yoksa plain text fallback kullanilir |
| Rich representation yok | Plain text insertion style ile atomic replace edilir |
| Cut | Clipboard representationlari yazilir ve secim bos fragment ile tek undo adiminda silinir |
| Read-only belge | Cut/paste canonical mutation yapmaz |
| Paste/cut sonrasi selection | Caret eklenen fragment sonuna collapse olur |
| Canonical snapshot gerisinde kalan DOM | Copy/cut gorunen Unicode text'i plain text olarak yazar; eski run stilleri uydurulmaz |
| Cut clipboard yazma hatasi | Browser default cut engellenir; canonical delete uygulanmaz |
| Cut/paste kuyrugu | Draft once commit edilir; belge kimligi ve kaynak metin uyusmazsa mutation reddedilir |
| Image paste async okuma | Belge veya kaynak text degisirse image eski hedefe uygulanmaz |
| Acik sinir | IPC sirasinda yeni typing, remount ve gercek Windows clipboard kabul testleri; cross-paragraph selection ve full Word HTML/paragraph-style compatibility henuz tamamlanmadi |

| Cok satirli plain text paste | CRLF/CR -> LF; bos ve son satir dahil canonical paragraflar, mevcut prefix/suffix korunur |
| Multiline native batch | Tek revision, tek undo/redo; Unicode scalar split offsetleri sagdan sola uygulanir |
| Multiline limit / stale revision | 1024 paragraph siniri ve revision guard; basarisiz batch belgeyi degistirmez |
| Multiline caret | Son eklenen paragrafta suffix oncesi, kullanici focus'u degistirmediyse |
| Cok satirli HTML / internal MIME | Block sinirlari, bos paragraflar, br ve internal LF native multiline batch'e aktarilir; character style korunur |
| HTML wrapper ve indentation | Nested block wrapper ek trailing newline uretmez; bloklar arasi markup whitespace atilir |
| HTML style override | Inline font-weight normal/400, font-style normal ve text-decoration none inherited stilleri kapatabilir |
| Rich paragraph limit | 1024 paragraph, run ve text limitleri asilirsa sonraki representation'a fallback edilir |
| Acik | Paragraph alignment, list/table structure, soft line break farki ve Word-specific CSS; gercek Windows kabul testi |
| Cross-paragraph copy | Ayni page parent icinde DOM range sirasi ve Unicode scalar offset ile ilk/son secim, bos ara paragraflar, internal MIME ve HTML br korunur |
| Cross-paragraph live draft | Herhangi bir paragraph canonical text ile uyusmazsa tum gorunen secim plain text olur; stale rich runs kullanilmaz |
| Cross-paragraph event scope | Document copy capture yalniz Writer range icin; diger form kontrollerine mudahale etmez |
| Cross-paragraph cut/delete | Clipboard write basariliysa cut; canonical text ve revision guard ile tek native DeleteRange, prefix/suffix ve tek undo korunur |
| Cross-paragraph non-text block | Native DeleteRange aradaki image/table bloklarini sessizce silmez; islem reddedilir |
| Cross-paragraph stale draft | Dirty DOM veya degisen revision ile silme uygulanmaz; browser default cut/delete engellenir |
| Ctrl+A / Meta+A | Aktif Writer page'deki tum render edilmis paragraph ID sirasi canonical read model ile eslesirse yalniz metin secilir; diger UI ve form alanlari korunur |
| Ctrl+A context | IME, AltGr, preview, recovery ve pending split kapsaminda Writer action calismaz |
| Cross-paragraph paste | Text/rich runs canonical DeleteRange + styled insert + paragraph split batch'inde tek revision ve undo ile uygulanir; secim disi suffix ve stiller korunur |
| Cross-paragraph ordinary insertText | Ilk karakter atomik range replace ile uygulanir; ayni aktif editor'de bekleyen normal text FIFO gruplar halinde revision guard ile eklenir |
| Cross-paragraph typing failure | Basarili native onaydan once buffer entry silinmez; basarisiz text shell uzerinde kopyalanabilir sekilde gosterilir, disk recovery degildir |
| Cross-paragraph native beforeinput | Enter ve diger desteklenmeyen cancelable editler engellenir; paste/cut/delete native komut kullanir |
| Shift+Left/Right | Ayni render edilmis sayfada anchor sabit kalir; focus paragraph sinirini gecerek genisler/daralir, cross-range icinde grapheme bazli hareket eder |
| Shift+Left/Right sinirlari | Bos paragraph desteklenir; aradaki non-text block gecilmez; normal tek paragraph hareketi browser'a birakilir |
| Shift+Up/Down | Ayni render edilmis sayfada focus caret rect ve hedef line hit-test ile anchor sabit kalir; tek paragraph icindeki native hareket korunur |
| Dikey secim sinirlari | Non-text block gecilmez; hit-test grapheme sinirina snap edilir; bos hedef paragraph offset 0 fallback |
| Ctrl+Shift+Left/Right | Paragraph sinirinda yeni range; cross-range icinde Unicode word segmentation ile kelime baslangicina veya paragraph kenarina hareket; anchor korunur |
| Ctrl+Shift sinirlari | Tek paragraph icindeki kelime secimi browser'a birakilir; paragraph ayraci ayri adimdir; AltGr/Meta ve Ctrl+Shift+Up/Down ele alinmaz |
| Dikey secim X koordinati | Uzun-kisa-uzun satirda page-relative X korunur; yatay scroll hesaba katilir; anchor/focus degisimi veya yatay secim yeni koordinat baslatir |
| Acik | Degisken satir yuksekligi, native tek-paragraph hareketiyle tam X surekliligi, RTL visual navigation, image replacement, noncancelable IME, pending range typing sirasinda Enter/delete/clipboard/focus degisimi ve gercek WebView2 kabul testi henuz tamamlanmadi |

| Asiri derin veya cok node'lu HTML | HTML representation reddedilir, plain text varsa fallback edilir |
| Font family icinde HTML entity/metacharacter | Copy HTML serializer CSS ve HTML baglaminda escape eder |

## Otomatik frontend regression

- Vitest 5.0.1 ile ClipboardService headless unit testleri.
- Browser DOM gerektirmeden ClipboardTool/ClipboardDomTool ve WriterSessionService sinirlari mock edilir.
- CI frontend-quality job'u build sonrasinda `npm test` calistirir.

| Image-only PNG/JPEG/WebP paste | Browser default paste consume edilir, binary payload InsertImageData ile active paragraph sonrasina eklenir |
| Unsupported/gecersiz clipboard payload | Event consume edilir; raw contenteditable default paste calismaz |
