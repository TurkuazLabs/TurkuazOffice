<!--
Dosya Yolu: REPO_ROOT/docs/04-operations/release-distribution.md
Amac: Windows Linux ve gelecek platformlar icin build, signing, updater ve paket dagitim sinirlarini tanimlar
Modul - FileType: Docs - Markdown
Version: 0.2.2
Aciklama: Release artifactlarinin izlenebilir ve dogrulanabilir olmasini saglayan operasyon politikasi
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

## Linux preview ABI kabul kapisi

- Linux dagitim build'i Ubuntu 24.04 x64 runner'a sabitlenir; GLIBC 2.39 aday tabanidir.
- DEB ve AppImage icindeki ELF version-needs kayitlari ve AppImage runtime ELF'i denetlenir. Sayisal GLIBC gereksinimi 2.39'u asarsa veya desteklenmeyen GLIBC etiketi gorulurse CI basarisiz olur.
- Paket ve ELF SHA256 bilgileri envanter ve CI kimligiyle eslestirilir. ABI raporu, native GUI veya dagitim uyumlulugu onayi degildir.
- DEB native WebView smoke, AppImage gercek acilis ve farkli Linux dagitimlarinda kabul testleri ayri kanitlardir. GLIBC disindaki ABI, host kutuphaneleri, FUSE ve grafik ortam uyumlulugu ayrica dogrulanir.
- AppImage X11 smoke, orijinal artifacti APPIMAGE_EXTRACT_AND_RUN=1 ile baslatir; gorunur pencere, surec ve paket butunlugu dogrulanir. FUSE modu ve belge islemleri bu testin kapsami disindadir.
- Grafik host onkosullari ayrica dogrulanir. Debian 13 minimal ortaminda libGLESv2.so.2 eksikligi gozlenmistir; CI host libgles2 saglar. Bu, tum host bagimliliklarinin veya Debian desteginin onaylandigi anlamina gelmez.
- Sistem GLIBC'si degistirilmez veya alternatif GLIBC paketlenmez. Desteklenen dagitim listesi gercek runtime kaniti sonrasi kesinlestirilir.

## Signing

Public stable release oncesi platform signing zorunludur. Unsigned development build stable release etiketi alamaz.

## Updater

Auto-updater default olarak signed manifest ve integrity check kullanmadan etkinlestirilmez. Update channel en az stable ve preview olarak ayrilabilir.

## Reproducibility

CI build metadata; git commit, platform, toolchain ve dependency lock bilgisini artefact metadata'ya yazar.

## Rollback

Schema migration forward-only olsa bile application update rollback durumunda future-schema belge riski vardir. Stable release migration policy bu riski compatibility test ile kapatmadan destructive schema migration yapmaz.


## Native TKO file association

M1 Desktop Writer native .tko association'i bundle-time installer metadata ile kurulur.

- Windows: npm run tauri:build:windows -> raw EXE; mevcut community-preview akisinda pinli TurkuazInstaller ile unsigned Setup uretilir.
- Linux: npm run tauri:build:linux -> DEB + AppImage.
- MIME: application/x-turkuaz-office.
- DEB association metadata tasir.
- AppImage portable build association kaydini garanti etmez.

Association ile cold-start edilen process, path'i process argument olarak alir. StartupArgumentsTool ve StartupFileService yalniz existing canonical .tko path'i kabul eder.

Calisan uygulamaya ikinci file-open isteginin tek instance'a aktarimi bu M1 minimumunun disindadir.
