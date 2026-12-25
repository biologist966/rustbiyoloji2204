//! Roller ve vücuttaki 12 bölge: adlar, komşuluklar, renkler.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rol {
    Virus,
    Bakteri,
    Mantar,
    Savunma,
}

pub struct Mutasyon {
    pub kimlik: &'static str,
    pub ad: &'static str,
    pub tur: &'static str,
    pub kisa: &'static str,
    pub bio: &'static str,
}

impl Rol {
    pub const HEPSI: [Rol; 4] = [Rol::Virus, Rol::Bakteri, Rol::Mantar, Rol::Savunma];

    pub fn ad(self) -> &'static str {
        match self {
            Rol::Virus => "Virüs",
            Rol::Bakteri => "Bakteri",
            Rol::Mantar => "Mantar",
            Rol::Savunma => "Savunma Hücreleri",
        }
    }

    /// Mesajlarda ve kayıtlarda kullanılan ad.
    pub fn kimlik(self) -> &'static str {
        match self {
            Rol::Virus => "virus",
            Rol::Bakteri => "bakteri",
            Rol::Mantar => "mantar",
            Rol::Savunma => "savunma",
        }
    }

    /// Metin içinde "(sen)" yazılacak yeri gösteren im. Aynı metin herkese gider;
    /// her cihaz imi kendine göre doldurur (`Durum::doldur`).
    pub fn im(self) -> char {
        char::from_u32(0xE000 + self as u32).unwrap()
    }
    pub fn imden(c: char) -> Option<Rol> {
        Rol::HEPSI.into_iter().find(|r| r.im() == c)
    }

    pub fn bilgi(self) -> &'static str {
        match self {
            Rol::Virus => "Hücreye girer, onun düzeneğiyle çoğalır.",
            Rol::Bakteri => "Tek hücreli; hızlı bölünür, hızlı yayılır.",
            Rol::Mantar => "Maya hücreleri ve hiflerle yavaş ama kalıcı yerleşir.",
            Rol::Savunma => "Vücudu korur, mikropların yerleştiği organları temizler.",
        }
    }

    /// Ana renk ve koyu tonu (RRGGBB).
    pub fn renk(self) -> (u32, u32) {
        match self {
            Rol::Virus => (0xe5383b, 0xa01a24),
            Rol::Bakteri => (0xf2b705, 0x9a6b00),
            Rol::Mantar => (0x3fa34d, 0x1f6b2c),
            Rol::Savunma => (0x2f7de1, 0x14509e),
        }
    }

    /// Her rolün gerçek biyolojiye dayanan özel gücü.
    pub fn mutasyon(self) -> Mutasyon {
        match self {
            Rol::Virus => Mutasyon {
                kimlik: "mutasyon",
                ad: "Mutasyon",
                tur: "Oyunda 1 kez",
                kisa: "Kaybettiğin bir karşılaşmayı bir kez yeniden oynarsın. Savunma Hücrelerinin seni tanıyan belleği de silinir.",
                bio: "Virüsler çoğalırken genetik malzemelerinde sık sık değişiklik (mutasyon) olur. Değişen virüsü bağışıklık sistemi tanıyamayabilir; grip aşısının her yıl yenilenmesinin nedeni budur.",
            },
            Rol::Bakteri => Mutasyon {
                kimlik: "endospor",
                ad: "Endospor",
                tur: "Oyunda 1 kez · kendiliğinden",
                kisa: "Başlangıç bölgen düşecekken bir kez dayanır.",
                bio: "Bazı bakteriler (örneğin Bacillus ve Clostridium) kuraklık, aşırı sıcak gibi kötü koşullarda dayanıklı bir endospor oluşturur. Koşullar düzelince endospordan yeniden bakteri oluşur.",
            },
            Rol::Mantar => Mutasyon {
                kimlik: "spor",
                ad: "Spor yayılımı",
                tur: "Oyunda 1 kez",
                kisa: "Bir kez, komşu olmayan herhangi bir organı hedef seçebilirsin.",
                bio: "Mantarlar sporlarla çoğalır. Çok hafif olan sporlar havayla uzaklara taşınır; örneğin Aspergillus sporları solunumla akciğerlere ulaşabilir.",
            },
            Rol::Savunma => Mutasyon {
                kimlik: "bellek",
                ad: "Bağışıklık belleği",
                tur: "Sürekli",
                kisa: "Bir mikrobu bir kez yendikten sonra, ona karşı sonraki karşılaşmalarda ikiniz de doğru bilirseniz sen kazanırsın.",
                bio: "Bir mikropla karşılaşan bağışıklık sistemi bellek hücreleri oluşturur. Aynı mikrop yeniden gelince yanıt çok daha hızlı ve güçlü olur; aşılar bu ilkeyle çalışır.",
            },
        }
    }
}

pub type Bolge = usize;
pub type Nokta = (f32, f32);
pub const BOLGE_SAYISI: usize = 12;

pub struct BolgeBilgi {
    /// `vucut.json` içindeki anahtar.
    pub kimlik: &'static str,
    pub ad: &'static str,
    /// Bu bölgede sorulacak soruların `bolge` alanı.
    pub havuz: &'static [&'static str],
    pub komsu: &'static [Bolge],
    /// 360×640'lık çizimde bölgenin merkezi.
    pub merkez: Nokta,
}

const fn b(
    kimlik: &'static str,
    ad: &'static str,
    havuz: &'static [&'static str],
    komsu: &'static [Bolge],
    merkez: Nokta,
) -> BolgeBilgi {
    BolgeBilgi { kimlik, ad, havuz, komsu, merkez }
}

pub static BOLGELER: [BolgeBilgi; BOLGE_SAYISI] = [
    /* 0 */ b("beyin", "Beyin", &["hucre"], &[1], (180., 44.)),
    /* 1 */ b("agiz", "Ağız ve boğaz", &["agiz", "besin"], &[0, 2, 3, 4], (180., 116.)),
    /* 2 */ b("sagkol", "Sağ kol", &["kas"], &[1, 4], (92., 250.)),
    /* 3 */ b("solkol", "Sol kol", &["kas"], &[1, 4], (268., 250.)),
    /* 4 */ b("akciger", "Akciğerler", &["akciger"], &[1, 2, 3, 5, 6, 7], (146., 196.)),
    /* 5 */ b("kalp", "Kalp", &["kan"], &[4, 6, 7], (195., 228.)),
    /* 6 */ b("karaciger", "Karaciğer", &["karaciger"], &[4, 5, 7, 8], (150., 284.)),
    /* 7 */ b("mide", "Mide, dalak ve pankreas", &["mide", "pankreas"], &[4, 5, 6, 8, 9], (206., 288.)),
    /* 8 */ b("bosaltim", "Böbrekler ve idrar kesesi", &["bosaltim", "kan"], &[6, 7, 9, 10, 11], (138., 328.)),
    /* 9 */ b("bagirsak", "Bağırsaklar", &["incebagirsak", "kalinbagirsak"], &[7, 8, 10, 11], (180., 370.)),
    /* 10 */ b("sagbacak", "Sağ bacak", &["hucre", "besin", "cevre"], &[9, 8], (148., 490.)),
    /* 11 */ b("solbacak", "Sol bacak", &["hucre", "besin", "cevre"], &[9, 8], (212., 490.)),
];

/// Grup sayısına göre başlangıç bölgeleri.
pub fn uclar(grup: usize) -> &'static [Bolge] {
    match grup {
        2 => &[0, 11],
        3 => &[0, 10, 11],
        _ => &[2, 3, 10, 11],
    }
}

pub const SERI_UCLAR: [Bolge; 4] = [10, 11, 2, 3];

/// Bir bölgeden bütün bölgelere en kısa komşuluk uzaklığı.
pub fn mesafe(bas: Bolge) -> [usize; BOLGE_SAYISI] {
    let mut d = [usize::MAX; BOLGE_SAYISI];
    d[bas] = 0;
    let mut kuyruk = std::collections::VecDeque::from([bas]);
    while let Some(x) = kuyruk.pop_front() {
        for &y in BOLGELER[x].komsu {
            if d[y] == usize::MAX {
                d[y] = d[x] + 1;
                kuyruk.push_back(y);
            }
        }
    }
    d
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn komsuluk_karsilikli_ve_butun() {
        for (i, x) in BOLGELER.iter().enumerate() {
            for &k in x.komsu {
                assert!(BOLGELER[k].komsu.contains(&i), "{} – {}", x.ad, BOLGELER[k].ad);
            }
        }
        assert!(mesafe(0).iter().all(|&d| d < BOLGE_SAYISI));
    }
}
