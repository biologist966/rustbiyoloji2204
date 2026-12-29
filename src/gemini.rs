//! Gemini'ye soru yazdırma. Anahtarı kullanıcı girer; yalnızca bu cihazda durur ve yalnızca Google'a gider.
//! Sorular iki adımda hazırlanır: önce yazdırılır, sonra cevabı söylenmeden yeniden çözdürülüp denetlenir.

use crate::ag::istemci;
use crate::sorular::{Koken, Soru, Zorluk, havuz, kucuk, tema_unite_bul};
use rand::seq::SliceRandom;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const ADRES: &str = "https://generativelanguage.googleapis.com/v1beta";
const YEDEK_MODEL: &str = "gemini-flash-latest";

/// Soruların bağlandığı organ kümeleri ve içerdikleri konular.
pub const KUMELER: [(&str, &str); 13] = [
    ("hucre", "hücre, hücre bölünmesi, kalıtım, DNA, sinir sistemi, homeostazi"),
    ("kas", "destek ve hareket, kas, iskelet, bağışıklık"),
    ("agiz", "ağızda sindirim, dişler, tükürük"),
    ("besin", "besinler, enzimler, fotosentez, solunum ve enerji, ATP"),
    ("akciger", "solunum sistemi, gaz değişimi"),
    ("kan", "kan, dolaşım sistemi, kalp, damarlar"),
    ("karaciger", "karaciğer, safra"),
    ("mide", "mide, midede sindirim"),
    ("pankreas", "pankreas, hormonlar, endokrin sistem"),
    ("incebagirsak", "ince bağırsak, emilim"),
    ("kalinbagirsak", "kalın bağırsak"),
    ("bosaltim", "boşaltım sistemi, böbrek, idrar oluşumu, idrar kesesi"),
    ("cevre", "ekosistem, ekoloji, canlıların sınıflandırılması, biyoçeşitlilik, çevre"),
];

#[derive(Clone, Debug)]
pub struct Istek {
    pub sinif: u8,
    pub zorluk: Zorluk,
    pub adet: usize,
    pub konu: String,
    pub ek: String,
    /// Oyunda zaten olan sorular; yinelenenler alınmaz.
    pub var_olan: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Denetim {
    /// Denetlenemedi.
    Yok,
    Gecti,
    Sorunlu(String),
}

/// Kullanıcının onayını bekleyen soru.
#[derive(Clone, Debug)]
pub struct Taslak {
    pub soru: Soru,
    pub denetim: Denetim,
    pub secili: bool,
}

/// Gemini'nin hata kodlarının anlaşılır karşılığı.
fn hata_metni(kod: u16, v: &Value) -> String {
    let m = v["error"]["message"].as_str().unwrap_or("");
    match kod {
        400 if m.to_lowercase().contains("api key") => "Anahtar geçersiz. AI Studio'dan kopyaladığın anahtarı kontrol et.".into(),
        403 => "Bu anahtarın Gemini kullanma izni yok. AI Studio'da yeni bir anahtar oluştur.".into(),
        429 => "Anahtarın kullanım sınırı doldu. Bir süre sonra tekrar dene.".into(),
        500.. => "Gemini şu an cevap veremiyor. Biraz sonra tekrar dene.".into(),
        _ if m.is_empty() => "Gemini bir hata verdi.".into(),
        _ => format!("Gemini bir hata verdi: {m}"),
    }
}

/// `govde` varsa gönderir, yoksa yalnızca sorar.
fn sor(adres: &str, anahtar: &str, govde: Option<&Value>) -> Result<Value, String> {
    // Anahtar adrese değil başlığa yazılır: kayıtlarda ve hata yazılarında görünmez
    const BASLIK: &str = "x-goog-api-key";
    let cevap = match govde {
        Some(g) => istemci().post(adres).header(BASLIK, anahtar).config().timeout_global(Some(Duration::from_secs(180))).build().send_json(g),
        None => istemci().get(adres).header(BASLIK, anahtar).config().timeout_global(Some(Duration::from_secs(30))).build().call(),
    };
    let mut r = cevap.map_err(|_| "Gemini'ye ulaşılamadı. İnternet bağlantını kontrol et.".to_string())?;
    let kod = r.status().as_u16();
    let v = r.body_mut().read_json().unwrap_or(Value::Null);
    if kod == 200 { Ok(v) } else { Err(hata_metni(kod, &v)) }
}

/// Model listesinden en yeni "flash" modeli.
fn model_sec(v: &Value) -> String {
    const DISI: [&str; 10] = ["lite", "image", "tts", "audio", "live", "embed", "thinking", "exp", "robotics", "computer"];
    v["models"].as_array().into_iter().flatten().filter_map(|m| {
        let ad = m["name"].as_str()?.trim_start_matches("models/");
        let uretir = m["supportedGenerationMethods"].as_array()?.iter().any(|x| x == "generateContent");
        let (surum, kalan) = ad.strip_prefix("gemini-")?.split_once("-flash")?;
        let surum: Vec<u32> = surum.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
        (uretir && !DISI.iter().any(|d| ad.contains(d))).then(|| ((surum, kalan.is_empty()), ad.to_string()))
    }).max_by(|a, b| a.0.cmp(&b.0)).map_or(YEDEK_MODEL.into(), |x| x.1)
}

/// Anahtarı dener ve kullanılacak modeli bulur.
pub fn model_bul(taban: &str, anahtar: &str) -> Result<String, String> {
    sor(&format!("{taban}/models?pageSize=200"), anahtar, None).map(|v| model_sec(&v))
}

fn uret(taban: &str, anahtar: &str, model: &str, talimat: &str, istek: &str, sema: Value, sicaklik: f32) -> Result<Value, String> {
    let govde = json!({
        "systemInstruction": { "parts": [{ "text": talimat }] },
        "contents": [{ "role": "user", "parts": [{ "text": istek }] }],
        "generationConfig": { "responseMimeType": "application/json", "responseSchema": sema, "temperature": sicaklik },
    });
    let v = sor(&format!("{taban}/models/{model}:generateContent"), anahtar, Some(&govde))?;
    let metin: String = v["candidates"][0]["content"]["parts"].as_array().into_iter().flatten().filter_map(|x| x["text"].as_str()).collect();
    serde_json::from_str(&metin).map_err(|_| "Gemini beklenen biçimde cevap vermedi. Tekrar dene.".into())
}

fn talimat(sinif: u8, zorluk: &str) -> String {
    let mut ornekler: Vec<&Soru> = havuz().iter().filter(|q| q.sinif == sinif).collect();
    ornekler.shuffle(&mut rand::rng());
    let ornek = ornekler.iter().take(5)
        .map(|q| format!("- Soru: {} | Doğru: {} | Yanlışlar: {} | Açıklama: {}", q.soru, q.secenekler[q.dogru], yanlislar(q).join(", "), q.aciklama))
        .collect::<Vec<_>>().join("\n");
    let kumeler = KUMELER.map(|(k, v)| format!("{k} ({v})")).join("; ");
    format!(r#"Sen Türkiye'de lise biyoloji öğretmenisin. "Cebimdeki Biyoloji" adlı hızlı bir sınıf bilgi yarışması oyunu için soru yazıyorsun. Öğrenciler soruyu birkaç saniyede okuyup en hızlı doğru cevabı vermeye çalışır.

Kurallar:
- MEB ortaöğretim biyoloji dersi öğretim programına ve {sinif}. sınıf ders kitabının kapsamına uy. Programın dışına çıkma.
- Soru kökü kısa olsun: tek cümle, en fazla 15 kelime, soru işaretiyle bitsin.
- 1 doğru cevap ve 3 yanlış seçenek yaz. Seçenekler 1-4 kelime, aynı türden ve yaklaşık aynı uzunlukta olsun.
- Doğru cevap kesin ve tek olsun; tartışmalı ya da kitaptan kitaba değişen bilgi sorma.
- Yanlış seçenekler mantıklı çeldiriciler olsun ama kesinlikle yanlış olsun.
- "Hepsi", "Hiçbiri", "I ve II", "Yalnız I" gibi seçenekler, olumsuz kökler (değildir, yanlıştır) ve görsel, tablo, grafik gerektiren sorular kullanma.
- Açıklama 1-2 kısa cümle olsun: doğru cevabın nedenini ve gerekiyorsa sık yapılan yanılgıyı söylesin.
- Zorluk: kolay = temel kavramı hatırlama; orta = iki kavramı ilişkilendirme; zor = süreç ayrıntısı ve güçlü çeldirici. Bu sorular "{zorluk}" düzeyinde olmalı.
- Türkçe yazım kurallarına uy; terimleri ders kitabındaki gibi yaz.
- Her sorunun konusunu "konu" alanına kısaca yaz ve "bolge" alanına konuya en uygun bölgeyi seç: {kumeler}.
- Sorular birbirini ve aşağıdaki örnekleri tekrar etmesin.

Oyundaki mevcut sorulardan örnekler (bu tarzda yaz):
{ornek}"#)
}

fn yanlislar(q: &Soru) -> Vec<&str> {
    (0..4).filter(|&k| k != q.dogru).map(|k| q.secenekler[k].as_str()).collect()
}

fn temiz(v: &Value) -> String {
    v.as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Gemini'nin yazdıklarından kurala uyanları soruya çevirir.
fn taslaklar(v: &Value, i: &Istek, an: u128) -> Vec<Taslak> {
    let mut gorulen: HashSet<String> = i.var_olan.iter().map(|s| kucuk(s)).collect();
    v["sorular"].as_array().into_iter().flatten().enumerate().filter_map(|(n, s)| {
        let mut secenekler = vec![temiz(&s["dogru_cevap"])];
        for y in s["yanlis_secenekler"].as_array()?.iter().map(temiz) {
            if secenekler.len() < 4 && secenekler.iter().all(|x| kucuk(x) != kucuk(&y)) {
                secenekler.push(y);
            }
        }
        let secenekler: [String; 4] = secenekler.try_into().ok()?;
        let soru = temiz(&s["soru"]);
        if soru.is_empty() || secenekler.iter().any(|x| x.is_empty()) || !gorulen.insert(kucuk(&soru)) {
            return None;
        }
        let konu = Some(temiz(&s["konu"])).filter(|k| !k.is_empty()).unwrap_or("Biyoloji".into());
        let bolge = s["bolge"].as_str().filter(|b| KUMELER.iter().any(|k| k.0 == *b)).unwrap_or("hucre");
        let (tema, unite) = tema_unite_bul(i.sinif, &konu);
        let soru = Soru {
            id: format!("yz-{an:x}-{n}"),
            sinif: i.sinif,
            zorluk: i.zorluk,
            bolge: bolge.into(),
            tema,
            unite,
            konu,
            soru,
            secenekler,
            dogru: 0,
            aciklama: temiz(&s["aciklama"]),
            kaynak: "Yapay zekâ (Gemini) ile yazıldı, öğretmen kontrol etti".into(),
            koken: Koken::YapayZeka,
        };
        Some(Taslak { soru, denetim: Denetim::Yok, secili: true })
    }).collect()
}

/// Soruları yazdırır. Sürer: 20-40 saniye.
pub fn yazdir(taban: &str, anahtar: &str, model: &str, i: &Istek) -> Result<Vec<Taslak>, String> {
    let zorluk = kucuk(i.zorluk.ad());
    let konu = if i.konu.is_empty() { "bu sınıfın programından çeşitli konular" } else { &i.konu };
    let ek = if i.ek.is_empty() { String::new() } else { format!(" Öğretmenin ek talimatı: {}", i.ek) };
    let var_olan = i.var_olan.iter().take(80).map(String::as_str).collect::<Vec<_>>().join(" | ");
    let istek = format!("{} soru yaz. Sınıf: {}. Zorluk: {zorluk}. Konu: {konu}.{ek}\nOyunda zaten olan bu soruları tekrar etme: {var_olan}", i.adet, i.sinif);
    let alanlar = ["konu", "bolge", "soru", "dogru_cevap", "yanlis_secenekler", "aciklama"];
    let sema = json!({ "type": "OBJECT", "properties": { "sorular": { "type": "ARRAY", "items": {
        "type": "OBJECT",
        "properties": {
            "konu": { "type": "STRING" }, "bolge": { "type": "STRING", "enum": KUMELER.map(|k| k.0) }, "soru": { "type": "STRING" },
            "dogru_cevap": { "type": "STRING" }, "yanlis_secenekler": { "type": "ARRAY", "items": { "type": "STRING" } }, "aciklama": { "type": "STRING" },
        },
        "required": alanlar, "propertyOrdering": alanlar,
    } } }, "required": ["sorular"] });
    let v = uret(taban, anahtar, model, &talimat(i.sinif, &zorluk), &istek, sema, 0.8)?;
    let an = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let l = taslaklar(&v, i, an);
    if l.is_empty() { Err("Kullanılabilir soru gelmedi. Tekrar dene.".into()) } else { Ok(l) }
}

/// Harf ve rakam dışındakiler sayılmadan karşılaştırmak için.
fn sade(t: &str) -> String {
    kucuk(t).split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
}

fn denetimi_isle(v: &Value, l: &mut [Taslak]) {
    for k in v["kontrol"].as_array().into_iter().flatten() {
        let Some(t) = k["no"].as_u64().and_then(|n| l.get_mut((n as usize).checked_sub(1)?)) else { continue };
        let cevap = k["cevap"].as_str().unwrap_or("");
        let mut sorun = vec![];
        if sade(cevap) != sade(&t.soru.secenekler[t.soru.dogru]) {
            sorun.push(format!("Gemini çözünce başka cevap buldu: “{cevap}”"));
        }
        for (alan, m) in [
            ("tek_kesin_dogru", "tek ve kesin bir doğru cevabı yok"),
            ("program_uygun", "sınıf programının dışında olabilir"),
            ("kurallara_uygun", "oyunun soru kurallarına uymuyor"),
        ] {
            if k[alan] != true {
                sorun.push(m.into());
            }
        }
        t.secili = sorun.is_empty();
        t.denetim = if sorun.is_empty() {
            Denetim::Gecti
        } else {
            sorun.extend(Some(temiz(&k["sorun"])).filter(|s| !s.is_empty()));
            Denetim::Sorunlu(sorun.join("; "))
        };
    }
}

/// Soruları cevabı söylemeden, seçenekleri karışık hâlde çözdürür. Olmazsa sorular denetimsiz kalır.
pub fn denetle(taban: &str, anahtar: &str, model: &str, mut l: Vec<Taslak>) -> Vec<Taslak> {
    let Some(sinif) = l.first().map(|t| t.soru.sinif) else { return l };
    let liste = l.iter().enumerate().map(|(i, t)| {
        let mut s = t.soru.secenekler.clone();
        s.shuffle(&mut rand::rng());
        format!("{}. {}\n   Seçenekler: {}", i + 1, t.soru.soru, s.join(" | "))
    }).collect::<Vec<_>>().join("\n");
    let talimat = format!(r#"Sen titiz bir lise biyoloji öğretmeni ve soru editörüsün. Sana {sinif}. sınıf düzeyinde çoktan seçmeli sorular verilecek. Cevaplar sana söylenmiyor.
Her soru için:
- Soruyu kendin çöz ve doğru seçeneğin metnini aynen yaz (cevap).
- Seçeneklerden tam olarak birinin kesin doğru olup olmadığını değerlendir (tek_kesin_dogru). İki seçenek savunulabiliyorsa ya da hiçbiri doğru değilse false yaz.
- Soru MEB ortaöğretim biyoloji programı ve {sinif}. sınıf kapsamında mı (program_uygun)?
- Kurallara uyuyor mu (kurallara_uygun): kısa tek cümlelik kök, olumsuz kök yok, "hepsi/hiçbiri" yok, görsel gerektirmiyor, bilimsel olarak doğru.
- Bir sorun varsa "sorun" alanına kısa Türkçe açıklama yaz; yoksa boş bırak."#);
    let sema = json!({ "type": "OBJECT", "properties": { "kontrol": { "type": "ARRAY", "items": {
        "type": "OBJECT",
        "properties": {
            "no": { "type": "INTEGER" }, "cevap": { "type": "STRING" }, "tek_kesin_dogru": { "type": "BOOLEAN" },
            "program_uygun": { "type": "BOOLEAN" }, "kurallara_uygun": { "type": "BOOLEAN" }, "sorun": { "type": "STRING" },
        },
        "required": ["no", "cevap", "tek_kesin_dogru", "program_uygun", "kurallara_uygun", "sorun"],
    } } }, "required": ["kontrol"] });
    if let Ok(v) = uret(taban, anahtar, model, &talimat, &liste, sema, 0.0) {
        denetimi_isle(&v, &mut l);
    }
    l
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::beden::BOLGELER;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn istek() -> Istek {
        Istek { sinif: 10, zorluk: Zorluk::Orta, adet: 5, konu: String::new(), ek: String::new(), var_olan: vec!["Eski soru?".into()] }
    }

    #[test]
    fn kumeler_haritadakilerle_ayni() {
        let harita: HashSet<&str> = BOLGELER.iter().flat_map(|b| b.havuz.iter().copied()).collect();
        assert_eq!(KUMELER.iter().map(|k| k.0).collect::<HashSet<_>>(), harita);
    }

    #[test]
    fn en_yeni_flash_secilir() {
        let m = |ad: &str, y: &str| json!({ "name": format!("models/{ad}"), "supportedGenerationMethods": [y] });
        let v = json!({ "models": [
            m("gemini-2.5-flash", "generateContent"), m("gemini-3.1-flash-preview", "generateContent"), m("gemini-3.1-flash", "generateContent"),
            m("gemini-3.1-flash-lite", "generateContent"), m("gemini-3.10-pro", "generateContent"), m("gemini-9-flash", "embedContent"),
        ] });
        assert_eq!(model_sec(&v), "gemini-3.1-flash");
        assert_eq!(model_sec(&json!({})), YEDEK_MODEL);
    }

    #[test]
    fn bozuk_sorular_ayiklanir() {
        let s = |soru: &str, y: &[&str]| json!({ "konu": "Enzimler", "bolge": "besin", "soru": soru, "dogru_cevap": "Pepsin", "yanlis_secenekler": y, "aciklama": "x" });
        let v = json!({ "sorular": [
            s("Midede hangi enzim çalışır?", &["Lipaz", "Amilaz", " amilaz ", "Tripsin"]),
            s("ESKİ SORU?", &["a", "b", "c"]),
            s("Eksik şık?", &["Lipaz", "pepsin", "Amilaz"]),
        ] });
        let mut l = taslaklar(&v, &istek(), 1);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].soru.secenekler, ["Pepsin", "Lipaz", "Amilaz", "Tripsin"].map(String::from));
        let k = |cevap: &str, uygun: bool| json!({ "kontrol": [{ "no": 1, "cevap": cevap, "tek_kesin_dogru": true, "program_uygun": uygun, "kurallara_uygun": true, "sorun": "" }, { "no": 9 }] });
        denetimi_isle(&k("pepsin.", true), &mut l);
        assert_eq!((l[0].denetim.clone(), l[0].secili), (Denetim::Gecti, true));
        denetimi_isle(&k("Lipaz", false), &mut l);
        assert!(matches!(&l[0].denetim, Denetim::Sorunlu(s) if s.contains("Lipaz") && s.contains("programının")) && !l[0].secili);
    }

    /// Google'ın yerine geçen küçük sunucu: istek ve hata yolları gerçekten çalışır mı?
    #[test]
    fn sunucuyla_konusur() {
        let d = TcpListener::bind("127.0.0.1:0").unwrap();
        let taban = format!("http://{}", d.local_addr().unwrap());
        let is = std::thread::spawn(move || {
            let soru = json!({ "sorular": [{ "konu": "Mide", "bolge": "mide", "soru": "Yeni soru?", "dogru_cevap": "a", "yanlis_secenekler": ["b", "c", "d"], "aciklama": "" }] });
            let cevaplar = [
                (400, json!({ "error": { "message": "API key not valid." } })),
                (200, json!({ "candidates": [{ "content": { "parts": [{ "text": soru.to_string() }] } }] })),
            ];
            cevaplar.map(|(kod, v)| {
                let (mut b, _) = d.accept().unwrap();
                let mut istek = vec![];
                let mut tampon = [0; 65536];
                loop {
                    let n = b.read(&mut tampon).unwrap();
                    istek.extend(&tampon[..n]);
                    let t = String::from_utf8_lossy(&istek);
                    let Some((bas, govde)) = t.split_once("\r\n\r\n") else { continue };
                    let boy = bas.lines().find_map(|s| s.to_lowercase().strip_prefix("content-length: ")?.parse().ok()).unwrap_or(0usize);
                    if govde.len() >= boy {
                        break;
                    }
                }
                let v = v.to_string();
                write!(b, "HTTP/1.1 {kod} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{v}", v.len()).unwrap();
                String::from_utf8_lossy(&istek).into_owned()
            })
        });
        assert!(model_bul(&taban, "gizli").unwrap_err().starts_with("Anahtar geçersiz"));
        let l = yazdir(&taban, "gizli", "m", &istek()).unwrap();
        assert_eq!(l[0].soru.soru, "Yeni soru?");
        for i in is.join().unwrap() {
            assert!(!i.lines().next().unwrap().contains("gizli") && i.contains("x-goog-api-key: gizli"));
        }
    }
}
