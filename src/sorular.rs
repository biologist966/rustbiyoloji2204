//! Soru havuzu ve "Günün soruları" seçimi.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Zorluk {
    Kolay,
    #[default]
    Orta,
    Zor,
}

impl Zorluk {
    pub const HEPSI: [Zorluk; 3] = [Zorluk::Kolay, Zorluk::Orta, Zorluk::Zor];

    pub fn ad(self) -> &'static str {
        match self {
            Zorluk::Kolay => "Kolay",
            Zorluk::Orta => "Orta",
            Zorluk::Zor => "Zor",
        }
    }

    /// Bilgisayar grubunun bu zorlukta doğru bilme olasılığı.
    pub fn bot_dogru(self) -> f64 {
        match self {
            Zorluk::Kolay => 0.75,
            Zorluk::Orta => 0.6,
            Zorluk::Zor => 0.45,
        }
    }
}

/// Sorunun nereden geldiği.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Koken {
    /// Uygulamaya gömülü havuz.
    #[default]
    Hazir,
    /// Kullanıcı yazdı.
    Kendi,
    /// Kullanıcı havuzdan kendi sorularına çekti.
    Havuzdan,
    /// Gemini yazdı.
    YapayZeka,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Soru {
    pub id: String,
    pub sinif: u8,
    pub zorluk: Zorluk,
    pub bolge: String,
    pub tema: String,
    /// Ders kitabının tema içindeki ana başlığı. Oyunda konular buna göre gruplanır.
    #[serde(default)]
    pub unite: String,
    pub konu: String,
    pub soru: String,
    pub secenekler: [String; 4],
    pub dogru: usize,
    pub aciklama: String,
    pub kaynak: String,
    #[serde(default)]
    pub koken: Koken,
}

impl Soru {
    /// Oyun sorulara `&'static` ile bakar. Çalışırken gelen soru (odadan ya da kullanıcıdan)
    /// uygulama kapanana kadar bellekte kalır; tanesi 1 KB'ı bulmaz.
    pub fn kalici(self) -> &'static Soru {
        Box::leak(Box::new(self))
    }
}

/// Uygulamaya gömülü 900 soruluk havuz.
pub fn havuz() -> &'static [Soru] {
    static HAVUZ: OnceLock<Vec<Soru>> = OnceLock::new();
    HAVUZ.get_or_init(|| {
        serde_json::from_str(include_str!("../varlik/sorular.json"))
            .expect("varlik/sorular.json okunamadı")
    })
}

/// Sorular ve Gemini'ninkilerin oyunda kullanılıp kullanılmayacağı.
static EK: RwLock<(Vec<&'static Soru>, bool)> = RwLock::new((Vec::new(), true));

/// Kullanıcının kendi soruları (yazdıkları, havuzdan çektikleri, Gemini'ninkiler).
pub fn ek_sorular() -> Vec<&'static Soru> {
    EK.read().unwrap().0.clone()
}

/// Değişmeyen sorular yeniden kopyalanmaz.
pub fn ek_sorulari_kur(l: &[Soru], yz_acik: bool) {
    let mut ek = EK.write().unwrap();
    let yeni = l.iter().map(|q| ek.0.iter().copied().find(|e| *e == q).unwrap_or_else(|| q.clone().kalici())).collect();
    *ek = (yeni, yz_acik);
}

/// Oyunda sorulabilecek bütün sorular. Havuzdan çekilenler zaten havuzda olduğu için iki kez sayılmaz.
pub fn butun() -> Vec<&'static Soru> {
    let ek = EK.read().unwrap();
    let kullanilir = |q: &&'static Soru| match q.koken {
        Koken::Havuzdan => false,
        Koken::YapayZeka => ek.1,
        _ => true,
    };
    havuz().iter().chain(ek.0.iter().copied().filter(kullanilir)).collect()
}

pub struct UniteGrubu {
    pub sinif: u8,
    pub unite: &'static str,
    /// Konu adı ve soruları, havuzda ilk geçtiği sırada.
    pub konular: Vec<(&'static str, Vec<&'static Soru>)>,
}

/// Seçilen sınıfların konularını ünitelere göre gruplar.
pub fn unite_gruplari(sorular: &[&'static Soru], siniflar: &[u8]) -> Vec<UniteGrubu> {
    let mut gruplar: BTreeMap<(u8, &'static str), Vec<_>> = BTreeMap::new();
    for q in sorular.iter().copied().filter(|q| siniflar.contains(&q.sinif)) {
        let konular: &mut Vec<(&str, Vec<_>)> = gruplar.entry((q.sinif, q.unite.as_str())).or_default();
        match konular.iter_mut().find(|(k, _)| *k == q.konu) {
            Some((_, l)) => l.push(q),
            None => konular.push((&q.konu, vec![q])),
        }
    }
    gruplar
        .into_iter()
        .map(|((sinif, unite), konular)| UniteGrubu { sinif, unite, konular })
        .collect()
}

/// Türkçe küçük harf: "I" -> "ı", "İ" -> "i".
pub fn kucuk(t: &str) -> String {
    t.chars().flat_map(|c| match c {
        'I' => vec!['ı'],
        'İ' => vec!['i'],
        c => c.to_lowercase().collect(),
    }).collect()
}

/// Kullanıcının yazdığı konunun ders kitabındaki teması ve ünitesi: aynı adlı konu, yoksa ortak kökü en çok olan.
pub fn tema_unite_bul(sinif: u8, konu: &str) -> (String, String) {
    let kokler = |t: &str| -> HashSet<String> {
        kucuk(t).split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 4).map(|w| w.chars().take(5).collect()).collect()
    };
    let k = kokler(konu);
    let mut en = (0, "Diğer konular", "Diğer konular");
    for q in havuz().iter().filter(|q| q.sinif == sinif) {
        if q.konu == konu {
            return (q.tema.clone(), q.unite.clone());
        }
        let ortak = kokler(&q.konu).intersection(&k).count();
        if ortak > en.0 {
            en = (ortak, &q.tema, &q.unite);
        }
    }
    (en.1.into(), en.2.into())
}

pub const GUN_ADET: usize = 20;

/// O günün soruları. HTML sürümüyle aynı karıştırma kullanılır: aynı gün iki sürümde de aynı sorular gelir.
pub fn gunun_sorulari(tarih: &str, sinif: u8) -> Vec<&'static Soru> {
    let mut durum = format!("{tarih}|{sinif}")
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    let mut rastgele = || {
        durum = durum.wrapping_add(0x6D2B79F5);
        let mut x = (durum ^ (durum >> 15)).wrapping_mul(1 | durum);
        x = x.wrapping_add((x ^ (x >> 7)).wrapping_mul(61 | x)) ^ x;
        (x ^ (x >> 14)) as f64 / 4294967296.0
    };
    let mut l: Vec<&Soru> = havuz().iter().filter(|q| q.sinif == sinif).collect();
    l.sort_by(|a, b| a.id.cmp(&b.id));
    for i in (1..l.len()).rev() {
        l.swap(i, (rastgele() * (i + 1) as f64) as usize);
    }
    l.truncate(GUN_ADET);
    l
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn havuz_eksiksiz() {
        assert_eq!(havuz().len(), 900);
        for s in [9, 10, 11] {
            assert_eq!(havuz().iter().filter(|q| q.sinif == s).count(), 300);
        }
        let kimlik: HashSet<_> = havuz().iter().map(|q| &q.id).collect();
        assert_eq!(kimlik.len(), 900);
        for q in havuz() {
            assert!(q.dogru < 4, "{}", q.id);
            assert_eq!(q.secenekler.iter().collect::<HashSet<_>>().len(), 4, "{}", q.id);
        }
    }

    /// Konu seçimi konu adıyla çalışır: bir konu iki üniteye bölünürse biri seçilince öbürü de seçilir.
    #[test]
    fn her_konu_tek_unitede() {
        for (s, kac) in [(9, 4), (10, 5), (11, 5)] {
            let l: Vec<_> = havuz().iter().filter(|q| q.sinif == s).collect();
            let g = unite_gruplari(&l, &[s]);
            assert_eq!(g.len(), kac);
            assert_eq!(g.iter().flat_map(|g| &g.konular).map(|k| k.1.len()).sum::<usize>(), 300);
            for (i, g) in g.iter().enumerate() {
                assert!(g.unite.starts_with(&format!("{}. Ünite: ", i + 1)), "{}", g.unite);
            }
            let konular: Vec<_> = g.iter().flat_map(|g| &g.konular).map(|k| k.0).collect();
            assert_eq!(konular.iter().collect::<HashSet<_>>().len(), konular.len());
        }
        assert_eq!(tema_unite_bul(9, "Enzimler").1, "2. Ünite: Temel Bileşenler");
        assert_eq!(tema_unite_bul(9, "xyz").1, "Diğer konular");
    }

    /// Beklenen kimlikler HTML sürümünün kodu Node.js ile çalıştırılarak alındı.
    #[test]
    fn gunun_sorulari_html_surumuyle_ayni() {
        let ilk = |s| gunun_sorulari("2026-12-25", s).iter().take(6).map(|q| q.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ilk(9), ["s9-246", "s9-156", "s9-099", "s9-289", "s9-319", "s9-121"]);
        assert_eq!(ilk(10), ["s10-128", "s10-254", "s10-284", "s10-081", "s10-180", "s10-157"]);
        assert_eq!(ilk(11), ["s11-232", "s11-160", "s11-076", "s11-123", "s11-213", "s11-302"]);
        assert_eq!(gunun_sorulari("2026-12-25", 9).len(), GUN_ADET);
    }
}
