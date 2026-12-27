<!--
Dosya Yolu: REPO_ROOT/AGENTS.md
Amac: TurkuazOffice icin BURAK DEV STANDARD v3.0.0 uygulama kontrati
Modul - Documentation Markdown
Version: 3.0.0
Aciklama: Teknolojiye uyarlanmis, merkez standarda commit pinli agent kurallari
Bagimli Oldugu Katman: Documentation
-->

# TurkuazOffice - Project Agent Contract

**Standart:** BURAK DEV STANDARD v3.0.0 (active).
**Commit:** `72f6f642128fa29ec9a68b18881e9aa225739c9d`.
**Kaynak:** https://github.com/TurkuazSoft/DevStandards/tree/72f6f642128fa29ec9a68b18881e9aa225739c9d
**Profil:** `platforms/rust.md`, Rust Office.
**Kapsam ve roadmap:** Yerel README, docs, CONTRIBUTING, issue/PR ve mevcut test kontratlari.

## Zorunlu proje davranisi

- Once repo/branch, yerel proje dokumani, acik PR/issue ve CI'yi incele. "Devam et" son dogrulanmis asamadir.
- Calisan davranis, kullanici degisiklikleri ve hassas veriyi koru. Kapsam disi refactor, onaysiz live migration veya release yapma.
- Controller request/response; Service is kurallari; Repository/Model storage; Tool/Adapter dis servis; View arayuz; Language lokalizasyon. Native framework yapi/isimlendirmesini bozma.
- Format izin veriyorsa teknik dosya ustverisi: Dosya Yolu, Amac, Modul - FileType, Version, Aciklama, Bagimli Oldugu Katman. JSON/binary dosyaya yorum ekleme. Bilinmeyen yol REPO_ROOT/goreli-yol.
- Magic string, inline secrets, gizli token ve uydurma test sonucuna izin yok.
- Build, unit, contract, integration, UI, smoke testlerini degisiklik turune gore ayri raporla. Test artifacti bir release degildir.
- Guvenilmeyen fork PR kodu ozel self-hosted runner'da calistirilmaz. Baska repoya otomatik degisiklik yapilmaz.
- Private merkez repo dis katilimci tarafindan okunamayabilir; bu yerel temel kurallar bagimsiz uygulansin.

## Proje odagi

Office file integrity, documents/spreadsheets/renderers and edition contracts; Cargo and UI smoke separate.

Gelecekteki merkezi standart degisiklikleri yalniz kontrollu ayri PR ile alinir.

## Kaynak lisansi

- Proje sahibi tarafindan onaylanan MPL-2.0 kaynak kapsami `LICENSE` ve `LICENSING.md` dosyalarinda tanimlidir. Yeni/degisen kapsamdaki kaynaklarda uygun SPDX bildirimi kullan; mevcut ucuncu taraf ve onceki lisans haklarini koru. Private/Pro, marka, veri veya dis materyali otomatik yeniden lisanslama. Dagitimda exact kaynak, lisans/NOTICE ve paket kanitini dogrula.
