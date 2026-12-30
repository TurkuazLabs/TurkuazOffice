<!--
Dosya Yolu: REPO_ROOT/docs/04-operations/file-locking-external-change.md
Amac: Ayni dosya icin coklu pencere, external change ve lock lifecycle
Modul - Documentation Markdown
Version: 0.13.3
Aciklama: P0.13.3 Windows hidden/delete-on-close lease ve native exit cleanup
Bagimli Oldugu Katman: Documentation
-->

# File Locking ve External Change

## Hedef

Kullanici verisini sessiz overwrite etmemek.

## Acilista

Desktop storage adapter kaynak dosya metadata fingerprint'i alir. Platform destekliyorsa advisory lock kullanilir; lock tek guvenlik mekanizmasi sayilmaz.

## Kaydetmeden once

Disk fingerprint acilis/son save fingerprint'i ile karsilastirilir. Degismisse normal overwrite yapilmaz.

## Kullanici secenekleri

- Reload external version.
- Save As.
- Compare.
- Force overwrite: sadece acik kullanici onayi ile.

## Coklu pencere

Ayni Turkuaz Office instance'i ayni canonical path'i iki editor tabinda writable acmamaya calisir. Ikinci gorunum read-only veya mevcut taba gecis sunar.

## Network filesystem

Lock semantics guvenilir olmayabilir. Fingerprint + revision kontrolu her durumda korunur.

## P0.13.3 lock lifecycle

- Windows: create-new, hidden attribute, exclusive handle, delete-on-close.
  Handle belge oturumuna aittir. Windows handle kapanisinda kendi dosyasini
  siler; normal kapanis ve proses sonlandirma ayri test edilir.
- Unix: noktayla baslayan sidecar, token ve dosya kimligi kontrolu, RAII ve
  kesin native Exit olayinda cleanup. Cancel/Save hata akisinda kilit korunur.
- Writer ve Sheet ortak FileLockTool kullanir. Farkli kaydetme basarisizsa
  yeni lease birakilir; kaynak lease korunur. Writer same-path save
  sahipligi tekrar kontrol eder.
- Recovery dosyalari lease degildir. Native exit cleanup recovery silmez.
- Eski surum veya bilinmeyen sahibe ait lock dosyasi otomatik silinmez.
  PID, dosya yasi veya timestamp tek basina kilit sahibinin olmadigini
  kanitlamaz. Unix zorla sonlandirma ve enerji kesintisi sonrasi stale lock
  otomatik reclaim bu asamada yoktur. Ag dosya sisteminde platform
  semantigi ayrica dogrulanmalidir.
- Windows sidecar mekanizmasi saglanamazsa korumasiz yazma fallback'i yoktur.
- Kabul: ikinci yazar engellenir; Windows'ta aktif hidden flag ve silme
  korumasi, explicit release, process kill; iki modulun normal exit cleanup;
  legacy/foreign lock korunur; TKO bytes degismez. CI ve native smoke
  sonuclari aday SHA ile ayri raporlanir.
