<!--
Dosya Yolu: REPO_ROOT/docs/06-adr/0022-sheet-cell-edit-leases.md
Amac: Ortak Sheet hucre duzenleme sahipligi kararini kaydeder
Modul - FileType: Docs - Markdown
Version: 0.13.4
Aciklama: Pessimistic lease ve optimistic revision precondition birlikte kullanilir
Bagimli Oldugu Katman: Documentation
-->

# ADR 0022 - Sheet cell edit leases

Durum: P0.13.4a CI PASS; P0.13.4b1 kalici journal adayi, host/transport bekliyor.
Tarih: 2026-12-21. Owner: TurkuazLabs. PR: [#94](https://github.com/TurkuazLabs/TurkuazOffice/pull/94).

## Karar ve gerekce

Ayni canonical belge/worksheet/hucre icin ilk gecerli edit lease'i
kazanan kullanici tek yazardir. Digerleri secim/okuma ve baska hucrelerde
duzenleme yapabilir. Enter/Tab/commit veya Esc/cancel sonrasinda kilit
kaldirilir. Agda kopma durumunda lease sure asimina ugrar; eski sahibin
gec gelen commit'i kabul edilmez. Son yazanin otomatik kazanmasi ve
sessiz veri kaybi yerine typed conflict ve tekrar okuma tercih edilir.
Butun belgeye kilit koymak ortak duzenleme icin cok genis; hucre basina
disk sidecar dosyasi da birincil ortak koordinasyon mekanizmasi degildir.

P0.13.4a, mevcut Rust Sheet motorunun tek bir otorite tarafindan
sahiplenildigi process-ici domain dilimidir. Dokunulan kisim M7 ortak
duzenleme temelidir; M7 platform teslimati erkenden tamamlandi sayilmaz.
Kanonik UI giris noktasi degismeyecek; yeni alternatif menu/CLI yok.

## Kapsam ve kabul (BURAK-SCOPE-001)

- GOAL: Ilk duzenleyen aktif hucreyi korur, diger hucrelerde paralel edit.
- CANONICAL_ENTRYPOINT: Var olan Sheet editoru; transport entegrasyonu bekliyor.
- DELIVERABLE: Baslangic, lease heartbeat, commit/cancel, disconnect ve
  timeout sahibi; canonical atomik tek/batch hucre mutasyonu ve domain testleri.
- ACCEPTANCE: Ayni hucreye eszamanli iki istekte tam bir kazanan; farkli
  hucrelerin ayni baslangic revision'undan birlesmesi; stale grant/revision,
  yabanci sahip, timeout, range overlap ve invalid batch reddi; korunmus
  veri, tek batch revision/inverse, no-op, kapasite ve kimlik izolasyonu.
- IN_SCOPE: Mevcut Sheet Service, history, config, collaboration docs/test
  ve P0.13.3 CI fmt duzeltmesi.
- NON_GOALS: Yeni executable/server deploy, file format/schema degisikligi,
  CRDT/OT, paylasimli dosyada dogrudan coklu disk yazari, production release.
- BLOCKERS: Durable ack/operation ledger, global document identity, auth /
  ACL, restart fencing, transport ve edit UI entegrasyonu, iki istemci E2E.
- REPO_BRANCH: TurkuazLabs/TurkuazOffice, integration/community-beta,
  draft PR #94, main merge/release yok.

## Guven siniri

Lease sureleri guvenilir host monotonic time ile hesaplanir. Session ve
grant kimligi process-ici opaque handle; istemci kimligi/ACL veya
restart-sonrasi tekrar kullanilabilir wire token degildir. Host tek
otoriteyi seri cagirir, belge ACL kontrolu yapar, snapshot/commit
erisimini yetkilendirir. IDE/editor icin local offline path oldugu
gibi kalir; ayni ortak belgeye birden fazla otorite acilmasi yasaktir.
Document revision ve hucre raw baseline kontrolu canonical commit
oncesidir. P0.13.4b1 ayni belgeye ait host-owned append-only journal'da
sync-before-publish ve principal-bound operation retry ekler; bozuk tail
otomatik silinmez. Gercek network auth, wire restart/ABA fencing, global ID
registry, durable directory provisioning, compaction ve crash/repair
kanitlari bekler. Ortak mod bu kapilar tamamlanmadan kullaniciya acilmaz.

P0.13.4b2a guvenilir process-ici host siniri ekler. Shared ID ile belge
routing, default-deny ACL, authentication adapter'a bagli baglanti,
monotonik host saati ve yetki degisiminde principal-belge session fencing
uygulanir. Gercek authentication, ACL/registry persistence ve transport
henuz uygulanmaz. Opaque handle network token olarak cikartilamaz.
Trusted storage provisioning ve ACL reload production kabul kosuludur.

P0.13.4b2b trusted admin icin journal prefix backup, sync ve readback
ekler. Mevcut hedef overwrite edilemez. ACL/registry ve aktif lease yedege
dahil degildir; restore yalniz offline, canonical recovery ve guncel
trusted ACL ile yapilir. Schedule, atomic backup publish, directory
durability ve eski backup sonrasi kayip ACK reconciliation bekler.

Ayrintili kod/test ve sonraki entegrasyon kapilari:
[Collaboration Service](../../services/collaboration/README.md).
