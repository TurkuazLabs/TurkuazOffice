<!--
Dosya Yolu: REPO_ROOT/services/collaboration/README.md
Amac: Ortak Sheet duzenleme yetkisi, hucre lease ve transport sinirini tanimlar
Modul - FileType: Docs - Markdown
Version: 0.13.4
Aciklama: P0.13.4b2a host otoritesi adayi ve M7 transport kabul kapilari
Bagimli Oldugu Katman: Documentation
-->

# Collaboration Service

Collaboration servisi presence, live cursor, operation stream, conflict resolution ve ortak duzenleme oturumlarini yonetecek. Document Model bu servise bagimli olmayacak; servis document operation kontratini tuketecek.

## P0.13.4a - Sheet hucre duzenleme otoritesi

Durum: P0.13.4a CI PASS (0a639859); P0.13.4b1 Windows/Linux Rust testleri PASS (005a9cd3); fmt duzeltmesi ve P0.13.4b2a host adayi.
Henuz Desktop/Web runtime entegrasyonu yok.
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
- P0.13.4a bellek commit'i lease'i acar; P0.13.4b1 host otoritesi
  ayni canonical commit icin asagidaki write-ahead sinirini kullanir.
- Kurulum, dosya formati, var olan single-user desktop akisi ve dosya
  kilidi (P0.13.3) degismez. Hucre basina .lock dosyasi yoktur.

## P0.13.4b1 - Kalici operation ledger adayi

- [DurableSheetCollaborationService](../../crates/turkuaz-office-sheet/src/services/sheet_durable_collaboration_service.rs)
  tek ortak belgeyi sahiplenir; host tarafindan verilmis ayni acik read/write
  journal file handle'i uzerinde exclusive OS lock kullanir. Bu dosya
  kullanicinin .tko klasorunde degil, host'un ozel kalici storage alaninda
  provision edilmelidir. Hucre basina disk kilit dosyasi yoktur.
- Ilk frame shared ID + dogrulanmis TKO snapshot; sonraki bounded frame'ler
  operation ID, principal, worksheet, edit delta, sira ve revision tasir.
  Her frame mevcut TKO ZIP/YAML codec'i ve uzunluk siniri ile korunur
  (kaza sonucu bozulma kontrolu; hostile storage icin imza degildir).
- Canonical validation'dan sonra frame sync_all basarisi gelmeden
  bellek/history/lease degismez ve ACK donulmez. Kayip ACK veya restart
  sonrasi ayni yetkili principal + operation ID + tam ayni edit eski
  receipt'i doner; degisik payload veya yabanci principal reddedilir.
  No-op da kalici receipt alir; revision degismez.
- Recovery ilk snapshot ve tum delta'lari canonical revision zinciriyle
  dogrular; yeni session kimligi gerektirir. Yarim veya bozuk frame
  fail-closed: otomatik truncation/repair yok. Sync/yazma belirsizliginde
  otorite poisoned; yeniden acma ve kontrol gerekir.
- Pilot limitleri 64 MiB journal, 4096 operation ve mevcut batch/TKO limitleri.
  Kapasite asildiginda yeni yazma reddedilir, eski kayitlar korunur.
  Compaction ve backup/restore proseduru henuz yoktur.
- Host global shared/operation ID'lerini cakismaya dayanikli uretecek,
  gercek kimlik dogrulama ve belge ACL kararini uygulayacak, revoke aninda
  session'lari disconnect edecektir. Domain'e verilen read/write yetkisi
  bir kimlik dogrulama mekanizmasi degildir.
- OS file lock/sync, yerel guvenilir dosya sistemi ile sinirlidir.
  Host directory durability, fiziksel power-loss ve SMB/NFS semantics
  kaniti yoktur. Journal provisioning ve tek otoritenin dosya
  degistirilmesine karsi korunmasi host'a aittir.

## P0.13.4b2a - Guvenilir host otoritesi adayi

- [SheetCollaborationHostService](../../crates/turkuaz-office-sheet/src/services/sheet_collaboration_host_service.rs)
  birden fazla durable belgeyi shared ID ile yonlendirir. Trusted admin
  provision eder; istemci dosya yolu acamaz. Ayni shared ID tekrar kayit
  edilemez. Ayni TKO document ID'li farkli shared ID'ler izoledir.
- Host baglantiyi yalnizca daha once dogrulanmis stable principal'a
  baglar. Client istekleri principal, ACL, session ID veya zaman gondermez;
  adapter kendi baglantisindan opaque process-ici handle'i saglar.
  Bu handle wire credential degildir. Host kendi monotonik saatiyle lease
  suresini yonetir. Her belge icin varsayilan ACL deny ve tum operasyonlarda
  guncel read/write kontrolu uygulanir.
- Yetki degisimi (promote/demote/revoke) o principal'in hedef belgede
  tum acik session'larini sonlandirir, lease'lerini salar. Diger belgeler
  ve kullanicilar etkilenmez. Regrant sonra yeni open gerekir. Client
  disconnect tum bagli belge session'larini kapatir.
- Restart'ta onceki process-ici baglanti/session/lease handle'i kullanilmaz;
  journal replay ve yeni auth + ACL + open gerekir. ACL pilotta bellekte;
  trusted administrator her restart'ta dogru durable policy'yi yuklemelidir.
- Host icin pilot limitleri 64 belge, 256 baglanti ve belge basina 256 grant.
  Bu sinirlar bellek ve yetki kaydi admission siniridir; network rate limit
  veya host disk/memory quota olarak degerlendirilmez.
- Test: [sheet_collaboration_host_tests.rs](../../crates/turkuaz-office-sheet/tests/sheet_collaboration_host_tests.rs).
  Bu dilimde gercek network authentication, persistence of ACL/registry,
  TLS, wire session epoch, compaction ve backup/restore yoktur.

## Kabul ve kalan kapilar

- Domain test komutu: `cargo test -p turkuaz-office-sheet --locked`.
  Hedef: [sheet_collaboration_tests.rs](../../crates/turkuaz-office-sheet/tests/sheet_collaboration_tests.rs).
- P0.13.4b1: Kalici journal, retry/replay, session/lease fencing adayi.
  Test komutu: `cargo test -p turkuaz-office-sheet --locked`.
- P0.13.4b2a: Process-ici host registration, session routing, ACL ve
  monotonik clock adayi. P0.13.4b2 sonrasi: durable global ID registry,
  credential verification, persistent ACL, compaction, repair/backup,
  transport ve wire restart namespace. Bos lease tek basina yetki degildir.
- P0.13.4c: Mevcut Sheet hucre/editor giris noktalarinda begin/renew/
  commit/cancel; range, clear, paste, format, undo/redo ve dis degisiklik
  akislarinda bypass olmamasi. Unicode IME, heartbeat loss, focus blur,
  kip degisikligi ve taslak recovery. Presence ve sahiplik gosterimi.
- P0.13.4d: Iki bagimsiz istemci/PC calisma, disk crash/restart, reconnect,
  stale/replayed commit ve ACL negatif testleri. Tek kullanicili belge
  ve mevcut file-lock regresyonu. Bu kapilar olmadan ortak mod aktif edilmez.

CI ve runtime kabul kaniti aday commit'e baglanir; domain testleri iki PC
runtime veya guvenli deployment kaniti degildir.
