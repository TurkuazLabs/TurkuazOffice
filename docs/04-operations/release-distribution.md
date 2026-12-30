<!--
Dosya Yolu: REPO_ROOT/docs/04-operations/release-distribution.md
Amac: Windows Linux ve gelecek platformlar icin build, signing, updater ve paket dagitim sinirlarini tanimlar
Modul - FileType: Docs - Markdown
Version: 0.2.10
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

## Writer native belge kabul kapisi

- Mevcut Linux DEB WebView smoke, Writer arayuzunde gercek klavye girdisi ve ribbon Save/New/Open islemleriyle TKO dosya gidis-donusunu dogrular.
- X11 dosya secicisine yalniz yeni ve Office ana penceresine ait transient dialog dogrulandiktan sonra girdi gonderilir. Belirsiz sahiplik test hatasidir; alternatif IPC veya dosya kayit yolu kullanilmaz.
- Test belgesi gecici izole profil altinda olusturulur; tam Unicode metin, ZIP girdileri, CRC, manifest kimligi/revizyonu, yeniden acilan arayuz metni ve degismeyen SHA256 denetlenir. Sentetik testler gercek GUI kabul kaniti degildir.
- GTK Save, izole HOME klasorune gider; AT-SPI, dogrulanmis Office PID ve Save File dialogu icinde gorunur Name etiketli alani bulur, focus ve dosya adini dogrular, yalniz etkin Save dugmesini calistirir. Open Location tam yolu kullanir. CI native dialog dili sabitlenir. X11 pencere sahipligi ve executable kimligi dogrulanir. Beklenmeyen bagli dialog onaylanmaz. Hata anindaki ekran goruntusu ve pencere agaci artifacta eklenir.
- Kayit ve tekrar acilis sonrasinda gorunen tum Writer paragraf metinleri TKO test icerigiyle birebir eslesmelidir; tekrar eden veya fazla paragraf kabul edilmez. Yeni belge bos ve onceki dosya yolundan ayrilmis olmalidir. DOM durum JSON kayitlari ve ekran goruntuleri basarisiz adimda da saklanir.
- Open dialogu yalniz yeni, gorunur, dogrulanmis Office PID'sine ait ve tam Open File baslikli pencere olarak kabul edilir. Transient owner yoksa PID ve baslik zorunludur; farkli owner ve birden fazla eslesme reddedilir. Dialog bulunamazsa pencere agaci, PID/owner ozellikleri ve ekran goruntusu saklanir.
- Kaydedilen test TKO ve ekran goruntuleri ayni CI artifactinda saklanir. Bu Linux testi Windows GUI, FUSE, Sheet kalicilik veya production onayi yerine gecmez.

## Signing

Public stable release oncesi platform signing zorunludur. Unsigned development build stable release etiketi alamaz.

## Updater

Auto-updater default olarak signed manifest ve integrity check kullanmadan etkinlestirilmez. Update channel en az stable ve preview olarak ayrilabilir.

## Reproducibility

CI build metadata; git commit, platform, toolchain ve dependency lock bilgisini artefact metadata'ya yazar.

Windows native preview, Desktop package.json surumunu ve
`com.turkuazlabs.office` kimligini kullanir. Mevcut Python envanter
dogrulayicisi .tzpkg v2 dosya/dizin envanteri, kaynak EXE boyut/SHA256,
Setup overlay hash, pinli installer kaynak SHA ve Git-tracked lockfile
butunlugunu denetler. Setup raporu ayni artifactta
`BUILD_PROVENANCE.json` olarak SHA256SUMS.txt ile birlikte sunulur.
Rapor aday checkout/PR SHA, CI run/attempt, mimari, paket boyut/hash,
installer v0.2.24 ve SBOM kapsamini kaydeder; runtime testi, imza,
lisans ve production onayi yerine gecmez. Ayri native kurulum ve
kaldirma kabul adimlari korunur. Velopack #71 ve CMS #75 deneyleri
mevcut native Rust paket kontrati yerine kullanilmaz.

## Rollback

Schema migration forward-only olsa bile application update rollback durumunda future-schema belge riski vardir. Stable release migration policy bu riski compatibility test ile kapatmadan destructive schema migration yapmaz.


## Native TKO file association

M1 Desktop Writer native .tko association'i Linux DEB bundle metadata
ile desteklenir. Windows native Installer paketi icin association
registration henuz kabul edilmemistir.

- Windows: npm run tauri:build:windows -> raw EXE; mevcut community-preview akisinda pinli TurkuazInstaller ile unsigned Setup uretilir. Bu pin tek EXE giris noktasi ve urun/kaldirma kisayolunu destekler; Writer/Sheet parametrik Start Menu ve TKO registry association #74 altinda bekler.
- Linux: npm run tauri:build:linux -> DEB + AppImage.
- MIME: application/x-turkuaz-office.
- DEB association metadata tasir.
- AppImage portable build association kaydini garanti etmez.

Association veya path-only cold-start process argumentini alir.
StartupArgumentsTool ve StartupFileService yalniz existing canonical .tko
path'i kabul eder. Acik --module hedefi yoksa bu dogrulanmis state Writer
launch hedefini secer; yoksa Home. Native UIA raw/installed EXE testi
path-only acilisi dogrular; Windows Shell association kaydi kaniti degildir.

Calisan uygulamaya ikinci file-open isteginin tek instance'a aktarimi bu M1 minimumunun disindadir.
