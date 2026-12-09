<!--
Dosya Yolu: REPO_ROOT/docs/04-operations/release-distribution.md
Amac: Platform dagitim ve signing sinirlarini tanimlar
Modul - Markdown
Version: 0.2.1
Aciklama: Native Rust TurkuazInstaller preview ve kanit sinirlari
Bagimli Oldugu Katman: Documentation
-->

# Release ve Distribution

## Desktop hedefleri

M1 boyunca:

- Windows installer.
- Windows portable evaluation build opsiyonel.
- Linux AppImage.
- Linux deb.

RPM/Flatpak/Snap sonraki distribution ihtiyacina gore acilir.

## Signing

Public stable release oncesi platform signing zorunludur. Unsigned development build stable release etiketi alamaz.

## Updater

Auto-updater default olarak signed manifest ve integrity check kullanmadan etkinlestirilmez. Update channel en az stable ve preview olarak ayrilabilir.

## Reproducibility

CI build metadata; git commit, platform, toolchain ve dependency lock bilgisini artefact metadata'ya yazar.

Windows native preview, `com.turkuazlabs.office` kimligini ve Desktop package
version degerini kullanir. CI uretilen `.tzpkg` v2 metadata ve payload EXE
SHA-256 degerini kaynak EXE ile karsilastirir. `BUILD_PROVENANCE.json` kaynak
ve installer SHA, kanal, run, mimari, cikti boyut/hash ve Git-tracked lock
durumunu kaydeder. SHA-256 dosyasi provenance hash'ini de icerir.
Bu kanit unsigned CI preview icindir; production signature, temiz kurulum,
upgrade/rollback veya GUI kabul kaniti degildir. Lock migration #72 ve
native release/migration kabul #74 acik kalir. Eski Velopack #71 ve CMS
preflight #75 deneyleri native Rust release kontrati yerine kullanilmaz.

## Rollback

Schema migration forward-only olsa bile application update rollback durumunda future-schema belge riski vardir. Stable release migration policy bu riski compatibility test ile kapatmadan destructive schema migration yapmaz.


## Native TKO file association

M1 Desktop Writer native .tko association'i bundle-time installer metadata ile kurulur.

- Windows: `npm run tauri:build:windows` -> raw EXE; Community Preview CI pinned Rust TurkuazInstaller ile `.tzpkg` ve native Setup.exe uretir. NSIS tarihsel M1 yoludur; Windows association/shortcut kabulunun yerine gecmez.
- Linux: npm run tauri:build:linux -> DEB + AppImage.
- MIME: application/x-turkuaz-office.
- DEB association metadata tasir.
- AppImage portable build association kaydini garanti etmez.

Association ile cold-start edilen process, path'i process argument olarak alir. StartupArgumentsTool ve StartupFileService yalniz existing canonical .tko path'i kabul eder.

Calisan uygulamaya ikinci file-open isteginin tek instance'a aktarimi bu M1 minimumunun disindadir.
