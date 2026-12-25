//! Oyunun kuralları. Ekrandan bağımsızdır.
//!
//! Oyun, sırayla yazılmış bir `async` işlevdir. Ekrandan bir şey gerektiğinde (soru göstermek,
//! organ seçtirmek, efekt oynatmak) [`Adim`] bırakır ve [`Cevap`] gelene kadar bekler.
//! Ekran her karede [`Yurutucu::ilerlet`] çağırır; ayrı iş parçacığı yoktur.

use crate::beden::*;
use crate::sorular::{Soru, Zorluk, havuz};
use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use std::cell::{Ref, RefCell};
use std::collections::HashSet;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

pub const KULE: i32 = 2;
/// Yayılmanın üst sınırı (tur). Oyun normalde bütün vücut alınınca biter.
pub const SALDIRI_SINIRI: u32 = 30;
const YERLESME_SINIRI: u32 = 40;
const PUAN_ODAK: i32 = 1000;
const PUAN_YERLESME: i32 = 200;
const PUAN_YAYILMA: i32 = 400;
const PUAN_KORUMA: i32 = 100;
/// Oyuncunun katılmadığı sorularda izleme süresi.
pub const IZLEME_SURESI: f32 = 6.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ayar {
    pub sinif: Vec<u8>,
    /// `None`: karışık.
    pub zorluk: Option<Zorluk>,
    /// Boşsa bütün konular.
    pub konu: Vec<String>,
    pub grup: usize,
    pub sure: f32,
    pub savunma: bool,
    pub mutasyon: bool,
}

impl Default for Ayar {
    fn default() -> Self {
        Ayar { sinif: vec![10], zorluk: None, konu: vec![], grup: 3, sure: 15.0, savunma: false, mutasyon: false }
    }
}

impl Ayar {
    /// Elle bozulmuş ya da eski bir ayar dosyası oyunu kilitlemesin.
    pub fn duzelt(mut self) -> Self {
        self.sinif.retain(|s| (9..=11).contains(s));
        self.sinif.sort();
        self.sinif.dedup();
        if self.sinif.is_empty() {
            self.sinif = vec![10];
        }
        self.grup = self.grup.clamp(2, 4);
        if ![10.0, 15.0, 20.0, 30.0].contains(&self.sure) {
            self.sure = 15.0;
        }
        self.konu_ayikla();
        self
    }

    /// Seçili sınıflarda olmayan konuları bırakır.
    pub fn konu_ayikla(&mut self) {
        let sinif = &self.sinif;
        self.konu.retain(|k| havuz().iter().any(|q| sinif.contains(&q.sinif) && &q.konu == k));
    }

    fn sinif_konu(&self, q: &Soru) -> bool {
        self.sinif.contains(&q.sinif) && (self.konu.is_empty() || self.konu.contains(&q.konu))
    }

    pub fn uygun(&self, q: &Soru) -> bool {
        self.sinif_konu(q) && self.zorluk.is_none_or(|z| z == q.zorluk)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Faz {
    Baslangic,
    Yerlesme,
    Yayilma,
    Seri,
}

#[derive(Clone, Copy, Debug)]
pub struct Odak {
    pub bolge: Bolge,
    pub can: i32,
}

#[derive(Clone, Debug)]
pub struct Yanlis {
    pub soru: &'static Soru,
    pub secilen: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct DurumYazisi {
    pub rol: Option<Rol>,
    pub baslik: String,
    pub alt: String,
}

/// Oyunun o anki hâli; ekran bunu okuyup çizer.
#[derive(Clone, Debug)]
pub struct Durum {
    pub ayar: Ayar,
    pub ben: Rol,
    pub oyuncular: Vec<Rol>,
    pub faz: Faz,
    pub sahip: [Option<Rol>; BOLGE_SAYISI],
    pub deger: [i32; BOLGE_SAYISI],
    pub odak: [Option<Odak>; 4],
    pub elendi: [bool; 4],
    pub hamle: u32,
    pub tur: u32,
    pub seri: u32,
    /// Seri modunda oyuncunun toplam doğru sayısı.
    pub dogru: u32,
    pub yanlis: Vec<Yanlis>,
    pub yazi: DurumYazisi,
    /// Tek kullanımlık mutasyonunu kullanan roller.
    mut_kullandi: [bool; 4],
    /// Savunma Hücrelerinin tanıdığı mikroplar.
    bellek: [bool; 4],
    kullanilan: HashSet<&'static str>,
}

impl Durum {
    fn yeni(ayar: Ayar, ben: Rol, oyuncular: Vec<Rol>, faz: Faz) -> Self {
        Durum {
            ayar,
            ben,
            oyuncular,
            faz,
            sahip: [None; BOLGE_SAYISI],
            deger: [0; BOLGE_SAYISI],
            odak: [None; 4],
            elendi: [false; 4],
            hamle: 0,
            tur: 0,
            seri: 0,
            dogru: 0,
            yanlis: vec![],
            yazi: DurumYazisi { rol: None, baslik: String::new(), alt: String::new() },
            mut_kullandi: [false; 4],
            bellek: [false; 4],
            kullanilan: HashSet::new(),
        }
    }

    pub fn bolgeleri(&self, p: Rol) -> Vec<Bolge> {
        (0..BOLGE_SAYISI).filter(|&i| self.sahip[i] == Some(p)).collect()
    }
    pub fn puan(&self, p: Rol) -> i32 {
        self.bolgeleri(p).iter().map(|&i| self.deger[i]).sum()
    }
    pub fn odak_mi(&self, id: Bolge) -> Option<Odak> {
        self.sahip[id].and_then(|p| self.odak[p as usize]).filter(|o| o.bolge == id)
    }
    fn bos(&self) -> Vec<Bolge> {
        (0..BOLGE_SAYISI).filter(|&i| self.sahip[i].is_none()).collect()
    }
    fn canli(&self) -> Vec<Rol> {
        self.oyuncular.iter().copied().filter(|&p| !self.elendi[p as usize]).collect()
    }
    fn komsu_mu(&self, p: Rol, id: Bolge) -> bool {
        BOLGELER[id].komsu.iter().any(|&k| self.sahip[k] == Some(p))
    }
    /// Bütün organlar tek grubunsa o grup.
    pub fn tum_vucut(&self) -> Option<Rol> {
        self.sahip[0].filter(|&p| self.sahip.iter().all(|&s| s == Some(p)))
    }
    /// Boş organ kaldıkça yalnızca boş organlara yayılınır.
    fn hedefler(&self, p: Rol) -> Vec<Bolge> {
        let bos_var = !self.bos().is_empty();
        (0..BOLGE_SAYISI)
            .filter(|&id| self.sahip[id] != Some(p) && self.komsu_mu(p, id))
            .filter(|&id| if bos_var { self.sahip[id].is_none() } else { true })
            .collect()
    }
    fn mut_var(&self, p: Rol) -> bool {
        self.ayar.mutasyon && self.faz != Faz::Seri && !self.mut_kullandi[p as usize]
    }
    /// Bağışıklık belleği eşit karşılaşmayı Savunma'ya kazandırır mı?
    fn bellek_kazanir(&self, a: Rol, b: Rol) -> bool {
        self.ayar.mutasyon
            && self.faz != Faz::Seri
            && ((a == Rol::Savunma && self.bellek[b as usize]) || (b == Rol::Savunma && self.bellek[a as usize]))
    }
    fn duello_kazanan(&self, sal: Rol, sav: Rol, s: &Skor) -> Rol {
        if s.sal.dogru != s.sav.dogru {
            return if s.sal.dogru > s.sav.dogru { sal } else { sav };
        }
        if s.sal.dogru == 0 {
            sav
        } else if self.bellek_kazanir(sal, sav) {
            Rol::Savunma
        } else if s.sal.sure < s.sav.sure {
            sal
        } else {
            sav
        }
    }
    /// Kazanandan sonuncuya: bütün vücudu alan, sonra puan sırası.
    pub fn siralama(&self) -> Vec<Rol> {
        let tam = self.tum_vucut();
        let mut l = self.oyuncular.clone();
        l.sort_by_key(|&p| (Some(p) != tam, -self.puan(p)));
        l
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Taraf {
    pub dogru: u32,
    pub sure: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Skor {
    pub sal: Taraf,
    pub sav: Taraf,
}

#[derive(Clone, Copy, Debug)]
pub struct GrupCevabi {
    pub rol: Rol,
    pub dogru: bool,
    /// `None`: süre doldu.
    pub sure: Option<f32>,
}

impl GrupCevabi {
    pub fn gecerli(&self) -> bool {
        self.dogru && self.sure.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct SoruTuru {
    pub soru: &'static Soru,
    /// Ekrandaki seçenek sırası.
    pub sira: [usize; 4],
    pub ben_var: bool,
    pub botlar: Vec<GrupCevabi>,
    pub ust: String,
    pub baslik: String,
    pub karsilasma: Option<(Rol, Rol)>,
    pub okuma: f32,
    pub sure: f32,
}

#[derive(Clone, Debug)]
pub struct SoruSonucu {
    pub ikon: Option<Rol>,
    pub baslik: String,
    pub alt: String,
    pub cevaplar: Vec<GrupCevabi>,
    pub dugme: &'static str,
}

/// Oyunun ekrandan istediği iş.
#[derive(Clone, Debug)]
pub enum Adim {
    /// Kart: "Tamam" beklenir.
    Duyuru { ust: &'static str, baslik: String, metin: String, liste: Vec<(Rol, String)> },
    Bekle(f32),
    /// Kısa süre görünen büyük bildirim.
    Bildir(Rol, String),
    /// Cevap: [`Cevap::Secenek`].
    Soru(Box<SoruTuru>),
    /// Sorunun sonucu: "Devam" beklenir.
    Sonuc(SoruSonucu),
    /// Cevap: [`Cevap::Bolge`]; `spor` doluysa [`Cevap::SporBolge`] de olabilir.
    Sec { hedef: Vec<Bolge>, spor: Vec<Bolge> },
    /// Cevap: [`Cevap::Evet`].
    MutasyonSor(Rol),
    Ok { rol: Rol, a: Nokta, b: Nokta },
    Ucus { rol: Rol, a: Nokta, b: Nokta, adet: usize },
    Dalga { rol: Rol, id: Bolge, kaynak: Nokta },
}

#[derive(Clone, Copy, Debug)]
pub enum Cevap {
    Tamam,
    /// Seçilen seçenek (soru dosyasındaki sırası) ve saniye.
    Secenek(Option<(usize, f32)>),
    Bolge(Bolge),
    /// Spor yayılımı kullanılarak seçilen organ.
    SporBolge(Bolge),
    Evet(bool),
}

/// Beklenmeden oynatılan efektler.
#[derive(Clone, Debug)]
pub enum Efekt {
    Ses(crate::ses::Tur),
    Halka { yer: Nokta, renk: u32, buyuk: f32 },
    Yazi { yer: Nokta, yazi: String, renk: u32 },
    Parla(Bolge),
    MutasyonKarti { rol: Rol, ek: String },
}

/// Oyun ile ekranın ortak masası.
pub struct Masa {
    durum: RefCell<Durum>,
    rng: RefCell<StdRng>,
    istek: RefCell<Option<Adim>>,
    cevap: RefCell<Option<Cevap>>,
    efektler: RefCell<Vec<Efekt>>,
}

pub struct Yurutucu {
    pub masa: Rc<Masa>,
    is: Pin<Box<dyn Future<Output = ()>>>,
    bitti: bool,
}

impl Yurutucu {
    fn kur(durum: Durum, tohum: u64, akis: impl FnOnce(Rc<Masa>) -> Pin<Box<dyn Future<Output = ()>>>) -> Self {
        let masa = Rc::new(Masa {
            durum: RefCell::new(durum),
            rng: RefCell::new(StdRng::seed_from_u64(tohum)),
            istek: RefCell::new(None),
            cevap: RefCell::new(None),
            efektler: RefCell::new(vec![]),
        });
        Yurutucu { is: akis(masa.clone()), masa, bitti: false }
    }

    /// Tek cihazda oyun: diğer grupları bilgisayar oynar.
    pub fn oyun(ayar: Ayar, ben: Rol, tohum: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(tohum ^ 0x5eed);
        let mut rakip: Vec<Rol> = Rol::HEPSI.into_iter().filter(|&r| r != ben && r != Rol::Savunma).collect();
        rakip.shuffle(&mut rng);
        if ben != Rol::Savunma {
            rakip.insert(0, Rol::Savunma);
        }
        rakip.truncate(ayar.grup - 1);
        rakip.push(ben);
        rakip.shuffle(&mut rng);
        Self::kur(Durum::yeni(ayar, ben, rakip, Faz::Baslangic), tohum, |m| Box::pin(oyun_akisi(m)))
    }

    /// Seri modu: tek kişi, bota karşı; ilk yenilgide biter.
    pub fn seri(ayar: Ayar, ben: Rol, tohum: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(tohum ^ 0x5eed);
        let bot = if ben == Rol::Savunma {
            *[Rol::Virus, Rol::Bakteri, Rol::Mantar].choose(&mut rng).unwrap()
        } else {
            Rol::Savunma
        };
        Self::kur(Durum::yeni(ayar, ben, vec![ben, bot], Faz::Seri), tohum, move |m| Box::pin(seri_akisi(m, bot)))
    }

    pub fn durum(&self) -> Ref<'_, Durum> {
        self.masa.durum.borrow()
    }

    pub fn cevapla(&self, c: Cevap) {
        *self.masa.cevap.borrow_mut() = Some(c);
    }

    pub fn efektler(&self) -> Vec<Efekt> {
        std::mem::take(&mut *self.masa.efektler.borrow_mut())
    }

    /// Oyunu bir sonraki isteğe kadar yürütür. Cevap bekliyorsa ya da bittiyse `None`.
    pub fn ilerlet(&mut self) -> Option<Adim> {
        if !self.bitti {
            let mut cx = Context::from_waker(Waker::noop());
            self.bitti = self.is.as_mut().poll(&mut cx).is_ready();
        }
        self.masa.istek.borrow_mut().take()
    }

    pub fn bitti(&self) -> bool {
        self.bitti
    }
}

// Not: `RefCell` ödünçleri hiçbir zaman bir `.await` boyunca tutulmaz.
impl Masa {
    fn d(&self) -> Ref<'_, Durum> {
        self.durum.borrow()
    }
    fn degistir<T>(&self, f: impl FnOnce(&mut Durum) -> T) -> T {
        f(&mut self.durum.borrow_mut())
    }

    async fn iste(&self, a: Adim) -> Cevap {
        *self.cevap.borrow_mut() = None;
        *self.istek.borrow_mut() = Some(a);
        poll_fn(|_| match self.cevap.borrow_mut().take() {
            Some(c) => Poll::Ready(c),
            None => Poll::Pending,
        })
        .await
    }
    async fn bekle(&self, sn: f32) {
        self.iste(Adim::Bekle(sn)).await;
    }
    async fn bildir(&self, p: Rol, yazi: impl Into<String>) {
        self.ses(crate::ses::Tur::Sira);
        self.iste(Adim::Bildir(p, yazi.into())).await;
    }
    async fn duyuru(&self, ust: &'static str, baslik: &str, metin: String, liste: Vec<(Rol, String)>) {
        self.iste(Adim::Duyuru { ust, baslik: baslik.into(), metin, liste }).await;
    }
    fn efekt(&self, e: Efekt) {
        self.efektler.borrow_mut().push(e);
    }
    fn ses(&self, t: crate::ses::Tur) {
        self.efekt(Efekt::Ses(t));
    }
    fn yaz(&self, rol: impl Into<Option<Rol>>, baslik: impl Into<String>, alt: impl Into<String>) {
        let yazi = DurumYazisi { rol: rol.into(), baslik: baslik.into(), alt: alt.into() };
        self.degistir(|d| d.yazi = yazi);
    }
    fn sec<T: Clone>(&self, l: &[T]) -> Option<T> {
        l.choose(&mut *self.rng.borrow_mut()).cloned()
    }
    fn sans(&self, p: f64) -> bool {
        self.rng.borrow_mut().random_bool(p)
    }

    /// Yayılmanın geldiği yer: komşu organlarından biri.
    fn kaynak(&self, p: Rol, id: Bolge) -> Nokta {
        let k: Vec<_> = BOLGELER[id].komsu.iter().copied().filter(|&k| self.d().sahip[k] == Some(p)).collect();
        BOLGELER[self.sec(&k).unwrap_or(id)].merkez
    }

    fn en_yakin_bos(&self, p: Rol) -> Option<Bolge> {
        let aday = {
            let d = self.d();
            let bos = d.bos();
            let bitisik: Vec<_> = bos.iter().copied().filter(|&i| d.komsu_mu(p, i)).collect();
            let aday = if bitisik.is_empty() { bos } else { bitisik };
            let uzak = mesafe(d.odak[p as usize]?.bolge);
            let en = aday.iter().map(|&i| uzak[i]).min()?;
            aday.into_iter().filter(|&i| uzak[i] == en).collect::<Vec<_>>()
        };
        self.sec(&aday)
    }

    // ---- Harita işlemleri ----

    async fn yerles(&self, p: Rol, id: Bolge, deger: i32, kaynak: Option<Nokta>) {
        let hedef = BOLGELER[id].merkez;
        self.ses(crate::ses::Tur::Yerles);
        if let Some(a) = kaynak {
            self.iste(Adim::Ucus { rol: p, a, b: hedef, adet: 9 }).await;
        }
        self.efekt(Efekt::Parla(id));
        self.efekt(Efekt::Halka { yer: hedef, renk: p.renk().0, buyuk: 50.0 });
        self.iste(Adim::Dalga { rol: p, id, kaynak: kaynak.unwrap_or(hedef) }).await;
        self.degistir(|d| {
            d.sahip[id] = Some(p);
            d.deger[id] = deger;
        });
        self.efekt(Efekt::Yazi { yer: hedef, yazi: format!("+{deger}"), renk: p.renk().1 });
        self.bekle(0.25).await;
    }

    async fn hasar(&self, id: Bolge, p: Rol) {
        let yer = BOLGELER[id].merkez;
        self.ses(crate::ses::Tur::Vurus);
        self.iste(Adim::Ucus { rol: p, a: self.kaynak(p, id), b: yer, adet: 5 }).await;
        self.efekt(Efekt::Halka { yer, renk: 0xff5d73, buyuk: 34.0 });
        self.efekt(Efekt::Yazi { yer, yazi: "−1 direnç".into(), renk: 0xd9362f });
        self.bekle(0.5).await;
    }

    async fn koru(&self, id: Bolge, p: Rol) {
        let yer = BOLGELER[id].merkez;
        self.ses(crate::ses::Tur::Dogru);
        self.efekt(Efekt::Halka { yer, renk: p.renk().0, buyuk: 40.0 });
        self.efekt(Efekt::Yazi { yer, yazi: format!("+{PUAN_KORUMA}"), renk: p.renk().1 });
        self.efekt(Efekt::Parla(id));
        self.bekle(0.5).await;
    }

    fn mut_kullan(&self, p: Rol, ek: impl Into<String>) {
        self.degistir(|d| d.mut_kullandi[p as usize] = true);
        self.mut_karti(p, ek);
    }
    fn mut_karti(&self, rol: Rol, ek: impl Into<String>) {
        self.ses(crate::ses::Tur::Yerles);
        self.efekt(Efekt::MutasyonKarti { rol, ek: ek.into() });
    }

    // ---- Sorular ----

    fn soru_sec(&self, bolge: Option<Bolge>) -> &'static Soru {
        let l: Vec<&'static Soru> = self.degistir(|d| {
            let ayar = d.ayar.clone();
            let ara = |kul: &HashSet<&str>, f: &dyn Fn(&Soru) -> bool| -> Vec<&'static Soru> {
                havuz().iter().filter(|q| !kul.contains(q.id.as_str()) && f(q)).collect()
            };
            // Önce organın konusu, sonra ayarlara uyan her soru
            if let Some(b) = bolge {
                let l = ara(&d.kullanilan, &|q| ayar.uygun(q) && BOLGELER[b].havuz.contains(&q.bolge.as_str()));
                if !l.is_empty() {
                    return l;
                }
            }
            let mut l = ara(&d.kullanilan, &|q| ayar.uygun(q));
            // Sorular bittiyse önce zorluk gevşer; konu seçiliyse konu dışına çıkılmaz, sorular yeniden kullanılır
            if l.is_empty() {
                l = ara(&d.kullanilan, &|q| ayar.sinif_konu(q));
            }
            if l.is_empty() {
                d.kullanilan.clear();
                l = ara(&d.kullanilan, &|q| ayar.uygun(q));
            }
            if l.is_empty() {
                l = ara(&d.kullanilan, &|q| ayar.sinif_konu(q));
            }
            l
        });
        let q = self.sec(&l).expect("ayarlar en az bir soru içermeli");
        self.degistir(|d| d.kullanilan.insert(&q.id));
        q
    }

    fn bot_cevap(&self, p: Rol, q: &Soru) -> GrupCevabi {
        let (g, sinir) = {
            let d = self.d();
            // Seri modunda bot her galibiyetle güçlenir
            (if d.faz == Faz::Seri { d.seri.min(12) as f64 } else { 0.0 }, d.ayar.sure)
        };
        let dogru = self.sans((q.zorluk.bot_dogru() + g * 0.03).min(0.93));
        let r: f32 = self.rng.borrow_mut().random();
        let sure = onda(1.4 + r * (0.9 - g as f32 * 0.04) * sinir);
        GrupCevabi { rol: p, dogru, sure: (sure <= sinir).then_some(sure) }
    }

    /// Soruyu gösterir, cevapları toplar. Hızlı doğrudan başlayarak sıralı döner.
    async fn soru_sor(&self, katilan: &[Rol], bolge: Option<Bolge>, baslik: String, karsilasma: Option<(Rol, Rol)>) -> Vec<GrupCevabi> {
        let q = self.soru_sec(bolge);
        let (ben, sure) = { let d = self.d(); (d.ben, d.ayar.sure) };
        let mut sira = [0, 1, 2, 3];
        sira.shuffle(&mut *self.rng.borrow_mut());
        let botlar: Vec<_> = katilan.iter().filter(|&&p| p != ben).map(|&p| self.bot_cevap(p, q)).collect();
        let ben_var = katilan.contains(&ben);
        let etiket = format!("{}. sınıf · {} · {}", q.sinif, q.zorluk.ad(), q.konu);
        let tur = SoruTuru {
            soru: q,
            sira,
            ben_var,
            botlar: botlar.clone(),
            ust: bolge.map_or(etiket.clone(), |b| format!("{} · {etiket}", BOLGELER[b].ad)),
            baslik,
            karsilasma,
            okuma: (1.2 + q.soru.split_whitespace().count() as f32 * 0.22).min(4.0),
            sure: if ben_var { sure } else { IZLEME_SURESI },
        };
        let cevap = self.iste(Adim::Soru(Box::new(tur))).await;
        let mut hepsi = botlar;
        if ben_var {
            let secim = match cevap {
                Cevap::Secenek(s) => s,
                _ => None,
            };
            let dogru = secim.is_some_and(|(k, _)| k == q.dogru);
            hepsi.insert(0, GrupCevabi { rol: ben, dogru, sure: secim.map(|(_, s)| onda(s)) });
            if !dogru {
                self.degistir(|d| d.yanlis.push(Yanlis { soru: q, secilen: secim.map(|(k, _)| k) }));
            }
            self.ses(if dogru { crate::ses::Tur::Dogru } else { crate::ses::Tur::Yanlis });
        }
        let anahtar = |x: &GrupCevabi| if x.gecerli() { x.sure.unwrap() } else { 100.0 + x.sure.unwrap_or(50.0) };
        hepsi.sort_by(|a, b| anahtar(a).total_cmp(&anahtar(b)));
        hepsi
    }

    async fn sonuc(&self, s: SoruSonucu) {
        self.iste(Adim::Sonuc(s)).await;
    }

    // ---- Karşılaşma ----

    /// Çok doğru bilen kazanır; eşitlikte toplam süresi az olan, ikisi de bilemezse savunan.
    async fn duello(&self, sal: Rol, sav: Rol, id: Bolge, adet: u32) -> (Rol, Skor) {
        let ben = self.d().ben;
        let mut skor = Skor::default();
        if sal != ben && sav != ben {
            // İki bilgisayar grubu arasındaki karşılaşma hızlıca sonuçlanır
            self.yaz(
                sal,
                format!("{} ile {} {} için karşılaşıyor", sal.ad(), sav.ad(), BOLGELER[id].ad),
                if adet > 1 { format!("{adet} soruluk karşılaşma") } else { "Hızlı doğru bilen alır".into() },
            );
            for _ in 0..adet {
                let q = self.soru_sec(Some(id));
                let c = [self.bot_cevap(sal, q), self.bot_cevap(sav, q)];
                self.say(&mut skor, sal, &c);
            }
            self.bekle(1.2).await;
        } else {
            self.bildir(sav, format!("{} için karşılaşma!", BOLGELER[id].ad)).await;
            for no in 1..=adet {
                let baslik = if adet > 1 {
                    format!("Karşılaşma · {no}. soru ({}–{})", skor.sal.dogru, skor.sav.dogru)
                } else {
                    format!("{}: hızlı doğru bilen alır", BOLGELER[id].ad)
                };
                let cevaplar = self.soru_sor(&[sal, sav], Some(id), baslik, Some((sal, sav))).await;
                self.say(&mut skor, sal, &cevaplar);
                let belli = skor.sal.dogru.abs_diff(skor.sav.dogru) > adet - no;
                let s = self.duello_sonucu(sal, sav, &skor, no, adet, belli || no == adet, cevaplar);
                self.sonuc(s).await;
                if belli {
                    break;
                }
            }
        }
        let kazanan = self.d().duello_kazanan(sal, sav, &skor);
        (kazanan, skor)
    }

    fn say(&self, skor: &mut Skor, sal: Rol, cevaplar: &[GrupCevabi]) {
        let sinir = self.d().ayar.sure;
        for c in cevaplar {
            let t = if c.rol == sal { &mut skor.sal } else { &mut skor.sav };
            t.dogru += c.gecerli() as u32;
            t.sure += if c.gecerli() { c.sure.unwrap() } else { sinir };
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn duello_sonucu(&self, a: Rol, b: Rol, s: &Skor, no: u32, adet: u32, bitiyor: bool, cevaplar: Vec<GrupCevabi>) -> SoruSonucu {
        let d = self.d();
        let (da, db) = (s.sal.dogru, s.sav.dogru);
        let baslik = format!("{} {da} – {db} {}", a.ad(), b.ad());
        if !bitiyor {
            return SoruSonucu {
                ikon: Some(if da >= db { a } else { b }),
                baslik,
                alt: format!("{no}. soru bitti. {adet} soruda daha çok doğru bilen kazanır, eşitlikte daha hızlı olan."),
                cevaplar,
                dugme: "Sonraki soru",
            };
        }
        let kaz = d.duello_kazanan(a, b, s);
        let kad = d.adi(kaz);
        let alt = if da == db && da > 0 && d.bellek_kazanir(a, b) {
            "İkiniz de doğru bildiniz; Savunma Hücreleri bu mikrobu tanıyor (bağışıklık belleği) ve kazandı.".into()
        } else if adet == 1 {
            if da + db == 0 {
                "İkisi de bilemedi; organ sahibinde kalıyor.".into()
            } else {
                format!(
                    "{kad} {}; organ {}.",
                    if da > 0 && db > 0 { "daha hızlı doğru bildi" } else { "doğru bildi" },
                    if kaz == a { "el değiştiriyor" } else { "sahibinde kalıyor" }
                )
            }
        } else {
            format!("{kad} karşılaşmayı kazandı{}.", if da == db && da > 0 { ": doğru sayısı eşit, daha hızlıydı" } else { "" })
        };
        SoruSonucu { ikon: Some(kaz), baslik, alt, cevaplar, dugme: "Haritada gör" }
    }
}

impl Durum {
    /// Rol adı; oyuncunun kendi grubunda "(sen)" eklenir.
    pub fn adi(&self, p: Rol) -> String {
        if p == self.ben { format!("{} (sen)", p.ad()) } else { p.ad().into() }
    }
}

fn onda(x: f32) -> f32 {
    (x * 10.0).round() / 10.0
}

/// Önce doğru bilenler, sonra yanlış bilenler, en son cevap vermeyenler; her biri hız sırasıyla.
fn yayilma_sirasi(l: &[GrupCevabi]) -> Vec<Rol> {
    let mut l = l.to_vec();
    let grup = |x: &GrupCevabi| if x.gecerli() { 0 } else if x.sure.is_some() { 1 } else { 2 };
    l.sort_by(|a, b| grup(a).cmp(&grup(b)).then(a.sure.unwrap_or(99.0).total_cmp(&b.sure.unwrap_or(99.0))));
    l.into_iter().map(|x| x.rol).collect()
}

fn sirali_adlar(l: &[Rol]) -> String {
    l.iter().enumerate().map(|(i, p)| format!("{}. {}", i + 1, p.ad())).collect::<Vec<_>>().join(", ")
}

async fn oyun_akisi(m: Rc<Masa>) {
    let oyuncular = m.d().oyuncular.clone();
    let mut yerler = uclar(oyuncular.len()).to_vec();
    yerler.shuffle(&mut *m.rng.borrow_mut());
    m.degistir(|d| {
        for (&p, &bolge) in oyuncular.iter().zip(&yerler) {
            d.odak[p as usize] = Some(Odak { bolge, can: KULE });
        }
    });
    let liste = oyuncular.iter().zip(&yerler).map(|(&p, &b)| (p, format!("{}: {}", m.d().adi(p), BOLGELER[b].ad))).collect();
    m.duyuru(
        "1. evre",
        "Başlangıç",
        format!("Her grup vücudun bir ucundan başlıyor. Başlangıç bölgesi {PUAN_ODAK} puan değerinde."),
        liste,
    )
    .await;
    for (&p, &b) in oyuncular.iter().zip(&yerler) {
        m.yaz(p, format!("{} {} bölgesinden giriyor", p.ad(), BOLGELER[b].ad), "Başlangıç bölgesi");
        m.yerles(p, b, PUAN_ODAK, None).await;
    }
    m.duyuru("2. evre", "Yerleşme", "Herkese aynı soru gelir. Doğru bilen gruplar hız sırasıyla, kendiliğinden yanlarındaki boş organa yerleşir; yanlarında boş organ kalmadıysa vücudun başka bir boş yerine. Vücutta boş organ kalmayınca karşılaşmalar başlar.".into(), vec![]).await;
    m.degistir(|d| d.faz = Faz::Yerlesme);
    while yerlesme_turu(&m).await {}

    m.degistir(|d| d.faz = Faz::Yayilma);
    let savunma = m.d().ayar.savunma;
    m.duyuru("3. evre", "Yayılma", format!(
        "Vücut doldu, karşılaşmalar başlıyor! Bütün vücudu ele geçiren grup kazanır. Her turda önce bir sıra sorusu gelir. Sonra herkes sırayla komşu bir rakip organı seçer: önce doğru bilenler hız sırasıyla, sonra yanlış bilenler. {} Senden önce sıralanan grubun organını seçemezsin. Bir başlangıç bölgesi {KULE} kez kaybedilirse düşer ve o grubun bütün organları karşı gruba geçer. {SALDIRI_SINIRI} turda kimse bütün vücudu alamazsa en çok puanı toplayan kazanır.",
        if savunma { "Organın sahibiyle 3 soruluk karşılaşma yapılır." } else { "Organın sahibiyle aynı soruyu cevaplarsınız; hızlı doğru bilen organı alır." }
    ), vec![]).await;
    while yayilma_turu(&m).await {}
}

async fn yerlesme_turu(m: &Masa) -> bool {
    let katilan = m.d().canli();
    if m.d().bos().is_empty() || m.d().tur >= YERLESME_SINIRI {
        return false;
    }
    m.degistir(|d| d.tur += 1);
    m.yaz(None, "Soru geliyor", "Doğru bilenler hız sırasıyla en yakın organa yerleşecek.");
    m.bekle(0.5).await;
    let cevaplar = m.soru_sor(&katilan, None, "Doğru bilen yerleşir".into(), None).await;
    let sira: Vec<Rol> = cevaplar.iter().filter(|c| c.gecerli()).map(|c| c.rol).collect();
    let (baslik, alt) = if sira.is_empty() {
        ("Kimse doğru cevap veremedi".into(), "Yeni bir soru gelecek.")
    } else {
        (sirali_adlar(&sira), "Bu sırayla en yakın boş organa yerleşecekler.")
    };
    m.sonuc(SoruSonucu { ikon: sira.first().copied(), baslik, alt: alt.into(), cevaplar, dugme: "Haritada gör" }).await;
    for p in sira {
        let Some(id) = m.en_yakin_bos(p) else { break };
        let (bitisik, kalan) = { let d = m.d(); (d.komsu_mu(p, id), d.bos().len() - 1) };
        m.yaz(
            p,
            format!("{} {} bölgesine yerleşiyor", p.ad(), BOLGELER[id].ad),
            if bitisik { format!("Boş organ kaldı: {kalan}") } else { "Yanında boş organ kalmadığı için vücudun başka bir yerine yerleşti.".into() },
        );
        m.yerles(p, id, PUAN_YERLESME, Some(m.kaynak(p, id))).await;
    }
    !m.d().bos().is_empty()
}

async fn yayilma_turu(m: &Masa) -> bool {
    let katilan: Vec<Rol> = {
        let d = m.d();
        if d.canli().len() <= 1 || d.tum_vucut().is_some() || d.hamle >= SALDIRI_SINIRI {
            return false;
        }
        d.canli().into_iter().filter(|&p| !d.hedefler(p).is_empty()).collect()
    };
    if katilan.is_empty() {
        return false;
    }
    m.degistir(|d| d.hamle += 1);
    m.yaz(None, "Sıra sorusu geliyor", "Herkes sırayla saldıracak: önce doğru bilenler hız sırasıyla, sonra yanlış bilenler.");
    m.bekle(0.5).await;
    let cevaplar = m.soru_sor(&katilan, None, "Sıra sorusu: hızlı doğru bilen önce saldırır".into(), None).await;
    let sira = yayilma_sirasi(&cevaplar);
    let alt = if cevaplar.iter().any(|c| c.gecerli()) {
        "Önce doğru bilenler hız sırasıyla, sonra yanlış bilenler saldırır. Senden önce sıralanan grubun organını seçemezsin."
    } else {
        "Kimse doğru bilemedi; herkes cevap hızına göre sırayla saldırır."
    };
    m.sonuc(SoruSonucu { ikon: sira.first().copied(), baslik: format!("Saldırı sırası: {}", sirali_adlar(&sira)), alt: alt.into(), cevaplar, dugme: "Haritada gör" }).await;

    for (i, &p) in sira.iter().enumerate() {
        if m.d().elendi[p as usize] {
            continue;
        }
        saldiri(m, p, i, &sira[..i]).await;
        if m.d().tum_vucut().is_some() {
            return false;
        }
    }
    m.d().canli().len() > 1
}

/// Bir grubun sırası: hedef seçer, organın sahibiyle karşılaşır. `onde`: bu turda önce sıralananlar.
async fn saldiri(m: &Masa, p: Rol, sirasi: usize, onde: &[Rol]) {
    let (mut hedef, spor, ben, savunma) = {
        let d = m.d();
        let secilir = |id: Bolge| d.sahip[id].is_none_or(|s| !onde.contains(&s));
        let hedef: Vec<_> = d.hedefler(p).into_iter().filter(|&id| secilir(id)).collect();
        let bos_var = !d.bos().is_empty();
        // Spor yayılımı: komşu olsun olmasın, seçilebilecek her organ
        let spor: Vec<_> = if p == Rol::Mantar && d.mut_var(p) {
            (0..BOLGE_SAYISI).filter(|&id| d.sahip[id] != Some(p) && secilir(id) && (!bos_var || d.sahip[id].is_none())).collect()
        } else {
            vec![]
        };
        (hedef, spor, d.ben, d.ayar.savunma)
    };
    const SPOR_YAZISI: &str = "uzak bir organa ulaştı";
    let mut spor = spor;
    if hedef.is_empty() && !spor.is_empty() {
        m.mut_kullan(p, SPOR_YAZISI);
        hedef = std::mem::take(&mut spor);
    }
    if hedef.is_empty() {
        m.yaz(p, format!("{} yayılamıyor", p.ad()), "Komşusunda seçebileceği organ yok.");
        m.bekle(1.0).await;
        return;
    }
    m.bildir(p, if p == ben { "Sıra sende!".into() } else { format!("Sıra {} grubunda", p.ad()) }).await;

    let id = if p == ben {
        let alt = format!(
            "{}{}",
            if spor.is_empty() { "" } else { "İstersen spor yayılımını kullanıp uzak bir organı seçebilirsin. " },
            if savunma { "Parlayan bir organa dokun. Organın sahibiyle 3 soruluk karşılaşma olur." } else { "Parlayan bir organa dokun. Organın sahibiyle aynı soruyu cevaplarsınız; hızlı doğru bilen alır." }
        );
        m.yaz(p, "Hedefini seç", alt);
        match m.iste(Adim::Sec { hedef: hedef.clone(), spor: spor.clone() }).await {
            Cevap::Bolge(id) if hedef.contains(&id) => id,
            Cevap::SporBolge(id) if spor.contains(&id) => {
                m.mut_kullan(p, SPOR_YAZISI);
                id
            }
            _ => hedef[0],
        }
    } else {
        m.yaz(p, format!("{} hedef seçiyor…", p.ad()), format!("{}. sırada", sirasi + 1));
        m.bekle(0.8).await;
        if !spor.is_empty() && m.sans(0.3) {
            m.mut_kullan(p, SPOR_YAZISI);
            hedef = spor;
        }
        let (bos, normal): (Vec<_>, Vec<_>) = {
            let d = m.d();
            (
                hedef.iter().copied().filter(|&x| d.sahip[x].is_none()).collect(),
                hedef.iter().copied().filter(|&x| d.sahip[x].is_some() && d.odak_mi(x).is_none()).collect(),
            )
        };
        let l = if !bos.is_empty() {
            bos
        } else if !normal.is_empty() && m.sans(0.75) {
            normal
        } else {
            hedef
        };
        m.sec(&l).unwrap()
    };

    let kaynak = m.kaynak(p, id);
    m.iste(Adim::Ok { rol: p, a: kaynak, b: BOLGELER[id].merkez }).await;
    let organ = BOLGELER[id].ad;
    let sahibi = m.d().sahip[id];
    let Some(sahibi) = sahibi else {
        m.yaz(p, format!("{} {organ} bölgesine yerleşiyor", p.ad()), format!("Boş organ, {PUAN_YERLESME} puan"));
        m.yerles(p, id, PUAN_YERLESME, Some(kaynak)).await;
        return;
    };

    let adet = if savunma { 3 } else { 1 };
    let (mut kazanan, mut skor) = m.duello(p, sahibi, id, adet).await;
    // Virüs kaybettiyse ve mutasyonu duruyorsa bir kez yeniden oynayabilir
    let kaybeden = if kazanan == p { sahibi } else { p };
    if kaybeden == Rol::Virus && m.d().mut_var(Rol::Virus) {
        let kullan = kaybeden != ben || matches!(m.iste(Adim::MutasyonSor(Rol::Virus)).await, Cevap::Evet(true));
        if kullan {
            m.degistir(|d| d.bellek[Rol::Virus as usize] = false);
            m.mut_kullan(Rol::Virus, "karşılaşma yeniden");
            m.bekle(1.8).await;
            (kazanan, skor) = m.duello(p, sahibi, id, adet).await;
        }
    }
    // Savunma Hücreleri bir mikrobu yenince onu tanır (bağışıklık belleği)
    if m.d().ayar.mutasyon && kazanan == Rol::Savunma {
        let mikrop = if p == Rol::Savunma { sahibi } else { p };
        if !m.degistir(|d| std::mem::replace(&mut d.bellek[mikrop as usize], true)) {
            m.mut_karti(Rol::Savunma, format!("{} artık tanınıyor", mikrop.ad()));
        }
    }

    let sk = format!("{}–{}", skor.sal.dogru, skor.sav.dogru);
    if kazanan != p {
        m.degistir(|d| d.deger[id] += PUAN_KORUMA);
        m.yaz(sahibi, format!("{} {organ} bölgesini savundu", sahibi.ad()), format!("Karşılaşma {sk} bitti. Organa {PUAN_KORUMA} puan eklendi."));
        m.koru(id, sahibi).await;
        return;
    }
    if m.d().odak_mi(id).is_none() {
        let deger = m.d().deger[id].max(PUAN_YAYILMA);
        let baslik = if p == Rol::Savunma { format!("Savunma Hücreleri {organ} bölgesini temizledi") } else { format!("{} {organ} bölgesini aldı", p.ad()) };
        m.yaz(p, baslik, format!("Karşılaşma {sk}. Organ artık {deger} puan."));
        m.yerles(p, id, deger, Some(kaynak)).await;
        return;
    }
    // Başlangıç bölgesi: direnci azalır, bitince grup düşer
    let can = m.degistir(|d| {
        let o = d.odak[sahibi as usize].as_mut().unwrap();
        o.can -= 1;
        o.can
    });
    if can > 0 {
        m.yaz(p, format!("{}, {} başlangıç bölgesini zayıflattı", p.ad(), sahibi.ad()), format!("Karşılaşma {sk}. Bölgenin {can} direnci kaldı."));
        m.hasar(id, p).await;
    } else if sahibi == Rol::Bakteri && m.d().mut_var(sahibi) {
        m.degistir(|d| d.odak[sahibi as usize].as_mut().unwrap().can = 1);
        m.yaz(sahibi, format!("{} endospor oluşturdu", sahibi.ad()), format!("Karşılaşma {sk}. Başlangıç bölgesi düşecekken dayandı; 1 direnci kaldı."));
        m.hasar(id, p).await;
        m.mut_kullan(sahibi, "başlangıç bölgesi dayandı");
        m.bekle(1.5).await;
    } else {
        m.yaz(
            p,
            format!("{}, {} grubunun başlangıç bölgesini düşürdü", p.ad(), sahibi.ad()),
            format!("Karşılaşma {sk}. {} oyundan çıkıyor, organları {} grubuna geçiyor.", sahibi.ad(), p.ad()),
        );
        let devir = m.d().bolgeleri(sahibi);
        m.degistir(|d| {
            d.elendi[sahibi as usize] = true;
            d.odak[sahibi as usize] = None;
        });
        let deger = m.d().deger[id];
        m.yerles(p, id, deger, Some(kaynak)).await;
        for x in devir.into_iter().filter(|&x| x != id) {
            let deger = m.d().deger[x];
            m.yerles(p, x, deger, Some(BOLGELER[id].merkez)).await;
        }
    }
}

async fn seri_akisi(m: Rc<Masa>, bot: Rol) {
    let ben = m.d().ben;
    let saldiran_ben = ben != Rol::Savunma;
    let (sal, sav) = if saldiran_ben { (ben, bot) } else { (bot, ben) };
    let uc = m.sec(&SERI_UCLAR).unwrap();
    m.degistir(|d| {
        d.sahip = [Some(sav); BOLGE_SAYISI];
        d.sahip[uc] = Some(sal);
        d.deger = [PUAN_YERLESME; BOLGE_SAYISI];
    });
    let ucad = BOLGELER[uc].ad;
    let (baslik, metin) = if saldiran_ben {
        ("Vücuda yayıl", format!("{ucad} bölgesinden girdin; geri kalan bütün organlar Savunma Hücrelerinin. Komşu bir organ seç, 3 soruluk karşılaşmayı kazanırsan organ senin olur ve serin artar. İlk yenilgide oyun biter."))
    } else {
        ("Vücudu savun", format!("Bütün organlar senin. {} {ucad} bölgesinden girdi ve organlarına saldıracak. Her saldırıda 3 soruluk karşılaşma olur: kazanırsan organ senin kalır ve serin artar. İlk kaybettiğin organda oyun biter.", bot.ad()))
    };
    m.duyuru("Seri modu", baslik, metin, vec![(ben, m.d().adi(ben)), (bot, format!("{}: bilgisayar", bot.ad()))]).await;
    loop {
        let hedef: Vec<_> = { let d = m.d(); (0..BOLGE_SAYISI).filter(|&i| d.sahip[i] == Some(sav) && d.komsu_mu(sal, i)).collect() };
        if hedef.is_empty() {
            return; // bütün vücut alındı
        }
        let seri = m.d().seri;
        let id = if saldiran_ben {
            m.yaz(ben, "Hedefini seç", "Kendi organına komşu, parlayan bir organa dokun.");
            match m.iste(Adim::Sec { hedef: hedef.clone(), spor: vec![] }).await {
                Cevap::Bolge(id) if hedef.contains(&id) => id,
                _ => hedef[0],
            }
        } else {
            m.yaz(bot, format!("{} hedef seçiyor…", bot.ad()), format!("Serin: {seri}"));
            m.bekle(0.9).await;
            m.sec(&hedef).unwrap()
        };
        let kaynak = m.kaynak(sal, id);
        m.iste(Adim::Ok { rol: sal, a: kaynak, b: BOLGELER[id].merkez }).await;
        let (kazanan, skor) = m.duello(sal, sav, id, 3).await;
        let (bende, botta) = if saldiran_ben { (skor.sal, skor.sav) } else { (skor.sav, skor.sal) };
        let sk = format!("Karşılaşma {}–{}.", bende.dogru, botta.dogru);
        m.degistir(|d| d.dogru += bende.dogru);
        let organ = BOLGELER[id].ad;
        if kazanan != ben {
            if saldiran_ben {
                m.yaz(bot, format!("{} {organ} bölgesini savundu", bot.ad()), format!("{sk} Serin {seri} oldu."));
                m.koru(id, bot).await;
            } else {
                m.yaz(bot, format!("{} {organ} bölgesini aldı", bot.ad()), format!("{sk} Serin {seri} oldu."));
                m.yerles(bot, id, PUAN_YAYILMA, Some(kaynak)).await;
            }
            m.bekle(0.9).await;
            return;
        }
        let seri = seri + 1;
        m.degistir(|d| d.seri = seri);
        if saldiran_ben {
            m.yaz(ben, format!("{organ} senin!"), format!("{sk} Seri: {seri}"));
            m.yerles(ben, id, PUAN_YAYILMA, Some(kaynak)).await;
        } else {
            m.yaz(ben, format!("{organ} bölgesini savundun!"), format!("{sk} Seri: {seri}"));
            m.koru(id, ben).await;
        }
        m.efekt(Efekt::Yazi { yer: BOLGELER[id].merkez, yazi: format!("Seri {seri}"), renk: 0xff7a45 });
        if seri % 3 == 0 {
            m.bildir(bot, "Bot güçleniyor!").await;
        }
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    /// Oyunu ekransız sonuna kadar oynar; `isabet` oyuncunun doğru bilme olasılığı.
    fn oyna(mut y: Yurutucu, tohum: u64, isabet: f64) -> Durum {
        let mut rng = StdRng::seed_from_u64(tohum);
        for _ in 0..20_000 {
            let adim = y.ilerlet();
            y.efektler();
            if y.bitti() {
                return y.durum().clone();
            }
            y.cevapla(match adim.expect("oyun cevap beklemeden durdu") {
                Adim::Soru(t) => {
                    assert!(!t.botlar.is_empty());
                    assert!(y.durum().ayar.sinif.contains(&t.soru.sinif));
                    let k = if rng.random_bool(isabet) { t.soru.dogru } else { (t.soru.dogru + 1) % 4 };
                    Cevap::Secenek(rng.random_bool(0.95).then_some((k, 2.0)))
                }
                Adim::Sec { hedef, spor } => {
                    let d = y.durum();
                    assert!(!hedef.is_empty() && hedef.iter().all(|&i| d.sahip[i] != Some(d.ben)));
                    match spor.choose(&mut rng) {
                        Some(&s) if rng.random_bool(0.5) => Cevap::SporBolge(s),
                        _ => Cevap::Bolge(*hedef.choose(&mut rng).unwrap()),
                    }
                }
                Adim::MutasyonSor(_) => Cevap::Evet(true),
                _ => Cevap::Tamam,
            });
        }
        panic!("oyun bitmedi");
    }

    #[test]
    fn oyun_her_ayarda_biter() {
        let mut fetih = 0;
        for tohum in 0..120u64 {
            let ayar = Ayar {
                sinif: vec![9 + (tohum % 3) as u8],
                grup: 2 + (tohum % 3) as usize,
                savunma: tohum % 2 == 0,
                mutasyon: tohum % 4 < 2,
                ..Ayar::default()
            };
            let ben = Rol::HEPSI[(tohum / 3 % 4) as usize];
            let grup = ayar.grup;
            let d = oyna(Yurutucu::oyun(ayar, ben, tohum), tohum, 0.7);
            assert_eq!(d.oyuncular.len(), grup);
            assert!(d.oyuncular.contains(&ben) && d.oyuncular.contains(&Rol::Savunma));
            assert!(d.sahip.iter().all(|s| s.is_some()));
            assert!(d.tum_vucut().is_some() || d.hamle == SALDIRI_SINIRI, "tohum {tohum}");
            for p in d.oyuncular.iter().filter(|&&p| d.elendi[p as usize]) {
                assert!(d.bolgeleri(*p).is_empty());
            }
            if let Some(k) = d.tum_vucut() {
                fetih += 1;
                assert_eq!(d.siralama()[0], k);
            }
        }
        assert!(fetih > 0);
    }

    #[test]
    fn seri_modu() {
        for tohum in 0..40 {
            for ben in Rol::HEPSI {
                let d = oyna(Yurutucu::seri(Ayar::default(), ben, tohum), tohum, 0.0);
                assert_eq!(d.dogru, 0);
                // İkisi de bilemezse savunan kazanır; bu yüzden hiç bilemeyen yalnızca savunurken seri yapabilir
                assert!(d.seri == 0 || ben == Rol::Savunma);
            }
            let d = oyna(Yurutucu::seri(Ayar::default(), Rol::Virus, tohum), tohum, 1.0);
            assert_eq!(d.seri as usize + 1, d.bolgeleri(Rol::Virus).len());
        }
    }

    #[test]
    fn tek_konu_bitince_konu_disina_cikilmaz() {
        let konu = havuz().iter().find(|q| q.sinif == 9).unwrap().konu.clone();
        let ayar = Ayar { sinif: vec![9], konu: vec![konu.clone()], zorluk: Some(Zorluk::Zor), ..Ayar::default() };
        let d = oyna(Yurutucu::oyun(ayar, Rol::Virus, 5), 5, 0.3);
        assert!(!d.yanlis.is_empty());
        assert!(d.yanlis.iter().all(|y| y.soru.konu == konu));
    }

    fn deneme_durumu(mutasyon: bool) -> Durum {
        Durum::yeni(Ayar { mutasyon, ..Ayar::default() }, Rol::Virus, vec![Rol::Virus, Rol::Savunma], Faz::Yayilma)
    }
    fn skor(a: (u32, f32), b: (u32, f32)) -> Skor {
        Skor { sal: Taraf { dogru: a.0, sure: a.1 }, sav: Taraf { dogru: b.0, sure: b.1 } }
    }

    #[test]
    fn karsilasma_kurallari() {
        let (v, s) = (Rol::Virus, Rol::Savunma);
        let mut d = deneme_durumu(true);
        assert_eq!(d.duello_kazanan(v, s, &skor((2, 20.0), (1, 5.0))), v, "çok doğru bilen");
        assert_eq!(d.duello_kazanan(v, s, &skor((1, 3.0), (1, 5.0))), v, "eşitlikte hızlı olan");
        assert_eq!(d.duello_kazanan(v, s, &skor((0, 15.0), (0, 15.0))), s, "kimse bilemezse savunan");
        d.bellek[v as usize] = true;
        assert_eq!(d.duello_kazanan(v, s, &skor((1, 3.0), (1, 5.0))), s, "bağışıklık belleği");
        let mut kapali = deneme_durumu(false);
        kapali.bellek[v as usize] = true;
        assert_eq!(kapali.duello_kazanan(v, s, &skor((1, 3.0), (1, 5.0))), v, "mutasyonlar kapalı");
    }

    #[test]
    fn saldiri_sirasi() {
        let c = |rol, dogru, sure| GrupCevabi { rol, dogru, sure };
        let l = [c(Rol::Virus, false, None), c(Rol::Bakteri, false, Some(1.0)), c(Rol::Mantar, true, Some(9.0)), c(Rol::Savunma, true, Some(4.0))];
        assert_eq!(yayilma_sirasi(&l), [Rol::Savunma, Rol::Mantar, Rol::Bakteri, Rol::Virus]);
    }

    #[test]
    fn bozuk_ayar_duzelir() {
        let a = Ayar { sinif: vec![7, 11, 9, 9], grup: 12, sure: 0.0, konu: vec!["yok".into()], ..Ayar::default() }.duzelt();
        assert_eq!((a.sinif, a.grup, a.sure, a.konu.len()), (vec![9, 11], 4, 15.0, 0));
    }
}
