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

## P0.13.1 - Tema tercihi ve native gorunum

| Kabul | Beklenen / kanit |
| --- | --- |
| Manuel | Acik, Koyu ve Turkuaz ayri secilebilir; TR/EN label, anlik uygulama |
| Otomatik | Varsayilan 07:00-19:00; gece yarisi gecisleri, sistem tercihi ve unavailable fallback |
| Kalicilik | Yerel tercih saklanir; gecersiz veri guvenli default; reset yalniz gorunumu etkiler |
| Turkuaz | Onaylanan koyu turkuaz chrome, beyaz sayfa/grid; token tabanli, ayri koyu tema |
| Erisilebilirlik | Writer ve Sheet mevcut klavye kisayolu ARIA bildirimleri korunur |
| Frontend | TypeScript/Vite build PASS, 44 dosya ve 408 test PASS |
| Linux native smoke | Paket WebView icinde uc tema, 54 px sol panel, beyaz Turkuaz grid ve tek popup; uc ekran goruntusu ve menu kaniti |
| Windows / Linux exact-head | CI ve kurulum kabul kaniti bu aday icin beklenir; yerel native GUI NOT RUN |

P0.13 tema acigi bu dilimde uygulandi; Sheet baski/onizleme/PDF hala desteklenmez. Native acceptance isleri basarili sayilmaz, CI kaniti gerekir.

## P0.13.2 - Sheet baski ve sayfa yonu

| Kabul | Beklenen / kanit |
| --- | --- |
| Giris | Ortak sol Preview/Print/PDF ve Dosya menusu gercek Controller akisini kullanir; Ctrl+P / Ctrl+Shift+P |
| Kaynak | Aktif worksheet dolu dikdortgeni veya cok hucreli secim; bos worksheet A1 |
| Icerik | Canonical evaluated formula, hucre formati (bold/italic/underline/alignment/decimal), sayfa basliklari; raw formula veya sessiz veri kesimi yok |
| Sayfa | A4 yatay/dikey orientation degisince satir/sutun yeniden sayfalanir; white paper, baslik ve sayfa numarasi |
| Guven | Dirty taslak koruma, sinirli IPC, stale/cancel generation, document identity/revision/path/dirty korunur; buyuk veya uzun hucrede acik hata |
| PDF | Sistem PDF yazicisi opsiyoneldir; dogrudan PDF dosyasi export degildir |
| Frontend | Yerel TypeScript/Vite build PASS; 45 dosya ve 424 test PASS |
| Native | Paket WebView'da canonical 25.5/51 degerleri, dikey ve yatay preview, PDF printer preview ekran goruntuleri; native print/PDF dialog ve yazici cikisi henuz dogrulanmadi |
| Non-goals | Filtre/siralama, grafikler, kosullu renkler, sayfa margin editoru, native direct PDF; release/installer production onayi yok |

P0.13.1 exact-head 173da47'de uc CI workflow PASS. P0.13.2 native/CI kaniti yeni adaya baglidir; yerelde Python smoke syntax PASS, native GUI NOT RUN.
