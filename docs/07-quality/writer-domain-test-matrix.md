<!--
Dosya Yolu: REPO_ROOT/docs/07-quality/writer-domain-test-matrix.md
Amac: Writer domain test kapsamini ve cikis bariyerini tanimlar
Modul - FileType: Docs - Markdown
Version: 0.2.0
Aciklama: Domain tree, command, selection, history ve TKO logical profile test matrix'ini tutar
Bagimli Oldugu Katman: Documentation
-->

# Writer Domain Test Matrix

## Belge olusturma

- Yeni belge tek Section ile baslar.
- Section en az bir Paragraph tasir.
- Paragraph en az bir TextRun ile baslar.
- Initial revision `0` olur.
- Schema version current Core schema ile aynidir.

## Text mutation

- InsertText caret konumuna text ekler.
- Offset UTF-8 byte degil Unicode scalar sayar.
- Empty insert typed hata verir.
- Same-run DeleteRange dogru araligi siler.
- Cross-run DeleteRange stil run sinirlarini tamamen gereksiz yere flatten etmez.
- Cross-run suffix, selection sonrasi bulunan run'lardan once kalir.
- Cross-paragraph DeleteRange iki paragraph kalanini birlestirir.
- Cross-section DeleteRange silent behavior yerine acik unsupported hata verir.

## Structural mutation

- SplitParagraph prefix/suffix text'i iki paragraph'a ayirir.
- Split sonrasi yeni paragraph stabil NodeId alir.
- Desktop Enter, bekleyen DOM metni ile split'i tek native batch ve tek history adiminda uygular.
- Split offset'i onceki run ID yerine batch sonrasi Unicode scalar konumuna cozulur.
- Gecersiz split offset'i belgeyi ve undo history'yi degistirmez.
- Frontend yeni focus tercihini korur ve tek IPC istegi gonderir.
- Split beklerken normal insertText ve tekrar Enter girdileri sirali native replay ile islenir.
- Native onayi alinmadan buffer entry silinmez; islenemeyen normal metin mevcut view'da kopyalanabilir olarak gosterilir.
- Unicode scalar caret, sonraki paragraf suffix'i ve kullanicinin baska focus tercihi korunur.
- Bekleyen Enter sirasinda Backspace/Delete sirali islenir; grapheme sinirlari Unicode scalar offset'e cevrilir, stil koruyan native range silme kullanilir.
- Paragraf sinirinda silme native adjacency kontrolu ile merge eder; desteklenmeyen blok gecisi hata olarak kalir.
- Split bekleyen editor'un flush/blur istegi eski DOM metnini tekrar commit etmez; flush mevcut split islemini bekler.
- Acik P0: Gercek Windows hizli typing/Enter/delete ve hata sonrasi remount kabul testi; IME, modifier ile silme, cut/paste, navigation ve crash-durable buffer kapsami henuz tamamlanmadi.
- MergeParagraph sadece adjacent paragraph icin kabul edilir.
- InsertTable rows/columns limitlerini Config'ten uygular.
- Her table cell canonical paragraph/run ile baslar.
- InsertImage asset reference'i domain block olarak ekler.

## Style

- SetCharacterStyle yalniz hedef run'i degistirir.
- SetParagraphStyle yalniz hedef paragraph'i degistirir.
- Style mutation revision ilerletir.

## Undo / redo

- Image insert asset registry ve ImageBlock'u ayni snapshot'ta undo/redo eder.
- Her successful command undo snapshot uretir.
- Split replay sirasinda ardarda hazir normal text girdileri tek native replace ve tek undo adiminda birlestirilir.
- Enter ve Backspace/Delete gruplama siniridir; IPC sirasinda gelen yeni girdiler ayri buffer entry olarak korunur.
- Basarisiz text batch hicbir entry'yi onaylamaz; tum bekleyen girdiler kurtarma icin kalir.
- Yeni command redo stack'i temizler.
- Undo exact onceki content state'ini geri getirir.
- Redo undo edilen state'i tekrar uygular.
- Revision undo/redo ile geriye gitmez; monotonik artar.
- Active editor onceki canonical metni tasiyorsa undo/redo snapshot'i ekranda uygulanir; daha yeni DOM draft'i ve IME korunur.
- History istegi belge kimligine baglanir; kuyrukta belge degisirse ya da read-only olursa native history calismaz.
- History baslamadan aktif draft commit'i siraya alinir; devam eden history serisinde ayni draft tekrar commit edilmez.
- Aktif editor canonical metinden farkli kalirsa history istegi veri kaybini onlemek icin uygulanmaz.
- Undo/redo sonrasi onceki selection Unicode scalar uzunluguna sinirlanir; kaldirilan split paragrafi icin onceki kalan paragrafin eski sonu kullanilir.
- Klavye history islemi sonrasi editor focus geri verilir; kullanici baska bir kontrole gectiyse focus zorlanmaz.
- Geri yonlu ayni paragraf selection anchor/focus sirasi DOM round-trip boyunca korunur.
- Normal insertText icin 180 ms canonical commit araligi korunur; 900 ms idle, kelime/noktalama siniri, navigation, blur, IME veya clipboard grup siniridir.
- Native history sadece tek plain InsertText batch ve ayni paragraph scope/typing token icin eski undo snapshot'i tekrar kullanir; her commit revision ilerletir.
- Styled insert, replace/delete, split ve undo/redo yeni history siniri olusturur; legacy callers optional group olmadan mevcut semantigi korur.
- Acik: Gercek Windows history/caret, klavye ve bekleyen history sirasinda yeni input kabul testi; cross-paragraph selection, tam history caret kaydi ve ileri Word benzeri gruplama henuz kapsam disi.
- History Config limitini asinca en eski snapshot drop edilir.

## TKO logical profile

- Binary image asset TKO round-trip canonical document equality ile korunur.
- Asset index missing binary entry reddedilir.
- Manifest document id content ile aynidir.
- Manifest revision content ile aynidir.
- Manifest schema content ile aynidir.
- Writer document kind zorunludur.
- Future schema reject edilir.
- Older schema migration calismadan restore edilmez; MigrationRequired verir.
- Bilinmeyen TKO format version reject edilir.
- Build -> restore canonical document equality saglar.

## CI bariyeri

`v0.2.0 Writer Domain` merge edilmeden once su komutlar basarili olmalidir:

```powershell
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
```

Windows ve Linux test matrix'i GitHub Actions ile calistirilir.

## Rich-text range regressionlari

- Partial run `ApplyCharacterStyle` plain texti degistirmeden run boundary olusturur.
- Ayni style'a donusen komsu run'lar compact edilir.
- `CharacterStylePatch` belirtilmeyen style alanlarini korur.
- Desktop minimal diff styled paragraph run bilgisini komple flatten etmez.
- Unicode scalar diff emoji fixture'i UTF-8/UTF-16 byte semantigine kaymaz.
