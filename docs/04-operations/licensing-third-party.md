# 📄 Dosya Yolu: E:/Projects/TurkuazOffice/docs/04-operations/licensing-third-party.md
# 📌 Amac: Turkuaz Office lisans karari ve ucuncu taraf dependency lisans surecini tanimlar
# 📌 Modul - FileType: Docs - Markdown
# Version: 0.2.0
# Aciklama: Public release oncesi yanlis lisans verme riskini onleyen gecici politika ve dependency notice surecidir

Bagimli Oldugu Katman: Documentation

# Licensing ve Third-Party

## Kaynak kod lisansi

TurkuazLabs 2026-12-28 tarihinde kendi proje kaynak kodlari icin MPL-2.0 secimini onayladi. Kokteki [LICENSE](../../LICENSE) resmi lisans metnidir; [LICENSING.md](../../LICENSING.md) kaynak kapsami, onceki hak bildirimi ve dis varlik sinirlarini belirler. Bagimlilik ve varlik lisanslari ayri korunur. Dagitim oncesi tam kaynak ve paket NOTICE kaniti gerekir.

## Dependency kabul kriteri

Yeni dependency eklenirken en az su bilgiler review edilir:

- Proje URL.
- License identifier.
- Runtime/build-only durumu.
- Copyleft etkisi.
- Native binary dagitim etkisi.
- Security maintenance durumu.

## Third-party notice

Dagitilan binary icindeki notice gerektiren dependency'ler `THIRD_PARTY_NOTICES.md` altinda tutulur. Liste CI ile otomatik uretilmeye uygun tasarlanir.
