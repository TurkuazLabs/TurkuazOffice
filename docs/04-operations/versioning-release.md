<!--
Dosya Yolu: REPO_ROOT/docs/04-operations/versioning-release.md
Amac: SemVer ve platform release akisini tanimlar
Modul - Markdown
Version: 0.2.1
Aciklama: Desktop umbrella release, Web milestone ve metadata kalite kapisi
Bagimli Oldugu Katman: Documentation
-->

# Versioning ve Release

## Surum modeli

Platform umbrella version `Turkuaz Office x.y.z` olur. Alt bilesenler kendi teknik surumunu tasiyabilir ancak public release matrisi tek yerde tutulur.

## Otoritatif surum ve gorunurluk

- Desktop release authority: root Cargo.toml [workspace.package].version.
- Desktop Rust crate workspace version miras alir. Desktop package.json,
  Tauri root version ve config/project.yml project.version ayni deger olmalidir.
  Mevcut verify-project.sh bu alanlari Python 3.11+ ile ayri kontrol eder;
  uyumsuzluk CI hatasidir, otomatik surum artisi yapmaz.
- Desktop Start Center suite brand, package.json metadata degerini gosterir.
  Bu kaynak kontrati gercek Windows/Linux GUI smoke yerine gecmez.
- Web package.json kendi M3 milestone surumudur; WEB_APP_VERSION buradan
  okunur. Web ABI, document schema ve feature-dilimi etiketleri Desktop
  release version ile zorla eslenmez.
- Installer artifact version Desktop metadata ile eslenmelidir. Native
  paket kaniti PR #81 kapsaminda ayri incelenir.
- Teknik dosya header version ve milestone etiketleri production release
  kaniti degildir. Release/tag icin ayri kullanici onayi gerekir.

## Degisim tipi

Patch = bug.

Minor = modul veya geriye uyumlu yeni yetenek.

Major = mimari/public contract kirilmasi.

## Release gates

- format check,
- clippy,
- unit/integration test,
- docs check,
- supported platform smoke test,
- artifact checksum,
- changelog.

## Branch

Foundation icin trunk/main modeli yeterlidir. Release tag imzalama daha sonra operasyon milestone'unda acilir.
