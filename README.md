# Cebimdeki Biyoloji (Rust sürümü)

Lise biyoloji (9, 10 ve 11. sınıf) bilgi yarışması. Virüs, Bakteri, Mantar ve Savunma Hücreleri insan vücudu haritasında yarışır: soruyu hızlı ve doğru bilen organlara yerleşir.

Oyunun [HTML sürümünden](https://github.com/biologist966/biyoloji2204) ayrı bir projedir; o sürüm olduğu gibi durur. Burada oyunun kodu baştan Rust ile yazıldı, tarayıcı kullanılmaz.

## İndir (0.4.1)

- Android telefon ve tablet: [CebimdekiBiyoloji.apk](https://github.com/biologist966/rustbiyoloji2204/raw/main/indir/CebimdekiBiyoloji.apk)
- Windows: [CebimdekiBiyoloji.exe](https://github.com/biologist966/rustbiyoloji2204/raw/main/indir/CebimdekiBiyoloji.exe)

## Bu sürümde olanlar

- **Arkadaşla oyna:** oda kurulur, öbür telefonlar 4 rakamlı kodla (ya da QR ile) katılır. Boş kalan grupları bilgisayar oynar.
- **Odaya katıl:** arkadaşın ya da öğretmenin odasına. HTML sürümüyle aynı sunucu ve aynı mesajlar kullanılır: iki sürüm aynı odada oynayabilir. Bağlantı koparsa aynı role dönülür.
- **Oda kur:** öğretmen ekranı; gruplar telefonlarından oynar, yalnızca öğretmenin işaretlediği sorular sorulur.
- **Birden fazla oda:** öğretmen aynı anda en çok 6 oda açar; her soru bütün odalarda aynı anda sorulur.
- **Öğretmen raporu ve duraklatma:** oyun sonunda grupların doğru ve yanlışları, zorlanılan konular; oyun sırasında bütün cihazları durdurma.
- **Hesabım:** kullanıcı adı ve şifreyle hesap (e-posta yok) ve bu cihazın rekorları. Hesaplar HTML sürümüyle ortaktır.
- **Güncelle:** yeni sürüm yayımlanınca ana ekranda düğme çıkar.
- **Ek Ayarlar:** kendi sorunu yazma, havuzdan soru çekme, Gemini ile soru yazdırma (anahtarı kullanıcı girer, yalnızca o cihazda saklanır).
- **Tek cihazda oyna:** 2-4 grup, diğerlerini bilgisayar oynar. Başlangıç, yerleşme ve yayılma evreleri.
- **Kişiye göre sorular:** tek başına oynarken zorlanılan konular arka planda daha sık sorulur (aşağıda). Öğretmen raporunun sonunda bakılması gereken kitap sayfaları yazar.
- **Seri modu:** bota karşı, ilk yenilgiye kadar.
- **Günün soruları:** her gün sınıf başına 20 soru; aynı sürümü kullanan herkese aynı sorular gelir. Havuz büyüdüğü için HTML sürümünün ve 0.4.1'in günün sorularından farklıdır.
- **Sorular:** 1450 soru (9. sınıf 450, 10. ve 11. sınıf 500'er), kitap sayfalarıyla (`varlik/sorular.json`). 900'ü HTML sürümünden gelir, 550'si (kimliği 401'den başlayanlar) 2026 MEB kitaplarından yazıldı. Sorular 6 temaya, temaların altında 14 konuya ayrılır (`ana_konu` alanı); her konuda en az 100 soru vardır ve sayı 50'nin katıdır.
- **Ayarlar:** sınıf, tema ve konu, zorluk, süre, savunma, mutasyonlar, 2D ya da 3D vücut.
- **3D vücut:** sürükleyerek çevrilen gerçek anatomi modeli; organ seçilirken parçalarına ayrılır, kemikler ve damarlar gizlenebilir. Çizemeyen cihazda oyun 2D sürer.
- **Hafif görünüm:** eski cihazlarda kendiliğinden açılır; "Ses" kartından değiştirilir.
- Yanlışlarım, müzik ve ses efektleri. İnternet yalnızca odalar, hesap, Gemini ve yeni sürüm denetimi için gerekir.

## Kişiye göre sorular nasıl seçilir?

Oyun, her konunun son 10 cevabına bakar:

```
ağırlık = (yanlış + 1) / (cevap + 2)
```

Hiç sorulmamış konunun ağırlığı 0,5'tir. Yanlış arttıkça 1'e, doğru arttıkça 0'a yaklaşır ama 0 olmaz: iyi bilinen konular da seyrek olarak sorulur. Uygun sorular arasından biri, konusunun ağırlığıyla orantılı bir olasılıkla seçilir. Süresi dolan soru yanlış sayılır.

Yalnızca "Tek cihazda oyna" ve "Seri modu"nda kullanılır; odada herkese aynı soru sorulduğu için sorular rastgele seçilir. Odalarda ve Günün soruları'nda verilen cevaplar da konu sonuçlarına yazılır. Sonuçlar yalnızca cihazda durur, oyunda gösterilmez; "Rekorları sıfırla" bunları da siler.

Bilgisayar benzetimi (60 sanal oyuncu, art arda 10 oyun; konuların beşte birinde %30, öbürlerinde %80 doğru): `cargo test kisisel_sorular -- --nocapture`

## Android

Tek APK, Android 5.0 (2014) ve sonrasındaki bütün telefon ve tabletler içindir: 32 ve 64 bit ARM ile Intel işlemciler, 16 KB bellek sayfalı yeni telefonlar, dik ve yatay ekran, çentik. İnternet izni odalar ve Gemini içindir. HTML sürümünün uygulamasıyla aynı telefonda birlikte durabilir.

Derlemek için Android SDK (platform 36), NDK r28 ya da yenisi, JDK 17+ ve rustup gerekir:

```
export ANDROID_HOME=...  ANDROID_NDK_HOME=...
android/derle.sh
```

APK `android/app/build/outputs/apk/release/` içinde oluşur. İmzalamak için `CB_ANAHTAR_DOSYASI`, `CB_ANAHTAR_SIFRESI` ve `CB_ANAHTAR_ADI` ortam değişkenleri verilir. Anahtar depoya konmaz. Yeni sürümün eskisinin üstüne kurulabilmesi için hep aynı anahtar kullanılır ve `Cargo.toml` içindeki sürüm artırılır.

## Yeni sürüm çıkarmak

GitHub'da **Actions → Sürüm oluştur → Run workflow**. "Deneme" seçilirse ön sürüm çıkar, indirme sitesi değişmez. "Site" seçilirse herkes yeni sürümü indirir; bunun için numara sitedekinden büyük olmalı ve imza anahtarı depo ayarlarına (Settings → Secrets and variables → Actions) `CB_ANAHTAR_BASE64`, `CB_ANAHTAR_SIFRESI` ve `CB_ANAHTAR_ADI` adlarıyla eklenmiş olmalı.

## Bilgisayarda çalıştırmak

1. [rustup.rs](https://rustup.rs) adresinden Rust'ı kurun.
2. Proje klasöründe:

```
cargo run --release      oyunu açar
cargo test               kuralları ve soruları denetler
cargo build --release    target/release/cebimdeki-biyoloji(.exe) dosyasını üretir
```

Linux'ta derlemek için ayrıca `libasound2-dev` gerekir. Linux'tan Windows `.exe` üretmek için:

```
rustup target add x86_64-pc-windows-gnu      (ve mingw-w64 paketi)
cargo build --release --target x86_64-pc-windows-gnu
```

`.exe` tek dosyadır; sorular, çizimler ve yazı tipleri içindedir. İmzasız olduğu için Windows ilk açılışta uyarabilir: **Ek bilgi → Yine de çalıştır**.

## Klavye

1-4 cevaplar, Enter devam eder, Esc menüyü açar.

## Klasörler

| Dosya | İçindekiler |
| --- | --- |
| `src/oyun.rs` | Oyunun kuralları (ekrandan bağımsız) ve testleri |
| `src/ag.rs` | Oyun sunucusuna bağlantı (HTML sürümünün sunucusu) |
| `src/oda.rs` | Odadaki cihazların mesajları |
| `src/lobi.rs` | Oda kurma ve katılma ekranları |
| `src/coklu.rs` | Öğretmenin birden fazla odası |
| `src/ogrenme.rs` | Kişiye göre soru: konu sonuçları, ağırlık kuralı, sayfa önerisi |
| `src/rapor.rs` | Öğretmen raporu |
| `src/hesap.rs` | Hesabım ekranı |
| `src/guncel.rs` | Yeni sürüm denetimi |
| `src/sorularim.rs`, `src/gemini.rs` | Soru ekleme, havuzdan çekme, Gemini ile yazdırma |
| `src/beden.rs` | Roller, 12 bölge, komşuluklar, mutasyonlar |
| `src/sorular.rs` | Soru havuzu, Günün soruları |
| `src/masa.rs` | Oyun ekranı: harita, efektler, soru kartı |
| `src/uc.rs`, `src/sekil.rs` | 3D vücut: çizim, şekiller, dokunulan organ |
| `src/uygulama.rs` | Menüler ve öbür ekranlar |
| `src/arac.rs`, `src/cizim.rs` | Düğmeler, renkler, vektör çizimler |
| `src/ses.rs` | Müzik ve efektler (kodla üretilir) |
| `src/kayit.rs` | Ayar ve rekorların saklanması |
| `src/telefon.rs` | Android'e özgü işler: çentik, geri hareketi, titreşim, yazma penceresi |
| `android/` | Android projesi ve derleme betiği |
| `varlik/` | Sorular, vücut çizimi, yazı tipleri, simge |
| `araclar/vucut_ciz.py` | 2D vücuttaki organları çizip `varlik/vucut.json` içine yazar (yalnızca çizimi değiştirirken gerekir) |

Soruları değiştirmek için `varlik/sorular.json` dosyasını düzenleyip yeniden derleyin. İlk seçenek doğru cevaptır; oyun sırayı karıştırır.

## Lisanslar

Yazı tipleri: Patrick Hand (`varlik/PatrickHand-OFL.txt`) ve Roboto (`varlik/Roboto-OFL.txt`), ikisi de SIL Open Font License 1.1.

## Kaynaklar

3D vücut modeli: BodyParts3D, © The Database Center for Life Science, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) (dbarchive.biosciencedbc.jp/en/bodyparts3d). Sadeleştirilmiş hâli `android/app/src/main/assets/model3d.bin` dosyasındadır.
