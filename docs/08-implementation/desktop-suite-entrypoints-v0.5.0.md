<!--
Dosya Yolu: REPO_ROOT/docs/08-implementation/desktop-suite-entrypoints-v0.5.0.md
Amac: Guncel Desktop suite giris ve modul oturumu kontratini kaydeder
Modul - FileType: Docs - Markdown
Version: 0.5.0
Aciklama: Tarihsel ayri-process/NSIS modelini ve guncel ortak pencere kabulunu ayirir
Bagimli Oldugu Katman: View | Tool | Controller | Config | Distribution
-->

# Desktop Suite Entrypoints v0.5.0

Dokuman revizyonu: 0.5.1; feature milestone degismedi.

## Guncel karar

PR #94 adayinda tek native Desktop motoru ve ortak pencere kullanilir.
Varsayilan giris Baslangic Merkezi (Home); Writer ve Sheet kartlari ayni
pencerede modul degistirir. Controller, Repository ve domain oturumlari
modul View yeniden mount edilse de korunur. Tek native close listener
iki modulun degisikliklerini kontrol eder; iptal islemi belgeyi korur.

Native Tool, `--module writer`, `--module sheet`, `--module home`
ve equals bicimini parse eder. Bilinmeyen hedef Home olur. Controller
typed launch hedefini frontend composition rootuna aktarir.
Release Windows binary `windows_subsystem = "windows"` kullanir.

## Tarihsel #33 ile uzlastirma

Eski #33 ayri process, NSIS hook ve default Writer modelini oneriyordu.
Bu model mevcut tek pencere ve TurkuazInstaller native Rust dagitim
karariyla uyusmaz. Eski Service/DTO/NSIS kodlari tekrar eklenmez;
kaynak dal korunur. Ayrilmis Writer/Sheet hedefleri, ortak motor,
Start Center ve konsolsuz Windows acilisi mevcut kodda korunur.

## Dagitim kabul kapisi (henuz tamamlanmadi)

Uretim Windows installer, mevcut TurkuazInstaller yolu uzerinden
Turkuaz Office (Home), Writer ve Sheet Start Menu kisayollarinin
dogru executable/argument ile olusturulmasini, .tko dosya
association ve cold-start davranisini, upgrade/rollback ve owned
uninstall sonrasi dogru kisayol/association temizligini dogrulamalidir.
Kisayollarin gercek Windows Shell uzerinden acilmasi ve kullanici
verisinin korunmasi ayri kabul testidir. Bunlar yerel unsigned
install-local-self testi veya --module launch testiyle tamamlanmis
sayilmaz. Yeni NSIS veya ikinci installer olusturulmaz.

## Kanit

- `apps/desktop/src-tauri/src/tools/desktop_launch_tool.rs`: launch
  hedefi unit testleri.
- `apps/desktop/src/main.tsx`: ortak oturum ve native close guard.
- `tools/test-windows-preview-install.ps1`: unsigned yerel kurulum
  ve native pencere; Start Menu/association kabulunun yerine gecmez.
- [PR #94](https://github.com/TurkuazLabs/TurkuazOffice/pull/94) ve
  [735184d native kabul](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/50118855697):
  Windows raw/installed Writer, Windows Sheet launch ve Linux
  DEB Writer/Sheet/AppImage kabul adimlari PASS. Main merge veya
  production release onayi degildir.

Ileride Presentation ve PDF mevcut suite kalibina entegre edilir.
