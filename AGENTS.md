<!--
Dosya Yolu: REPO_ROOT/AGENTS.md
Amac: TurkuazOffice icin BURAK DEV STANDARD v3.6.0 uygulama kontrati
Modul - Documentation Markdown
Version: 3.6.0
Aciklama: Teknolojiye uyarlanmis, merkez standarda commit pinli agent kurallari
Bagimli Oldugu Katman: Documentation
-->

# TurkuazOffice - Project Agent Contract

**Standart:** BURAK DEV STANDARD v3.6.0 (bu PR adayi; main merge sonrasinda aktif).
**Commit:** `95f9ea8361a83fe71d93b470db725437115c9476`.
**Kaynak:** https://github.com/TurkuazSoft/DevStandards/tree/95f9ea8361a83fe71d93b470db725437115c9476
**Tema paleti adayi (kullanici onayi, yalniz palet):** `2afad1d1d34ce7cd88443aeee9f608d53dad33c0` (v3.6.1; merkezi ana dal merge edilmedi). Cozumleme ve diger standartlar v3.6.0 pininde kalir.
**Profil:** `platforms/rust.md` ve `platforms/typescript-javascript.md`; Tauri 2, SolidJS, Rust, Web/WASM.
**Kapsam ve roadmap:** Yerel README, docs, CONTRIBUTING, issue/PR ve mevcut test kontratlari.

## Zorunlu proje davranisi

- Once repo/branch, yerel proje dokumani, acik PR/issue ve CI'yi incele. "Devam et" son dogrulanmis asamadir.
- Calisan davranis, kullanici degisiklikleri ve hassas veriyi koru. Kapsam disi refactor, onaysiz live migration veya release yapma.
- Controller request/response; Service is kurallari; Repository/Model storage; Tool/Adapter dis servis; View arayuz; Language lokalizasyon. Native framework yapi/isimlendirmesini bozma.
- Format izin veriyorsa teknik dosya ustverisi: Dosya Yolu, Amac, Modul - FileType, Version, Aciklama, Bagimli Oldugu Katman. JSON/binary dosyaya yorum ekleme. Bilinmeyen yol REPO_ROOT/goreli-yol.
- BURAK-SCOPE-001: GOAL, CANONICAL_ENTRYPOINT, DELIVERABLE, ACCEPTANCE, IN_SCOPE, NON_GOALS, BLOCKERS ve REPO_BRANCH kayitlariyla kapsam kilidini koru; alternatif akis acma.
- BURAK-FLOW-001: Iliskili isleri anlamli paketlerde tamamla; risk odakli test uygula. CI PENDING iken bagimsiz guvenli isleri surdur; zorunlu teslim kapilarini atlama.
- Markdown teknik ustverisini HTML yorumunda ve REPO_ROOT/goreli-yol ile tut. Runtime path icin portable-paths, dokumanlar icin documentation-lifecycle ve Windows dagitiminda installer-distribution standartlarini uygula.
- BURAK-REPO-001: Her yazma oncesi dogrulanmis repo, branch, HEAD ve yetkiyi kontrol et; yazma sonrasinda uzak kaydi dogrula. Cakisma halinde eski HEAD uzerine yazma.
- BURAK-SEC-001: Belge girdileri, clipboard, format parserlari ve updater guven sinirlarini koru. Teslimde secret, dependency/advisory, license ve uygun statik analiz kaniti gerekir. Harici action ve reusable workflow'lari dogrulanmis tam SHA ile pinle; gecis kontrollu PR ile yapilir.
- Lockfile otoritesi Cargo workspace ve mevcut bagimsiz Desktop/Web npm paketleridir. Gercek cozumleyiciyle uretilmis lockfile ve frozen/locked CI kurulumu hedeflenir; lockfile uydurma veya dogrulanmamis kurulumu PASS sayma.
- BURAK-DOC-001: Dokuman, roadmap, changelog ve ADR'leri gercek kaynak ve CI kanitiyla tutarli tut; gizli veya gercek musteri verisini dokumante etme.
- BURAK-THEME-001 / BURAK-DESIGN-001: Uygulanabilir UI icin merkezi tema, token, erisilebilirlik ve kabul kontratlarini mevcut SolidJS yuzeyinde uygula; alternatif ana akis acma.
- BURAK-PLATFORM-001 / BURAK-INS-001: Rust ve TypeScript profillerini birlikte uygula; mevcut TurkuazInstaller dagitim yolunu koru. Paket, imza ve temiz kurulum/runtime kanitlari ayridir.
- BURAK-COMP-001: Kaniti aday SHA ile esle; sentetik test, derleme veya statik inceleme gercek GUI/kurulum/uyumluluk kaniti degildir.
- Agent orchestration, code annotations, logging/diagnostics ve error-code standartlarini mevcut katman, IPC ve hata kontratlarini bozmadan uygula.
- Magic string, inline secrets, gizli token ve uydurma test sonucuna izin yok.
- Build, unit, contract, integration, UI, smoke testlerini degisiklik turune gore ayri raporla. Test artifacti bir release degildir.
- Guvenilmeyen fork PR kodu ozel self-hosted runner'da calistirilmaz. Baska repoya otomatik degisiklik yapilmaz.
- Private merkez repo dis katilimci tarafindan okunamayabilir; bu yerel temel kurallar bagimsiz uygulansin.

## Proje odagi

Office file integrity, documents/spreadsheets/renderers and edition contracts; Cargo and UI smoke separate.

Main merge, tag, production release ve deploy icin acik kullanici onayi gerekir.

Gelecekteki merkezi standart degisiklikleri yalniz kontrollu ayri PR ile alinir.
