//! Ayarlar, rekorlar ve tarih. Bu cihazda tek bir JSON dosyasında saklanır.

use crate::ag;
use crate::beden::Rol;
use crate::guncel::SonSurum;
use crate::hesap::Hesap;
use crate::ogrenme::Ogrenme;
use crate::oyun::Ayar;
use crate::sorular::Soru;
use crate::uc::Katman;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SesAyari {
    pub muzik: bool,
    pub efekt: bool,
    /// Yalnızca telefonda.
    pub titresim: bool,
    pub seviye: f32,
}

impl Default for SesAyari {
    fn default() -> Self {
        SesAyari { muzik: true, efekt: true, titresim: true, seviye: 0.45 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rekor {
    pub deger: i32,
    pub rol: Rol,
    pub tarih: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rekorlar {
    pub en_iyi: Option<Rekor>,
    pub oyun: u32,
    pub kazanma: u32,
    pub saldiri: Option<Rekor>,
    pub savunma: Option<Rekor>,
    pub dogru: Option<Rekor>,
}

impl Rekorlar {
    /// Eskisinden iyiyse yazar.
    fn yaz(yer: &mut Option<Rekor>, deger: i32, rol: Rol) -> bool {
        let yeni = deger > 0 && yer.as_ref().is_none_or(|r| deger > r.deger);
        if yeni {
            *yer = Some(Rekor { deger, rol, tarih: tarih_kisa(&bugun()) });
        }
        yeni
    }
    pub fn oyun_bitti(&mut self, puan: i32, rol: Rol, kazandi: bool) -> bool {
        self.oyun += 1;
        self.kazanma += kazandi as u32;
        Self::yaz(&mut self.en_iyi, puan, rol)
    }
    pub fn seri_bitti(&mut self, seri: u32, dogru: u32, rol: Rol) -> bool {
        Self::yaz(&mut self.dogru, dogru as i32, rol);
        Self::yaz(self.seri_yeri(rol), seri as i32, rol)
    }
    pub fn seri_yeri(&mut self, rol: Rol) -> &mut Option<Rekor> {
        if rol == Rol::Savunma { &mut self.savunma } else { &mut self.saldiri }
    }
}

/// Katılınan odadaki kimlik: uygulama kapanıp açılsa da aynı role dönülebilir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Oturum {
    pub kod: String,
    pub id: String,
    pub rol: Rol,
    /// 1970'ten beri saniye.
    pub t: u64,
}

const OTURUM_OMRU: u64 = 4 * 3600;

/// 1970'ten beri saniye.
pub fn simdi() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Oturum {
    pub fn yeni(kod: String, id: String, rol: Rol) -> Self {
        Oturum { kod, id, rol, t: simdi() }
    }
}

/// Kullanıcının yazdığı, havuzdan çektiği ve Gemini'ye yazdırdığı sorular.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KendiSorular {
    pub sorular: Vec<Soru>,
    /// Öğretmen odasında sorulacakların kimlikleri.
    pub secili: BTreeSet<String>,
    /// Gemini'nin soruları oyunda kullanılmasın.
    pub yz_kapali: bool,
    /// Kullanıcının kendi Gemini anahtarı.
    pub gemini: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kayit {
    pub ayar: Ayar,
    pub ses: SesAyari,
    pub rekor: Rekorlar,
    /// Konu konu doğru ve yanlışlar; bu cihazdan çıkmaz.
    pub ogrenme: Ogrenme,
    /// Günün soruları: tarih -> sınıf -> en çok doğru.
    pub gunluk: BTreeMap<String, BTreeMap<u8, u32>>,
    pub oturum: Option<Oturum>,
    /// Kullanıcının değiştirdiği oyun sunucusu; boşsa varsayılan.
    pub sunucu: String,
    pub kendi: KendiSorular,
    pub hesap: Option<Hesap>,
    pub guncel: Option<SonSurum>,
    /// 3D vücutta görünen katmanlar.
    pub katman: Katman,
    /// Hafif görünüm; seçilmediyse cihaza göre.
    pub hafif: Option<bool>,
}

#[cfg(target_os = "android")]
fn dosya() -> Option<PathBuf> {
    Some(crate::telefon::klasor()?.join("kayit.json"))
}

#[cfg(not(target_os = "android"))]
fn dosya() -> Option<PathBuf> {
    let d = directories::ProjectDirs::from("com", "biologist966", "CebimdekiBiyolojiRust")?;
    Some(d.data_dir().join("kayit.json"))
}

impl Kayit {
    pub fn oku() -> Self {
        let mut k: Kayit = dosya()
            .and_then(|d| std::fs::read(d).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        k.ayar = k.ayar.duzelt();
        k.ses.seviye = k.ses.seviye.clamp(0.0, 1.0);
        k.oturum = k.oturum.filter(|o| simdi().saturating_sub(o.t) < OTURUM_OMRU);
        k.kendi.sorular.retain(|q| q.dogru < 4 && (9..=11).contains(&q.sinif));
        k.kendi.yenile();
        k
    }

    /// Yazılamazsa (dolu disk, izin yok) oyun kayıtsız sürer.
    pub fn yaz(&self) {
        let Some(d) = dosya() else { return };
        let Ok(veri) = serde_json::to_vec_pretty(self) else { return };
        // Yarıda kalan yazma eski kaydı bozmasın: önce geçici dosya
        let gecici = d.with_extension("tmp");
        let _ = d.parent().map(std::fs::create_dir_all);
        if std::fs::write(&gecici, veri).is_ok() {
            let _ = std::fs::rename(gecici, d);
        }
    }

    pub fn sunucu_adresi(&self) -> String {
        ag::adres_duzelt(&self.sunucu)
    }
    pub fn sunucu_yaz(&mut self, adres: &str) {
        let a = ag::adres_duzelt(adres);
        self.sunucu = if a == ag::SUNUCU { String::new() } else { a };
        self.yaz();
    }

    pub fn gunluk_yaz(&mut self, tarih: &str, sinif: u8, dogru: u32) -> bool {
        let en = self.gunluk.entry(tarih.into()).or_default().entry(sinif).or_insert(0);
        let yeni = dogru > *en;
        *en = dogru.max(*en);
        while self.gunluk.len() > 30 {
            self.gunluk.pop_first();
        }
        yeni
    }
}

/// Türkiye saatiyle (UTC+3) bugün: YYYY-AA-GG.
pub fn bugun() -> String {
    let (y, a, g) = gunden_tarih((simdi() as i64 + 3 * 3600).div_euclid(86400));
    format!("{y:04}-{a:02}-{g:02}")
}

/// 1970-01-01'den beri geçen gün sayısından takvim tarihi (Hinnant algoritması).
fn gunden_tarih(gun: i64) -> (i64, u32, u32) {
    let z = gun + 719468;
    let cag = z.div_euclid(146097);
    let cag_gunu = z.rem_euclid(146097);
    let cag_yili = (cag_gunu - cag_gunu / 1460 + cag_gunu / 36524 - cag_gunu / 146096) / 365;
    let yil_gunu = cag_gunu - (365 * cag_yili + cag_yili / 4 - cag_yili / 100);
    let m = (5 * yil_gunu + 2) / 153;
    let g = (yil_gunu - (153 * m + 2) / 5 + 1) as u32;
    let a = if m < 10 { m + 3 } else { m - 9 } as u32;
    (cag_yili + cag * 400 + (a <= 2) as i64, a, g)
}

/// "2026-12-25" -> "25 Aralık 2026"
pub fn tarih_uzun(t: &str) -> String {
    const AY: [&str; 12] = ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];
    let p: Vec<usize> = t.split('-').filter_map(|x| x.parse().ok()).collect();
    match p[..] {
        [y, a @ 1..=12, g] => format!("{g} {} {y}", AY[a - 1]),
        _ => t.into(),
    }
}

/// "2026-12-25" -> "25.12.2026"
fn tarih_kisa(t: &str) -> String {
    t.split('-').rev().collect::<Vec<_>>().join(".")
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn tarih() {
        assert_eq!(gunden_tarih(0), (1970, 1, 1));
        assert_eq!(gunden_tarih(20812), (2026, 12, 25));
        assert_eq!(gunden_tarih(11016), (2000, 2, 29));
        assert_eq!(tarih_uzun("2026-12-25"), "25 Aralık 2026");
        assert_eq!(tarih_kisa("2026-12-25"), "25.12.2026");
    }

    #[test]
    fn rekor_yalnizca_iyilesince_yazilir() {
        let mut r = Rekorlar::default();
        assert!(r.oyun_bitti(1200, Rol::Virus, true));
        assert!(!r.oyun_bitti(1200, Rol::Mantar, false));
        assert_eq!((r.oyun, r.kazanma, r.en_iyi.as_ref().unwrap().rol), (2, 1, Rol::Virus));
        assert!(!r.seri_bitti(0, 2, Rol::Savunma), "sıfır rekor sayılmaz");
        assert!(r.savunma.is_none() && r.dogru.is_some());
    }

    #[test]
    fn eski_kayit_dosyasi_okunur() {
        let k: Kayit = serde_json::from_str(r#"{"ses":{"muzik":false},"gunluk":{"2026-12-25":{"9":17}}}"#).unwrap();
        assert!(!k.ses.muzik && k.ses.efekt);
        assert_eq!(k.gunluk["2026-12-25"][&9], 17);
    }
}
