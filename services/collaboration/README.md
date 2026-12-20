<!--
Dosya Yolu: REPO_ROOT/services/collaboration/README.md
Amac: Ortak Sheet duzenleme yetkisi, hucre lease ve transport sinirini tanimlar
Modul - FileType: Docs - Markdown
Version: 0.13.4
Aciklama: P0.13.4a domain adayi ve M7 transport kabul kapilari
Bagimli Oldugu Katman: Documentation
-->

# Collaboration Service

Collaboration servisi presence, live cursor, operation stream, conflict resolution ve ortak duzenleme oturumlarini yonetecek. Document Model bu servise bagimli olmayacak; servis document operation kontratini tuketecek.

## P0.13.4a - Sheet hucre duzenleme otoritesi

Durum: Kod/test adayi, henuz Desktop/Web runtime entegrasyonu yok.
Karar: [ADR 0022](../../docs/06-adr/0022-sheet-cell-edit-leases.md).
Hedef PR: [#94](https://github.com/TurkuazLabs/TurkuazOffice/pull/94).

- [SheetCollaborationService](../../crates/turkuaz-office-sheet/src/services/sheet_collaboration_service.rs)
  tek canonical SheetService ornegini sahiplenir. Host tum cagrilari seri
  yurutur. Sadece hucre degeri icin lease kapsaminda mutasyona izin verilir.
- Kimlikler document + worksheet + cell koordinatiyla kapsamlanir. Secim
  salt okumadir; duzenlemeye giris lease gerektirir. Farkli hucreler ayni
  anda duzenlenebilir; cakisan tek hucre/range istegi butunuyle reddedilir.
- Varsayilan lease 30 saniye; host kendi monotonik zamanini kullanir,
  aktif edit icin onerilen heartbeat 10 saniyedir. Kopma/iptal/timeout
  kilidi serbest birakir. Eski grant ile commit veya renew kabul edilmez.
- Baslangic revision'i ve commit aninda hucre bazli raw canonical degerler
  kontrol edilir. Ilgisiz hucre revision ilerlemeleri commit'i engellemez.
  Gecersiz batch/veri hicbir hucreyi degistirmez. Basarili batch tek
  revision ve tek inverse history kaydi uretir; no-op revision arttirmaz.
- Basarili canonical bellek commit'i lease'i acar. Disk/network durable
  acknowledgment ve operation ledger henuz yoktur; bu adayi kalici
  kayit veya birden cok PC entegrasyonu olarak sunma.
- Kurulum, dosya formati, var olan single-user desktop akisi ve dosya
  kilidi (P0.13.3) degismez. Hucre basina .lock dosyasi yoktur.

## Kabul ve kalan kapilar

- Domain test komutu: `cargo test -p turkuaz-office-sheet --locked`.
  Hedef: [sheet_collaboration_tests.rs](../../crates/turkuaz-office-sheet/tests/sheet_collaboration_tests.rs).
- P0.13.4b: Sunucu-otoriteli durable operation ledger ve global belge kimligi,
  atomic persistence, retry/replay, authenticated session/document ACL,
  bounds/timeout, restart fencing ve recovery. Bos lease tek basina yetki degildir.
- P0.13.4c: Mevcut Sheet hucre/editor giris noktalarinda begin/renew/
  commit/cancel; range, clear, paste, format, undo/redo ve dis degisiklik
  akislarinda bypass olmamasi. Unicode IME, heartbeat loss, focus blur,
  kip degisikligi ve taslak recovery. Presence ve sahiplik gosterimi.
- P0.13.4d: Iki bagimsiz istemci/PC calisma, disk crash/restart, reconnect,
  stale/replayed commit ve ACL negatif testleri. Tek kullanicili belge
  ve mevcut file-lock regresyonu. Bu kapilar olmadan ortak mod aktif edilmez.

CI ve runtime kabul kaniti aday commit'e baglanir; domain testleri iki PC
runtime veya guvenli deployment kaniti degildir.
