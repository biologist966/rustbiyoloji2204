//! Kişiye göre soru: oyuncunun konu sonuçları, sıradaki sorunun ağırlığı ve öğretmen raporunun sayfa önerisi.
//!
//! Kural: her konunun son [`PENCERE`] cevabına bakılır.
//! `ağırlık = (yanlış + 1) / (cevap + 2)`
//! Hiç sorulmamış konu 1/2'dir; yanlış arttıkça 1'e, doğru arttıkça 0'a yaklaşır ama hiç 0 olmaz:
//! iyi bilinen konular da seyrek olarak sorulur. Bir sorunun gelme olasılığı konusunun ağırlığıyla
//! doğru orantılıdır. Sonuçlar yalnızca bu cihazda durur, hiçbir yere gönderilmez.
//! Oyuncuya gösterilmez; kullanıcı sistemin arkada çalışmasını istedi.

use crate::sorular::Soru;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Eski cevaplar unutulur: konuyu sonradan öğrenen oyuncuya o konu yeniden seyrek gelir.
pub const PENCERE: usize = 10;
/// Raporda önerilen en çok konu.
const ONERI: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KonuSonucu {
    /// Son cevaplar, eskiden yeniye; doğruysa `true`.
    son: Vec<bool>,
}

impl KonuSonucu {
    fn agirlik(&self) -> f64 {
        let yanlis = self.son.iter().filter(|d| !**d).count();
        (yanlis + 1) as f64 / (self.son.len() + 2) as f64
    }
}

/// Sınıf -> konu -> sonuçlar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ogrenme(BTreeMap<u8, BTreeMap<String, KonuSonucu>>);

impl Ogrenme {
    /// Süresi dolan soru da yanlış sayılır.
    pub fn ekle(&mut self, q: &Soru, dogru: bool) {
        if q.konu.is_empty() {
            return;
        }
        let k = self.0.entry(q.sinif).or_default().entry(q.konu.clone()).or_default();
        k.son.push(dogru);
        let fazla = k.son.len().saturating_sub(PENCERE);
        k.son.drain(..fazla);
    }

    pub fn agirlik(&self, q: &Soru) -> f64 {
        self.0.get(&q.sinif).and_then(|s| s.get(&q.konu)).map_or(0.5, KonuSonucu::agirlik)
    }
}

/// Öğretmen raporunun sonunda tekrar edilmesi önerilen konu.
#[derive(Debug, PartialEq)]
pub struct Oneri {
    pub konu: String,
    /// Yanlış yapılan soruların kitaptaki yeri.
    pub kaynak: String,
}

/// "9. sınıf Biyoloji ders kitabı (MEB, 2026), s. 18" -> kitap ve sayfalar
fn kaynak_ayir(k: &str) -> Option<(&str, Vec<u16>)> {
    let (kitap, sayfa) = k.rsplit_once(", s. ")?;
    let l: Vec<u16> = sayfa.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect();
    (!l.is_empty()).then_some((kitap, l))
}

/// Yanlış yapılan konular ve o soruların kitap sayfaları; doğru oranı en düşük olan önce.
/// Sayfası bilinmeyen sorular (elle yazılanlar) atlanır.
pub fn oneriler(cevaplar: &[(&'static Soru, bool)]) -> Vec<Oneri> {
    let mut konular: BTreeMap<(u8, &str), Vec<(&Soru, bool)>> = BTreeMap::new();
    for &(q, d) in cevaplar {
        konular.entry((q.sinif, &q.konu)).or_default().push((q, d));
    }
    let mut l: Vec<(f64, usize, Oneri)> = konular.into_iter().filter_map(|((_, konu), l)| {
        let mut kitaplar: BTreeMap<&str, BTreeSet<u16>> = BTreeMap::new();
        for (kitap, s) in l.iter().filter(|c| !c.1).filter_map(|c| kaynak_ayir(&c.0.kaynak)) {
            kitaplar.entry(kitap).or_default().extend(s);
        }
        let kaynak = kitaplar.into_iter().map(|(k, s)| {
            format!("{k}, s. {}", s.iter().map(u16::to_string).collect::<Vec<_>>().join(", "))
        }).collect::<Vec<_>>().join("; ");
        let yanlis = l.iter().filter(|c| !c.1).count();
        (!kaynak.is_empty()).then(|| (yanlis as f64 / l.len() as f64, yanlis, Oneri { konu: konu.into(), kaynak }))
    }).collect();
    l.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
    l.into_iter().take(ONERI).map(|x| x.2).collect()
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::sorular::havuz;

    fn konudan(konu: &str) -> Vec<&'static Soru> {
        havuz().iter().filter(|q| q.konu == konu).collect()
    }

    #[test]
    fn agirlik_kurali() {
        let q = konudan("Enzimler")[0];
        let mut o = Ogrenme::default();
        assert_eq!(o.agirlik(q), 0.5);
        o.ekle(q, false);
        assert_eq!(o.agirlik(q), 2.0 / 3.0);
        for _ in 0..PENCERE {
            o.ekle(q, false);
        }
        assert_eq!(o.agirlik(q), 11.0 / 12.0);
        // Konu öğrenilince eski yanlışlar unutulur ama konu bütünüyle kaybolmaz
        for _ in 0..PENCERE {
            o.ekle(q, true);
        }
        assert_eq!(o.agirlik(q), 1.0 / 12.0);
        assert_eq!(o.0[&9]["Enzimler"].son.len(), PENCERE);
    }

    #[test]
    fn kayit_okunup_yazilir() {
        let mut o = Ogrenme::default();
        o.ekle(konudan("Enzimler")[0], true);
        o.ekle(konudan("Fotosentez")[0], false);
        let t = serde_json::to_string(&o).unwrap();
        assert_eq!(serde_json::from_str::<Ogrenme>(&t).unwrap(), o);
    }

    #[test]
    fn oneri_konuyu_ve_sayfayi_soyler() {
        let (e, l) = (konudan("Enzimler"), konudan("Lipitler"));
        let r = oneriler(&[(e[0], false), (e[1], true), (l[0], false), (konudan("Proteinler")[0], true)]);
        assert_eq!(r.iter().map(|x| x.konu.as_str()).collect::<Vec<_>>(), ["Lipitler", "Enzimler"]);
        assert_eq!(r[0].kaynak, l[0].kaynak);
        assert!(oneriler(&[(e[0], true)]).is_empty());
    }

    #[test]
    fn her_havuz_sorusunun_sayfasi_okunur() {
        for q in havuz() {
            assert!(kaynak_ayir(&q.kaynak).is_some(), "{}: {}", q.id, q.kaynak);
        }
    }
}
