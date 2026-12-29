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
    /// Ders kitabının tema içindeki ana başlığı: oyunda temanın altında seçilen konu ([`ANA_KONULAR`]).
    /// `konu` ise daha dar başlıktır; kişiye göre soru ve öğretmen raporu ona bakar.
    #[serde(default)]
    pub ana_konu: String,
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

/// Uygulamaya gömülü 1450 soruluk havuz.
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

/// Temaların altındaki konular, ders kitaplarındaki sırayla.
pub const ANA_KONULAR: [&str; 14] = [
    "Yaşam Bilimi: Biyoloji",
    "Temel Bileşenler",
    "Hücrenin Organizasyonu",
    "Sınıflandırma ve Biyoçeşitlilik",
    "Güneşten Besinlere",
    "Besinlerden Enerjiye",
    "Besinlerden Enerji Elde Etme Yolları",
    "Ekosistemler",
    "Ekolojik Sürdürülebilirlik",
    "Canlılık ve Bitkilerde Tepki",
    "Hayvanlarda Tepki",
    "Uyartıya Mekanik Tepki",
    "Bağışıklık",
    "Homeostazi",
];

pub struct TemaGrubu {
    pub sinif: u8,
    pub tema: &'static str,
    /// Ana konu ve soruları, ders kitabındaki sırayla.
    pub konular: Vec<(&'static str, Vec<&'static Soru>)>,
}

/// Seçilen sınıfların konularını ders kitabındaki temalara göre gruplar.
pub fn tema_gruplari(sorular: &[&'static Soru], siniflar: &[u8]) -> Vec<TemaGrubu> {
    let mut gruplar: BTreeMap<(u8, &'static str), Vec<_>> = BTreeMap::new();
    for q in sorular.iter().copied().filter(|q| siniflar.contains(&q.sinif)) {
        let konular: &mut Vec<(&str, Vec<_>)> = gruplar.entry((q.sinif, q.tema.as_str())).or_default();
        match konular.iter_mut().find(|(k, _)| *k == q.ana_konu) {
            Some((_, l)) => l.push(q),
            None => konular.push((&q.ana_konu, vec![q])),
        }
    }
    gruplar
        .into_iter()
        .map(|((sinif, tema), mut konular)| {
            konular.sort_by_key(|k| ANA_KONULAR.iter().position(|a| *a == k.0).unwrap_or(ANA_KONULAR.len()));
            TemaGrubu { sinif, tema, konular }
        })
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

/// Kullanıcının yazdığı konunun ders kitabındaki teması ve ana konusu: aynı adlı konu, yoksa ortak kökü en çok olan.
pub fn tema_bul(sinif: u8, konu: &str) -> (String, String) {
    let kokler = |t: &str| -> HashSet<String> {
        kucuk(t).split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 4).map(|w| w.chars().take(5).collect()).collect()
    };
    let k = kokler(konu);
    let mut en = (0, "Diğer konular", "Diğer konular");
    for q in havuz().iter().filter(|q| q.sinif == sinif) {
        if q.konu == konu {
            return (q.tema.clone(), q.ana_konu.clone());
        }
        let ortak = kokler(&q.konu).intersection(&k).count();
        if ortak > en.0 {
            en = (ortak, &q.tema, &q.ana_konu);
        }
    }
    (en.1.into(), en.2.into())
}

pub const GUN_ADET: usize = 20;

/// O günün soruları: aynı havuzu taşıyan bütün cihazlarda aynı gün aynı sorular gelir.
/// Karıştırma HTML sürümündekiyle aynıdır ama havuz büyüdüğü için sorular artık onunkinden farklıdır.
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
        assert_eq!(havuz().len(), 1450);
        for (s, kac) in [(9, 450), (10, 500), (11, 500)] {
            assert_eq!(havuz().iter().filter(|q| q.sinif == s).count(), kac);
        }
        let kimlik: HashSet<_> = havuz().iter().map(|q| &q.id).collect();
        assert_eq!(kimlik.len(), 1450);
        for q in havuz() {
            assert!(q.dogru < 4, "{}", q.id);
            assert_eq!(q.secenekler.iter().collect::<HashSet<_>>().len(), 4, "{}", q.id);
        }
    }

    /// Her sınıfta iki tema, altlarında en az 100'er soruluk konular. Sayılar 50'nin katıdır.
    #[test]
    fn temalar_ve_konular() {
        let mut adlar = vec![];
        for s in [9, 10, 11] {
            let l: Vec<_> = havuz().iter().filter(|q| q.sinif == s).collect();
            let g = tema_gruplari(&l, &[s]);
            assert_eq!(g.len(), 2);
            for (i, g) in g.iter().enumerate() {
                assert!(g.tema.starts_with(&format!("{}. Tema: ", i + 1)), "{}", g.tema);
                for (konu, sorular) in &g.konular {
                    assert!(sorular.len() >= 100 && sorular.len() % 50 == 0, "{konu}: {}", sorular.len());
                    adlar.push(*konu);
                }
            }
        }
        assert_eq!(adlar, ANA_KONULAR);
        // Dar konular bölünmez: aynı ad iki ana konuda geçmez
        let dar: HashSet<_> = havuz().iter().map(|q| (q.sinif, &q.konu)).collect();
        assert_eq!(dar.len(), havuz().iter().map(|q| (q.sinif, &q.konu, &q.ana_konu)).collect::<HashSet<_>>().len());
        assert_eq!(tema_bul(9, "Enzimler"), ("1. Tema: Yaşam".into(), "Temel Bileşenler".into()));
        assert_eq!(tema_bul(9, "xyz").1, "Diğer konular");
    }

    /// Aynı gün her cihazda aynı sorular gelmeli: seçim yöntemi değişirse bu kimlikler tutmaz. Havuz değişince yenilenir.
    #[test]
    fn gunun_sorulari_her_cihazda_ayni() {
        let ilk = |s| gunun_sorulari("2026-12-25", s).iter().take(6).map(|q| q.id.as_str()).collect::<Vec<_>>();
        let beklenen = [
            ["s9-091", "s9-223", "s9-214", "s9-209", "s9-496", "s9-438"],
            ["s10-090", "s10-108", "s10-191", "s10-067", "s10-232", "s10-478"],
            ["s11-264", "s11-055", "s11-073", "s11-501", "s11-027", "s11-201"],
        ];
        assert_eq!([ilk(9), ilk(10), ilk(11)], beklenen);
        assert_eq!(gunun_sorulari("2026-12-25", 9).len(), GUN_ADET);
    }
}
