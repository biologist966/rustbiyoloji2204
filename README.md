# Cebimdeki Biyoloji (Rust sürümü)

Lise biyoloji (9, 10 ve 11. sınıf) bilgi yarışması. Virüs, Bakteri, Mantar ve Savunma Hücreleri insan vücudu haritasında yarışır: soruyu hızlı ve doğru bilen organlara yerleşir.

Oyunun [HTML sürümünden](https://github.com/biologist966/biyoloji2204) ayrı bir projedir; o sürüm olduğu gibi durur. Burada oyunun kodu baştan Rust ile yazıldı, tarayıcı kullanılmaz.

## Bu sürümde olanlar

- **Tek cihazda oyna:** 2-4 grup, diğerlerini bilgisayar oynar. Başlangıç, yerleşme ve yayılma evreleri.
- **Seri modu:** bota karşı, ilk yenilgiye kadar.
- **Günün soruları:** her gün sınıf başına 20 soru. HTML sürümüyle aynı gün aynı sorular gelir.
- **Sorular:** HTML sürümündeki 900 soru (sınıf başına 300), kitap sayfalarıyla.
- **Ayarlar:** sınıf, tema ve konu, zorluk, süre, savunma, mutasyonlar.
- Rekorlar, Yanlışlarım, müzik ve ses efektleri. İnternet gerekmez.

## Henüz olmayanlar

HTML sürümünde olup burada olmayanlar: 3D vücut, internetten birlikte oynama (oda kurma, arkadaşla oyna, çoklu oda), öğrenci hesapları, öğretmen araçları (soru ekleme, yapay zekâ ile soru, rapor).

## Android

Tek APK, Android 5.0 (2014) ve sonrasındaki bütün telefon ve tabletler içindir: 32 ve 64 bit ARM ile Intel işlemciler, 16 KB bellek sayfalı yeni telefonlar, dik ve yatay ekran, çentik. İnternet izni istemez. HTML sürümünün uygulamasıyla aynı telefonda birlikte durabilir.

Derlemek için Android SDK (platform 36), NDK r28 ya da yenisi, JDK 17+ ve rustup gerekir:

```
export ANDROID_HOME=...  ANDROID_NDK_HOME=...
android/derle.sh
```

APK `android/app/build/outputs/apk/release/` içinde oluşur. İmzalamak için `CB_ANAHTAR_DOSYASI`, `CB_ANAHTAR_SIFRESI` ve `CB_ANAHTAR_ADI` ortam değişkenleri verilir. Anahtar depoya konmaz. Yeni sürümün eskisinin üstüne kurulabilmesi için hep aynı anahtar kullanılır ve `Cargo.toml` içindeki sürüm artırılır.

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
| `src/beden.rs` | Roller, 12 bölge, komşuluklar, mutasyonlar |
| `src/sorular.rs` | Soru havuzu, Günün soruları |
| `src/masa.rs` | Oyun ekranı: harita, efektler, soru kartı |
| `src/uygulama.rs` | Menüler ve öbür ekranlar |
| `src/arac.rs`, `src/cizim.rs` | Düğmeler, renkler, vektör çizimler |
| `src/ses.rs` | Müzik ve efektler (kodla üretilir) |
| `src/kayit.rs` | Ayar ve rekorların saklanması |
| `src/telefon.rs` | Android'e özgü işler: çentik, geri hareketi, titreşim |
| `android/` | Android projesi ve derleme betiği |
| `varlik/` | Sorular, vücut çizimi, yazı tipleri, simge |

Soruları değiştirmek için `varlik/sorular.json` dosyasını düzenleyip yeniden derleyin. İlk seçenek doğru cevaptır; oyun sırayı karıştırır.

## Lisanslar

Yazı tipleri: Patrick Hand (`varlik/PatrickHand-OFL.txt`) ve Liberation Sans, ikisi de SIL Open Font License 1.1.
