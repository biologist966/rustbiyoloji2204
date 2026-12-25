//! Soru havuzu ve "Günün soruları" seçimi.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Zorluk {
    Kolay,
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

#[derive(Clone, Debug, Deserialize)]
pub struct Soru {
    pub id: String,
    pub sinif: u8,
    pub zorluk: Zorluk,
    pub bolge: String,
    pub tema: String,
    pub konu: String,
    pub soru: String,
    pub secenekler: [String; 4],
    pub dogru: usize,
    pub aciklama: String,
    pub kaynak: String,
}

/// Uygulamaya gömülü 900 soruluk havuz.
pub fn havuz() -> &'static [Soru] {
    static HAVUZ: OnceLock<Vec<Soru>> = OnceLock::new();
    HAVUZ.get_or_init(|| {
        serde_json::from_str(include_str!("../varlik/sorular.json"))
            .expect("varlik/sorular.json okunamadı")
    })
}

pub struct TemaGrubu {
    pub sinif: u8,
    pub tema: &'static str,
    /// Konu adı ve soru sayısı, havuzda ilk geçtiği sırada.
    pub konular: Vec<(&'static str, usize)>,
}

/// Seçilen sınıfların konularını ders kitabındaki temalara göre gruplar.
pub fn tema_gruplari(siniflar: &[u8]) -> Vec<TemaGrubu> {
    let mut gruplar: BTreeMap<(u8, &'static str), Vec<(&'static str, usize)>> = BTreeMap::new();
    for q in havuz().iter().filter(|q| siniflar.contains(&q.sinif)) {
        let konular = gruplar.entry((q.sinif, q.tema.as_str())).or_default();
        match konular.iter_mut().find(|(k, _)| *k == q.konu) {
            Some((_, n)) => *n += 1,
            None => konular.push((&q.konu, 1)),
        }
    }
    gruplar
        .into_iter()
        .map(|((sinif, tema), konular)| TemaGrubu { sinif, tema, konular })
        .collect()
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
    use std::collections::HashSet;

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
