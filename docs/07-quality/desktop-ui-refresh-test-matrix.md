<!--
Dosya Yolu: REPO_ROOT/docs/07-quality/desktop-ui-refresh-test-matrix.md
Amac: Desktop UI yenileme ve ortak hizli aksiyon kontrati
Modul - FileType: Documentation - Markdown
Version: 0.13.0
Aciklama: Mevcut suite akisinda onaylanan sol hizli islem paneli, menu davranisi ve kabul sinirlari
Bagimli Oldugu Katman: View -> Controller -> Language -> Config
-->

# Desktop UI Refresh Test Matrix

| Alan | Kontrol | Beklenen |
| --- | --- | --- |
| Default launch | Argumansiz desktop acilisi | Start Center acilir |
| Direct Writer | `--module writer` | Writer dogrudan acilir |
| Direct Sheet | `--module sheet` | Sheet dogrudan acilir |
| Safe fallback | bilinmeyen module | Start Center acilir |
| Start Center | Writer karti | Writer View'a gecer |
| Start Center | Sheet karti | Sheet View'a gecer |
| Navigation | Writer/Sheet Home butonu | Start Center'a doner |
| Product identity | Writer/Sheet ikonlari | Farkli renk ve farkli belge/grid sembolu |
| Writer menu | ust menu sirasi | Dosya, Duzenle, Gorunum, Ekle, Bicim, Tablo, Araclar, Yardim |
| Writer layout | genis ekran | Sayfalar + belge + Ozellikler |
| Writer properties | B/I/U ve alignment | Mevcut Controller komutlarina delegasyon |
| Writer responsive | dar ekran | sag ve sonra sol panel gizlenir; belge kullanilabilir kalir |
| Sheet menu | ust menu sirasi | Dosya, Giris, Ekle, Bicim, Veri, Formuller, Gorunum, Yardim |
| Sheet identity | uygulama accent | Writer mavisinden ayri yesil tema |
| Sheet regression | formula/grid/sidebar | mevcut cell/formula/query/chart akislari calisir |
| CI | Frontend quality | build + unit tests PASS |
| CI | Rust quality | verifier + check + wasm + fmt + clippy PASS |
| CI | Workspace tests | Windows + Ubuntu PASS |
| Preview | Community Preview | Windows TurkuazInstaller + Linux DEB/AppImage PASS |

## P0.13 - Hizli islemler ve menu regresyonu

| Kabul | Kanit / beklenen |
| --- | --- |
| Ortak panel | Writer ve Sheet tek sutun, sol tarafta; existing Controller komutlari ve TR/EN label |
| Writer baski | Onizleme ve yazdir farkli callback; PDF export mevcut servise delege |
| Sheet baski | Desteklenmeyen onizleme/yazdir/PDF disabled, aciklama mevcut |
| Sheet dosya aksiyonu | Odakli temiz hucrede save/open; degismis draft'ta kilit, canonical cell overwrite yok |
| Popup | Tek acik menu; komut, dis pointer, Escape; IME ve odak korunur |
| Frontend | Yerel TypeScript/Vite build PASS; 41 dosya, 378 test PASS |
| Native platform | Yeni commit exact-head CI ve GUI/kurulum kaniti beklenir; yerel Chromium smoke NOT RUN |
| Tema | Mevcut light/dark renk tokenlari; dedicated Turkuaz ve tam thema preference/auto kabul kapisi halen acik |
