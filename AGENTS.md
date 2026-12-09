<!--
Dosya Yolu: REPO_ROOT/AGENTS.md
Amac: TurkuazOffice icin BURAK DEV STANDARD v3.1.0 uygulama kontrati
Modul - Documentation Markdown
Version: 3.1.0
Aciklama: Teknolojiye uyarlanmis, merkez standarda commit pinli agent kurallari
Bagimli Oldugu Katman: Documentation
-->

# TurkuazOffice - Project Agent Contract

**Standart:** BURAK DEV STANDARD v3.1.0 (active).
**Commit:** `4de0db5ab25a59c06e841958aae1ecb136bb2577`.
**Kaynak:** https://github.com/TurkuazSoft/DevStandards/tree/4de0db5ab25a59c06e841958aae1ecb136bb2577
**Profil:** `platforms/rust.md`, Rust Office.
**Kapsam ve roadmap:** Yerel README, docs, CONTRIBUTING, issue/PR ve mevcut test kontratlari.

## Zorunlu proje davranisi

- Once repo/branch, yerel proje dokumani, acik PR/issue ve CI'yi incele. "Devam et" son dogrulanmis asamadir.
- Calisan davranis, kullanici degisiklikleri ve hassas veriyi koru. Kapsam disi refactor, onaysiz live migration veya release yapma.
- Controller request/response; Service is kurallari; Repository/Model storage; Tool/Adapter dis servis; View arayuz; Language lokalizasyon. Native framework yapi/isimlendirmesini bozma.
- Format izin veriyorsa teknik dosya ustverisi: Dosya Yolu, Amac, Modul - FileType, Version, Aciklama, Bagimli Oldugu Katman. JSON/binary dosyaya yorum ekleme. Bilinmeyen yol REPO_ROOT/goreli-yol.
- BURAK-SCOPE-001: GOAL, CANONICAL_ENTRYPOINT, DELIVERABLE, ACCEPTANCE, IN_SCOPE, NON_GOALS, BLOCKERS ve REPO_BRANCH kayitlariyla kapsam kilidini koru; alternatif akis acma.
- BURAK-FLOW-001: Iliskili isleri anlamli paketlerde tamamla; risk odakli test uygula. CI PENDING iken bagimsiz guvenli isleri surdur; zorunlu teslim kapilarini atlama.
- Markdown teknik ustverisini HTML yorumunda ve REPO_ROOT/goreli-yol ile tut. Runtime path icin portable-paths, dokumanlar icin documentation-lifecycle ve Windows dagitiminda installer-distribution standartlarini uygula.
- Magic string, inline secrets, gizli token ve uydurma test sonucuna izin yok.
- Build, unit, contract, integration, UI, smoke testlerini degisiklik turune gore ayri raporla. Test artifacti bir release degildir.
- Guvenilmeyen fork PR kodu ozel self-hosted runner'da calistirilmaz. Baska repoya otomatik degisiklik yapilmaz.
- Private merkez repo dis katilimci tarafindan okunamayabilir; bu yerel temel kurallar bagimsiz uygulansin.

## Proje odagi

Office file integrity, documents/spreadsheets/renderers and edition contracts; Cargo and UI smoke separate.

Main merge, tag, production release ve deploy icin acik kullanici onayi gerekir.

Gelecekteki merkezi standart degisiklikleri yalniz kontrollu ayri PR ile alinir.
