//! Yeni sürüm denetimi. "Güncelle" düğmesi yalnızca yeni sürüm varsa görünür; bakılamazsa da görünmez.

use crate::ag::{self, Is};
use crate::arac::{self, simge};
use crate::kayit::simdi;
use crate::uygulama::{Kart, Uygulama};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

/// Microsoft Store sürümü. Mağaza kuralı 10.2.5: oyun yalnızca mağazadan güncellenir. Gemini koşulları,
/// 18 yaşından küçüklerin kullanabileceği uygulamalarda Gemini'ye izin vermediği için o ekran da yoktur.
pub const MAGAZA: bool = cfg!(feature = "magaza");
pub const GIZLILIK: &str = "https://biologist966.github.io/rustbiyoloji2204/gizlilik.html";
pub const BILDIR: &str = "https://github.com/biologist966/rustbiyoloji2204/issues";
const DEPO: &str = "https://github.com/biologist966/rustbiyoloji2204/";
const SON: &str = "https://api.github.com/repos/biologist966/rustbiyoloji2204/releases/latest";
/// Releases'ta yayımlanmamış sürümler deponun indir/ klasöründedir; `android/indir.sh` yazar.
const KLASOR: &str = "https://raw.githubusercontent.com/biologist966/rustbiyoloji2204/main/indir/surum.json";
pub const SURUM: &str = env!("CARGO_PKG_VERSION");
/// GitHub aynı internet adresinden saatte 60 soruya izin verir (okulda herkes aynı adresten çıkar).
const SAKLA: u64 = 3600;
const ARALIK: Duration = Duration::from_secs(600);
const UZANTI: &str = if cfg!(target_os = "android") { ".apk" } else { ".exe" };

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SonSurum {
    /// 1970'ten beri saniye.
    pub zaman: u64,
    pub no: String,
    /// İndirme bağlantısı; yoksa sürüm sayfası açılır.
    pub dosya: String,
}

#[derive(Default)]
pub struct Denetim {
    is: Option<Is<Option<SonSurum>>>,
    bakildi: Option<Instant>,
}

/// "v0.4.0" ya da "0.4" -> [0, 4, 0]
fn sayilar(t: &str) -> Option<[u32; 3]> {
    let mut s = [0; 3];
    let l: Vec<&str> = t.strip_prefix('v').unwrap_or(t).split('.').collect();
    if !(2..=3).contains(&l.len()) {
        return None;
    }
    for (yer, x) in s.iter_mut().zip(l) {
        *yer = x.parse().ok()?;
    }
    Some(s)
}

fn coz(v: &Value) -> Option<SonSurum> {
    let etiket = v["tag_name"].as_str()?;
    sayilar(etiket)?;
    let dosya = v["assets"].as_array().into_iter().flatten().find_map(|d| {
        let adres = d["browser_download_url"].as_str()?;
        (d["name"].as_str()?.ends_with(UZANTI) && adres.starts_with(DEPO)).then(|| adres.to_string())
    });
    Some(SonSurum { zaman: simdi(), no: etiket.trim_start_matches('v').into(), dosya: dosya.unwrap_or_default() })
}

/// indir/surum.json: {"surum":"0.4.0","tarih":"2026-12-25","apk":19201165,"exe":12553728}
fn klasorden(v: &Value) -> Option<SonSurum> {
    let no = v["surum"].as_str()?;
    sayilar(no)?;
    Some(SonSurum { zaman: simdi(), no: no.into(), dosya: format!("{DEPO}raw/main/indir/CebimdekiBiyoloji{UZANTI}") })
}

/// İkisinden büyük numaralı olan; eşitse Releases'taki.
fn yenisi(yayin: Option<SonSurum>, klasor: Option<SonSurum>) -> Option<SonSurum> {
    [klasor, yayin].into_iter().flatten().max_by_key(|s| sayilar(&s.no))
}

fn sor() -> Option<SonSurum> {
    let bak = |adres, oku: fn(&Value) -> Option<SonSurum>| match ag::getir(adres, Duration::from_secs(20)) {
        Ok((200, v)) => oku(&v),
        _ => None,
    };
    yenisi(bak(SON, coz), bak(KLASOR, klasorden))
}

impl SonSurum {
    fn yeni_mi(&self) -> bool {
        sayilar(&self.no) > sayilar(SURUM)
    }
}

impl Uygulama {
    /// Ana ekrandayken arada bir sessizce bakar; yeni sürüm varsa onu verir.
    pub fn yeni_surum(&mut self, ctx: &Context) -> Option<SonSurum> {
        let d = &mut self.guncel;
        if let Some(sonuc) = d.is.as_ref().and_then(Is::bak) {
            d.is = None;
            if sonuc.is_some() {
                self.kayit.guncel = sonuc;
                self.kayit.yaz();
            }
        }
        let taze = self.kayit.guncel.as_ref().is_some_and(|s| simdi().abs_diff(s.zaman) < SAKLA);
        if !taze && d.is.is_none() && d.bakildi.is_none_or(|b| b.elapsed() > ARALIK) {
            d.bakildi = Some(Instant::now());
            d.is = Some(Is::baslat(Self::uyandir(ctx), sor));
        }
        self.kayit.guncel.clone().filter(SonSurum::yeni_mi)
    }

    pub fn guncelle_dugmesi(&mut self, ui: &mut Ui) {
        if MAGAZA {
            return;
        }
        let Some(s) = self.yeni_surum(&ui.ctx().clone()) else { return };
        if arac::Dugme::kip("Güncelle", simge::YENILE, 0x7a4bc2, 0xffffff).alt(&format!("Yeni sürüm var: {}", s.no)).renkler(0xece2fb, 0xc3a9ea).goster(ui, &mut self.cizim).clicked() {
            self.kart = Some(Kart::Guncelle);
        }
    }

    /// Kart kapanacaksa `true`. Uygulama kendini değiştiremez: indirme bağlantısı tarayıcıda açılır.
    pub fn guncelle_karti(&mut self, ui: &mut Ui) -> bool {
        let Some(s) = &self.kayit.guncel else { return true };
        let c = &mut self.cizim;
        arac::yazi_orta(ui, "Güncelleme", arac::el(17.0), arac::VURGU);
        arac::yazi_orta(ui, "Yeni sürüm var", arac::el(32.0), arac::MUREKKEP);
        arac::yazi_orta(ui, format!("Sendeki sürüm {SURUM}, yenisi {}.", s.no), arac::el(18.0), arac::SOLUK);
        let nasil = if cfg!(target_os = "android") { "Dosya tarayıcında iner. İnince dosyaya dokunup kur." } else { "Dosya tarayıcında iner. İnince bu pencereyi kapatıp yeni dosyayı aç." };
        arac::yazi_orta(ui, nasil, arac::el(18.0), arac::SOLUK);
        if arac::Dugme::ana("Yeni sürümü indir").goster(ui, c).clicked() {
            let sayfa = format!("{DEPO}releases/latest");
            arac::baglanti_ac(ui.ctx(), if s.dosya.is_empty() { &sayfa } else { &s.dosya });
            return true;
        }
        arac::Dugme::ikinci("Vazgeç").goster(ui, c).clicked()
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use serde_json::json;

    #[test]
    fn surum_karsilastirma() {
        assert_eq!(sayilar("v0.4"), Some([0, 4, 0]));
        assert!(sayilar("0.10.0") > sayilar("v0.9.9"));
        for t in ["", "v", "1", "1.2.3.4", "v1.x", "deneme-1.2"] {
            assert_eq!(sayilar(t), None, "{t}");
        }
    }

    #[test]
    fn klasordeki_surum() {
        let k = |no: &str| klasorden(&json!({"surum": no, "tarih": "2026-12-25", "apk": 1, "exe": 2}));
        let y = |no: &str| coz(&json!({"tag_name": no, "assets": []}));
        let secilen = |a, b| yenisi(a, b).unwrap();
        assert_eq!(k("9.1.0").unwrap().dosya, format!("{DEPO}raw/main/indir/CebimdekiBiyoloji{UZANTI}"));
        assert_eq!((k("bozuk"), klasorden(&json!([])), yenisi(None, None)), (None, None, None));
        assert_eq!(secilen(None, k("9.1.0")).no, "9.1.0");
        assert_eq!(secilen(y("v9.0.0"), k("9.1.0")).no, "9.1.0");
        assert_eq!(secilen(y("v9.2.0"), k("9.1.0")).no, "9.2.0");
        assert_eq!(secilen(y("v9.1.0"), k("9.1.0")).dosya, "");
    }

    /// Gerçek depodaki dosya okunabiliyor mu: `cargo test -- --ignored`
    #[test]
    #[ignore = "internet ister"]
    fn klasordeki_gercek_dosya() {
        let (kod, v) = ag::getir(KLASOR, Duration::from_secs(20)).unwrap();
        assert_eq!(kod, 200);
        assert!(klasorden(&v).is_some());
    }

    #[test]
    fn yalnizca_kendi_deposundaki_dosya() {
        let v = |adres: &str| coz(&json!({"tag_name": "v9.0.0", "assets": [
            {"name": "kaynak.zip", "browser_download_url": format!("{DEPO}releases/download/v9.0.0/kaynak.zip")},
            {"name": format!("CebimdekiBiyoloji{UZANTI}"), "browser_download_url": adres},
        ]})).unwrap();
        let bizim = format!("{DEPO}releases/download/v9.0.0/CebimdekiBiyoloji{UZANTI}");
        assert_eq!(v(&bizim).dosya, bizim);
        assert!(v(&bizim).yeni_mi());
        assert_eq!(v("https://github.com/baska/depo/x.exe").dosya, "");
        assert_eq!(coz(&json!({"message": "Not Found"})), None);
    }
}
