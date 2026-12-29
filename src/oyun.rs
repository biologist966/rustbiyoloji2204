//! Oyunun kuralları. Ekrandan bağımsızdır.
//!
//! Oyun, sırayla yazılmış bir `async` işlevdir. Ekrandan bir şey gerektiğinde (soru göstermek,
//! organ seçtirmek, efekt oynatmak) [`Adim`] bırakır ve [`Cevap`] gelene kadar bekler.
//! Ekran her karede [`Yurutucu::ilerlet`] çağırır; ayrı iş parçacığı yoktur.

use crate::ag::Giden;
use crate::beden::*;
use crate::oda::{self, Oda, OdaOlayi};
use crate::ogrenme::Ogrenme;
use crate::sorular::{Soru, Zorluk, butun};
use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::{Cell, Ref, RefCell};
use std::collections::{HashSet, VecDeque};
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
/// Telefonlardaki cevaplar süre dolduktan sonra yolda geçen kadar beklenir.
const YOL_PAYI: f32 = 2.5;
/// Telefondan organ seçimi en çok bu kadar beklenir.
const SECIM_SURESI: f64 = 30.0;
/// "Mutasyonu kullan?" sorusu bu kadar sonra "hayır" sayılır.
pub const MUTASYON_SURESI: f32 = 15.0;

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
    /// 3D vücut; kapalıysa 2D çizim. Kuralları değiştirmez.
    pub uc_boyut: bool,
    /// Öğretmenin aynı anda açacağı oda sayısı.
    pub oda: usize,
}

impl Default for Ayar {
    fn default() -> Self {
        Ayar { sinif: vec![10], zorluk: None, konu: vec![], grup: 3, sure: 15.0, savunma: false, mutasyon: false, uc_boyut: false, oda: 1 }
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
        self.oda = self.oda.clamp(1, 6);
        if ![10.0, 15.0, 20.0, 30.0].contains(&self.sure) {
            self.sure = 15.0;
        }
        self.konu_ayikla();
        self
    }

    /// Seçili sınıflarda olmayan konuları bırakır.
    pub fn konu_ayikla(&mut self) {
        let sinif = &self.sinif;
        let mut yeni: Vec<String> = vec![];
        for k in &self.konu {
            // 0.5.0 ve öncesinde dar konular seçiliyordu: yerine ana konuları geçer
            for q in butun().iter().filter(|q| sinif.contains(&q.sinif) && (&q.ana_konu == k || &q.konu == k)) {
                if !yeni.contains(&q.ana_konu) {
                    yeni.push(q.ana_konu.clone());
                }
            }
        }
        self.konu = yeni;
    }

    fn sinif_konu(&self, q: &Soru) -> bool {
        self.sinif.contains(&q.sinif) && (self.konu.is_empty() || self.konu.contains(&q.ana_konu))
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

/// Bu cihazın birlikte oyundaki yeri.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OdaTuru {
    #[default]
    Yok,
    /// Arkadaşla oyun: herkes "Tamam" der.
    Arkadas,
    /// Öğretmen odası: oyunu öğretmen ekranı ilerletir.
    Ogretmen,
}

/// Öğretmen raporu için bir sorunun cevapları.
#[derive(Clone, Debug)]
pub struct SoruKaydi {
    pub soru: &'static Soru,
    /// Cevap ve gerçek bir gruptan mı geldiği.
    pub cevaplar: Vec<(GrupCevabi, bool)>,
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
    /// Bu cihazın rolü; öğretmen ekranında yoktur.
    pub ben: Option<Rol>,
    pub oda: OdaTuru,
    /// Oyun başka bir cihazda yürüyor, bu ekran onu izliyor.
    pub misafir: bool,
    /// Odayı kuranın rolü.
    pub kurucu: Option<Rol>,
    /// Telefondan oynayan grupların adı.
    pub grup_adi: [Option<String>; 4],
    /// Ekrandaki soruyu cevaplayan roller.
    pub cevapladi: [bool; 4],
    /// "Tamam" demesi beklenen cihaz sayısı.
    pub bekleyen: usize,
    /// Öğretmen oyunu durdurdu.
    pub durakladi: bool,
    /// Oda kapandı: oyun yarıda kaldı.
    pub kapandi: bool,
    /// Telefondaki grubun seçebileceği organlar (yalnızca gösterilir).
    pub vurgu: Vec<Bolge>,
    pub kayit: Vec<SoruKaydi>,
    /// Bu cihazdaki oyuncunun cevapları, sırayla.
    pub cevaplarim: Vec<(&'static Soru, bool)>,
    /// Kişiye göre soru: oyuncunun konu sonuçları.
    pub ogrenme: Option<Ogrenme>,
    /// Öğretmen odasında yalnızca bu sorular sorulur.
    pub secili: Option<Vec<&'static Soru>>,
    /// Birden fazla oda açık: soruları ekran verir ki hepsine aynı anda aynı soru gelsin.
    pub coklu: bool,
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
    pub fn yeni(ayar: Ayar, ben: Option<Rol>, oyuncular: Vec<Rol>, faz: Faz) -> Self {
        Durum {
            ayar,
            ben,
            oda: OdaTuru::Yok,
            misafir: false,
            kurucu: None,
            grup_adi: [const { None }; 4],
            cevapladi: [false; 4],
            bekleyen: 0,
            durakladi: false,
            kapandi: false,
            vurgu: vec![],
            kayit: vec![],
            cevaplarim: vec![],
            ogrenme: None,
            secili: None,
            coklu: false,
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

    fn cevap_yaz(&mut self, q: &'static Soru, dogru: bool) {
        self.cevaplarim.push((q, dogru));
        if let Some(o) = &mut self.ogrenme {
            o.ekle(q, dogru);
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

#[derive(Clone, Copy, Debug, PartialEq)]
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
    /// Soruyu telefondan cevaplayan gruplar.
    pub uzaklar: Vec<Rol>,
    pub karsilasma: Option<(Rol, Rol)>,
    pub okuma: f32,
    pub sure: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoruSonucu {
    pub ikon: Option<Rol>,
    pub baslik: String,
    pub alt: String,
    pub cevaplar: Vec<GrupCevabi>,
    /// `None`: devam etmeyi başka bir cihaz belirler.
    pub dugme: Option<&'static str>,
    /// Kart bu kadar saniye sonra kendiliğinden kapanır.
    pub oto: Option<f64>,
    pub dogru: usize,
    pub dogru_metin: String,
    pub aciklama: String,
    pub kaynak: String,
}

/// Oyunun ekrandan istediği iş.
#[derive(Clone, Debug)]
pub enum Adim {
    /// Kart: "Tamam" beklenir.
    /// `tamam` değilse düğme yoktur; oyunu başka bir cihaz ilerletir.
    Duyuru { ust: String, baslik: String, metin: String, liste: Vec<(Rol, String)>, tamam: bool },
    Bekle(f32),
    /// Harita gösterilir, bir şey beklenmez.
    Bos,
    /// Çoklu odada sıradaki soru. Cevap: [`Cevap::Soru`].
    SoruIste,
    /// Kısa süre görünen büyük bildirim.
    Bildir(Rol, String),
    /// Cevap: [`Cevap::Secenek`].
    Soru(Box<SoruTuru>),
    /// Sorunun sonucu: "Devam" beklenir.
    Sonuc(SoruSonucu),
    /// Cevap: [`Cevap::Bolge`]; `spor` doluysa [`Cevap::SporBolge`] de olabilir.
    Sec { hedef: Vec<Bolge>, spor: Vec<Bolge> },
    /// Cevap: [`Cevap::Evet`].
    MutasyonSor { rol: Rol, sure: Option<f32> },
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
    Soru(&'static Soru),
}

/// Beklenmeden oynatılan efektler.
#[derive(Clone, Debug)]
pub enum Efekt {
    Ses(crate::ses::Tur),
    Halka { yer: Nokta, renk: u32, buyuk: f32 },
    Yazi { yer: Nokta, yazi: String, renk: u32 },
    Parla(Bolge),
    MutasyonKarti { rol: Rol, ek: String },
    /// Grup oyundan çıktı.
    Elendi(Rol),
}

/// Oyun ile ekranın ortak masası.
pub struct Masa {
    durum: RefCell<Durum>,
    rng: RefCell<StdRng>,
    istek: RefCell<Option<Adim>>,
    cevap: RefCell<Option<Cevap>>,
    efektler: RefCell<Vec<Efekt>>,
    /// Ekranın oyun saati (sn).
    saat: Cell<f64>,
    /// Odayı kuran cihazda: telefonlar.
    oda: RefCell<Option<Oda>>,
    /// Odaya katılan cihazda: kurucudan gelen, henüz işlenmemiş mesajlar.
    gelen: RefCell<VecDeque<Value>>,
    giden: RefCell<Vec<Giden>>,
    soru_no: Cell<u32>,
    duyuru_no: Cell<u32>,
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
            saat: Cell::new(0.0),
            oda: RefCell::new(None),
            gelen: RefCell::new(VecDeque::new()),
            giden: RefCell::new(vec![]),
            soru_no: Cell::new(0),
            duyuru_no: Cell::new(0),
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
        Self::kur(Durum::yeni(ayar, Some(ben), rakip, Faz::Baslangic), tohum, |m| Box::pin(oyun_akisi(m)))
    }

    /// Seri modu: tek kişi, bota karşı; ilk yenilgide biter.
    pub fn seri(ayar: Ayar, ben: Rol, tohum: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(tohum ^ 0x5eed);
        let bot = if ben == Rol::Savunma {
            *[Rol::Virus, Rol::Bakteri, Rol::Mantar].choose(&mut rng).unwrap()
        } else {
            Rol::Savunma
        };
        Self::kur(Durum::yeni(ayar, Some(ben), vec![ben, bot], Faz::Seri), tohum, move |m| Box::pin(seri_akisi(m, ben, bot)))
    }

    /// Birlikte oyun, odayı kuran cihazda. Boş kalan yerleri bilgisayar oynar.
    pub fn oda_oyunu(ayar: Ayar, oda: Oda, secili: Option<Vec<&'static Soru>>, tohum: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(tohum ^ 0x5eed);
        let mut oyuncular = oda.dolu();
        let mut kalan: Vec<Rol> = Rol::HEPSI.into_iter().filter(|r| !oyuncular.contains(r)).collect();
        kalan.shuffle(&mut rng);
        kalan.sort_by_key(|&r| r != Rol::Savunma);
        kalan.truncate(ayar.grup.saturating_sub(oyuncular.len()));
        oyuncular.extend(kalan);
        oyuncular.shuffle(&mut rng);
        let mut d = Durum::yeni(ayar, oda.ben, oyuncular, Faz::Baslangic);
        d.oda = if oda.arkadas { OdaTuru::Arkadas } else { OdaTuru::Ogretmen };
        d.kurucu = oda.ben;
        d.secili = secili;
        let y = Self::kur(d, tohum, |m| Box::pin(oyun_akisi(m)));
        *y.masa.oda.borrow_mut() = Some(oda);
        y
    }

    /// Kişiye göre soru: zorlanılan konular daha sık gelir. Yalnızca tek kişilik oyunlarda kullanılır;
    /// odada herkese aynı soru sorulduğu için bir kişiye göre seçmek adil olmaz.
    pub fn kisisel(self, o: Ogrenme) -> Self {
        self.masa.degistir(|d| d.ogrenme = Some(o));
        self
    }

    /// Öğretmenin birlikte yürüttüğü odalardan biri.
    pub fn coklu(self) -> Self {
        self.masa.degistir(|d| d.coklu = true);
        self
    }

    /// Birlikte oyun, odaya katılan cihazda. `basla`: kurucunun "basla" mesajı.
    pub fn uzak(basla: &Value, ben: Rol) -> Self {
        let mut d = Durum::yeni(Ayar::default(), Some(ben), vec![ben], Faz::Baslangic);
        d.misafir = true;
        basla_uygula(basla, &mut d);
        Self::kur(d, 0, |m| Box::pin(uzak_akisi(m)))
    }

    /// Ağdan gelen mesaj.
    pub fn mesaj(&self, v: Value) {
        let d = self.durum();
        if d.misafir {
            // Toplu gelenler tek tek işlenir
            match v["liste"].as_array() {
                Some(l) if v["tip"] == "toplu" => self.masa.gelen.borrow_mut().extend(l.iter().cloned()),
                _ => self.masa.gelen.borrow_mut().push_back(v),
            }
        } else if let Some(o) = self.masa.oda.borrow_mut().as_mut() {
            o.isle(&v, &d.ayar, Some(&d));
        }
    }

    /// Ağa gidecek mesajlar.
    pub fn gidenler(&self) -> Vec<Giden> {
        let mut l = std::mem::take(&mut *self.masa.giden.borrow_mut());
        if let Some(o) = self.masa.oda.borrow_mut().as_mut() {
            l.append(&mut o.giden);
        }
        l
    }

    pub fn saat(&self, s: f64) {
        self.masa.saat.set(s);
    }

    /// Öğretmen oyunu durdurur ya da sürdürür.
    pub fn durakla(&self, acik: bool) {
        self.masa.degistir(|d| d.durakladi = acik);
        self.masa.yay(json!({ "tip": "durak", "acik": acik }));
    }

    /// Oda sunucuda kapandı: telefonların yerine bilgisayar oynar.
    pub fn telefonlar_koptu(&self) {
        self.masa.oda(|o| o.telefonlar_koptu());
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
            self.masa.oda_olaylari();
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

    fn goster(&self, a: Adim) {
        *self.cevap.borrow_mut() = None;
        *self.istek.borrow_mut() = Some(a);
    }
    async fn iste(&self, a: Adim) -> Cevap {
        self.goster(a);
        self.bekle_ki(f64::INFINITY, || self.cevap.borrow_mut().take()).await.unwrap()
    }
    /// `f` bir şey verene ya da oyun saati `bitis` olana kadar bekler.
    async fn bekle_ki<T>(&self, bitis: f64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
        poll_fn(|_| match f() {
            None if self.saat.get() < bitis => Poll::Pending,
            x => Poll::Ready(x),
        })
        .await
    }
    async fn bekle(&self, sn: f32) {
        self.iste(Adim::Bekle(sn)).await;
    }
    /// `yazi`: herkesin gördüğü; sırası gelen grup kendi ekranında `benim` yazısını görür.
    async fn bildir(&self, p: Rol, yazi: impl Into<String>, benim: Option<&str>) {
        let yazi = yazi.into();
        self.yay(json!({ "tip": "bildir", "p": p, "yazi": yazi }));
        self.ses(crate::ses::Tur::Sira);
        let yazi = match benim {
            Some(t) if self.d().ben == Some(p) => t.into(),
            _ => yazi,
        };
        self.iste(Adim::Bildir(p, yazi)).await;
    }
    async fn duyuru(&self, ust: &str, baslik: &str, metin: String, liste: Vec<(Rol, String)>) {
        self.duyuru_no.set(self.duyuru_no.get() + 1);
        let k = format!("d{}", self.duyuru_no.get());
        self.yay(json!({ "tip": "duyuru", "ust": ust, "baslik": oda::html(baslik), "metin": oda::html(&metin), "ek": oda::liste_html(&liste), "k": k }));
        self.gec_baslat(&k);
        self.iste(Adim::Duyuru { ust: ust.into(), baslik: baslik.into(), metin, liste, tamam: true }).await;
        self.herkesi_bekle(self.saat.get() + oda::GEC_SINIRI).await;
        self.yay(json!({ "tip": "duyuruKapat" }));
    }

    // ---- Birlikte oyun ----

    fn oda<T>(&self, f: impl FnOnce(&mut Oda) -> T) -> Option<T> {
        self.oda.borrow_mut().as_mut().map(f)
    }
    /// Telefonların hepsine gönderir; tek cihazda oyunda boştur.
    fn yay(&self, m: Value) {
        self.oda(|o| o.yay(m));
    }
    fn uzak_mi(&self, p: Rol) -> bool {
        self.oda(|o| o.uzak_mi(p)) == Some(true)
    }
    fn harita_yay(&self) {
        let d = self.d();
        self.oda(|o| o.yay(json!({ "tip": "harita", "S": oda::harita_yaz(&d) })));
    }
    fn gec_baslat(&self, k: &str) {
        self.oda(|o| o.gec_baslat(k));
    }
    /// Herkes "Tamam" diyene ya da oyun saati `bitis` olana kadar bekler; son basılan kart ekranda kalır.
    async fn herkesi_bekle(&self, bitis: f64) {
        let kalan = || self.oda(|o| o.gec_kalan()).unwrap_or(0);
        if kalan() > 0 {
            self.bekle_ki(bitis, || {
                let n = kalan();
                self.degistir(|d| d.bekleyen = n);
                (n == 0).then_some(())
            })
            .await;
            self.degistir(|d| d.bekleyen = 0);
        }
        self.oda(|o| o.gec_bitir());
    }
    /// Kopan ve dönen gruplar durum satırında bildirilir.
    fn oda_olaylari(&self) {
        let Some((olaylar, adlar)) = self.oda(|o| {
            let ad = |t: &Option<oda::Telefon>| t.as_ref().map(|t| if t.ad.is_empty() { "telefon".to_string() } else { t.ad.clone() });
            (std::mem::take(&mut o.olaylar), [0, 1, 2, 3].map(|i| ad(&o.telefon[i])))
        }) else { return };
        self.degistir(|d| d.grup_adi = adlar);
        for e in olaylar {
            match e {
                OdaOlayi::Dondu(p) => self.yaz(p, format!("{} grubu geri döndü", p.ad()), "Grup yeniden telefonundan oynuyor."),
                OdaOlayi::Koptu(p) => self.yaz(p, format!("{} grubunun bağlantısı koptu", p.ad()), "Grup geri dönene kadar bilgisayar oynuyor."),
            }
        }
    }
    /// Telefondaki grubun organ seçimi. Süre dolarsa ya da grup koparsa rastgele seçilir.
    async fn uzak_sec(&self, p: Rol, hedef: &[Bolge], spor: &[Bolge]) -> (Bolge, bool) {
        self.oda(|o| {
            o.secim = None;
            let sporlu = if spor.is_empty() { Value::Null } else { json!(oda::bolgeler_yaz(spor)) };
            o.yolla(p, json!({ "tip": "sec", "secenekler": oda::bolgeler_yaz(hedef), "spor": sporlu }));
        });
        self.degistir(|d| d.vurgu = hedef.to_vec());
        self.goster(Adim::Bos);
        let secim = self
            .bekle_ki(self.saat.get() + SECIM_SURESI, || {
                if !self.uzak_mi(p) {
                    return Some(None);
                }
                match self.oda(|o| o.secim.take())? {
                    Some((r, id, _)) if r == p && hedef.contains(&id) => Some(Some((id, false))),
                    Some((r, id, true)) if r == p && spor.contains(&id) => Some(Some((id, true))),
                    _ => None,
                }
            })
            .await
            .flatten();
        self.degistir(|d| d.vurgu.clear());
        secim.unwrap_or_else(|| {
            self.oda(|o| o.yolla(p, json!({ "tip": "sure" })));
            (self.sec(hedef).unwrap(), false)
        })
    }
    /// "Mutasyonu kullan?": oyuncuya, telefondaki gruba ya da bota.
    async fn mutasyon_sor(&self, p: Rol) -> bool {
        if self.d().ben == Some(p) {
            let sure = (self.d().oda != OdaTuru::Yok).then_some(MUTASYON_SURESI);
            return matches!(self.iste(Adim::MutasyonSor { rol: p, sure }).await, Cevap::Evet(true));
        }
        if !self.uzak_mi(p) {
            return true; // bilgisayar mutasyonunu ilk kaybında kullanır
        }
        self.oda(|o| {
            o.mut_cevap = None;
            o.yolla(p, json!({ "tip": "mutsor", "mut": p.mutasyon().kimlik }));
        });
        self.goster(Adim::Bos);
        self.bekle_ki(self.saat.get() + MUTASYON_SURESI as f64 + 2.0, || {
            if !self.uzak_mi(p) {
                return Some(false);
            }
            self.oda(|o| o.mut_cevap.take()).flatten().filter(|x| x.0 == p).map(|x| x.1)
        })
        .await
        .unwrap_or(false)
    }

    fn efekt(&self, e: Efekt) {
        self.efektler.borrow_mut().push(e);
    }
    fn ses(&self, t: crate::ses::Tur) {
        self.efekt(Efekt::Ses(t));
    }
    fn yaz(&self, rol: impl Into<Option<Rol>>, baslik: impl Into<String>, alt: impl Into<String>) {
        let yazi = DurumYazisi { rol: rol.into(), baslik: baslik.into(), alt: alt.into() };
        self.yay(json!({ "tip": "durum", "p": yazi.rol, "baslik": oda::html(&yazi.baslik), "alt": oda::html(&yazi.alt) }));
        self.degistir(|d| d.yazi = yazi);
    }
    /// Yalnızca bu ekranda görünen durum yazısı.
    fn yaz_bana(&self, p: Rol, baslik: &str, alt: impl Into<String>) {
        let yazi = DurumYazisi { rol: Some(p), baslik: baslik.into(), alt: alt.into() };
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
        self.yay(json!({ "tip": "yerles", "p": p, "id": BOLGELER[id].kimlik, "deger": deger, "src": kaynak }));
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
        self.harita_yay();
        self.efekt(Efekt::Yazi { yer: hedef, yazi: format!("+{deger}"), renk: p.renk().1 });
        self.bekle(0.25).await;
    }

    async fn hasar(&self, id: Bolge, p: Rol) {
        let yer = BOLGELER[id].merkez;
        self.yay(json!({ "tip": "hasar", "id": BOLGELER[id].kimlik, "p": p }));
        self.ses(crate::ses::Tur::Vurus);
        self.iste(Adim::Ucus { rol: p, a: self.kaynak(p, id), b: yer, adet: 5 }).await;
        self.efekt(Efekt::Halka { yer, renk: 0xff5d73, buyuk: 34.0 });
        self.efekt(Efekt::Yazi { yer, yazi: "−1 direnç".into(), renk: 0xd9362f });
        self.harita_yay();
        self.bekle(0.5).await;
    }

    async fn koru(&self, id: Bolge, p: Rol) {
        let yer = BOLGELER[id].merkez;
        self.yay(json!({ "tip": "koru", "id": BOLGELER[id].kimlik, "p": p }));
        self.harita_yay();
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
    fn elendi(&self, rol: Rol) {
        self.ses(if self.d().ben == Some(rol) { crate::ses::Tur::Yanlis } else { crate::ses::Tur::Sira });
        self.efekt(Efekt::Elendi(rol));
    }
    fn mut_karti(&self, rol: Rol, ek: impl Into<String>) {
        let ek = ek.into();
        self.yay(json!({ "tip": "mutkart", "rol": rol, "id": rol.mutasyon().kimlik, "ek": ek }));
        self.ses(crate::ses::Tur::Yerles);
        self.efekt(Efekt::MutasyonKarti { rol, ek });
    }
    /// Saldırı oku; `kaynak`tan organa.
    async fn ok(&self, p: Rol, kaynak: Nokta, id: Bolge) {
        let b = BOLGELER[id].merkez;
        self.yay(json!({ "tip": "ok", "a": kaynak, "b": b, "renk": format!("#{:06x}", p.renk().0) }));
        self.iste(Adim::Ok { rol: p, a: kaynak, b }).await;
        self.yay(json!({ "tip": "oksil" }));
    }

    // ---- Sorular ----

    fn soru_sec(&self, bolge: Option<Bolge>) -> &'static Soru {
        let l: Vec<&'static Soru> = self.degistir(|d| {
            let ayar = d.ayar.clone();
            let havuz = d.secili.clone().unwrap_or_else(butun);
            let ara = |kul: &HashSet<&str>, f: &dyn Fn(&Soru) -> bool| -> Vec<&'static Soru> {
                havuz.iter().copied().filter(|q| !kul.contains(q.id.as_str()) && f(q)).collect()
            };
            if d.secili.is_some() {
                // Öğretmenin seçtikleri: ayarların süzgeci uygulanmaz
                let organin = |q: &Soru| bolge.is_none_or(|b| BOLGELER[b].havuz.contains(&q.bolge.as_str()));
                let mut l = ara(&d.kullanilan, &organin);
                if l.is_empty() {
                    l = ara(&d.kullanilan, &|_| true);
                }
                if l.is_empty() {
                    d.kullanilan.clear();
                    l = havuz;
                }
                return l;
            }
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
        let q = match &self.d().ogrenme {
            Some(o) => l.choose_weighted(&mut *self.rng.borrow_mut(), |q| o.agirlik(q)).ok().copied(),
            None => self.sec(&l),
        }
        .expect("ayarlar en az bir soru içermeli");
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
    async fn soru_sor(&self, katilan: &[Rol], bolge: Option<Bolge>, baslik: String, karsilasma: Option<(Rol, Rol)>) -> (&'static Soru, Vec<GrupCevabi>) {
        let coklu = self.d().coklu;
        let q = match coklu {
            true => match self.iste(Adim::SoruIste).await {
                Cevap::Soru(q) => q,
                _ => self.soru_sec(bolge),
            },
            false => self.soru_sec(bolge),
        };
        let (ben, sinir) = { let d = self.d(); (d.ben, d.ayar.sure) };
        let mut sira = [0, 1, 2, 3];
        sira.shuffle(&mut *self.rng.borrow_mut());
        let uzaklar: Vec<Rol> = katilan.iter().copied().filter(|&p| self.uzak_mi(p)).collect();
        let botlar: Vec<_> = katilan.iter().filter(|&&p| Some(p) != ben && !uzaklar.contains(&p)).map(|&p| self.bot_cevap(p, q)).collect();
        let ben_var = ben.is_some_and(|b| katilan.contains(&b));
        let etiket = format!("{}. sınıf · {} · {}", q.sinif, q.zorluk.ad(), q.konu);
        let tur = SoruTuru {
            soru: q,
            sira,
            ben_var,
            botlar: botlar.clone(),
            uzaklar: uzaklar.clone(),
            ust: bolge.map_or(etiket.clone(), |b| format!("{} · {etiket}", BOLGELER[b].ad)),
            baslik,
            karsilasma,
            okuma: (1.2 + q.soru.split_whitespace().count() as f32 * 0.22).min(4.0),
            sure: if ben_var || !uzaklar.is_empty() { sinir } else { IZLEME_SURESI },
        };
        self.soru_no.set(self.soru_no.get() + 1);
        self.yay(json!({
            "tip": "soru", "sNo": self.soru_no.get(),
            "q": { "soru": q.soru, "secenekler": q.secenekler, "sinif": q.sinif, "zorluk": q.zorluk, "konu": q.konu },
            "sira": sira, "katilan": katilan, "okuma": tur.okuma, "sure": sinir,
            "ust": oda::html(&tur.ust), "baslik": oda::html(&tur.baslik), "vs": oda::karsilasma_html(karsilasma),
        }));
        self.oda(|o| {
            o.cevap = [None; 4];
            o.sorulan = uzaklar.clone();
        });
        self.degistir(|d| d.cevapladi = [false; 4]);
        let bitis = self.saat.get() + (tur.okuma + sinir + YOL_PAYI) as f64;
        self.goster(Adim::Soru(Box::new(tur)));
        let mut benim = None;
        self.bekle_ki(if uzaklar.is_empty() { f64::INFINITY } else { bitis }, || {
            if let Some(c) = self.cevap.borrow_mut().take() {
                benim = Some(match c {
                    Cevap::Secenek(s) => s,
                    _ => None,
                });
                if let (true, Some(b)) = (ben_var, ben) {
                    self.degistir(|d| d.cevapladi[b as usize] = true);
                }
            }
            let gelmedi = self.oda(|o| {
                let cevapladi = o.cevap.map(|c| c.is_some());
                self.degistir(|d| uzaklar.iter().for_each(|&p| d.cevapladi[p as usize] = cevapladi[p as usize]));
                uzaklar.iter().any(|&p| o.uzak_mi(p) && !cevapladi[p as usize])
            });
            let ben_tamam = benim.is_some() || !ben_var && !uzaklar.is_empty();
            (ben_tamam && gelmedi != Some(true)).then_some(())
        })
        .await;
        self.oda(|o| o.sorulan.clear());

        let mut hepsi = botlar;
        for &p in &uzaklar {
            let c = self.oda(|o| o.cevap[p as usize]).flatten().filter(|c| c.1 <= sinir);
            hepsi.push(GrupCevabi { rol: p, dogru: c.is_some_and(|(k, _)| k == q.dogru), sure: c.map(|(_, s)| onda(s)) });
        }
        if let (true, Some(ben)) = (ben_var, ben) {
            let secim = benim.flatten();
            let dogru = secim.is_some_and(|(k, _)| k == q.dogru);
            hepsi.insert(0, GrupCevabi { rol: ben, dogru, sure: secim.map(|(_, s)| onda(s)) });
            self.degistir(|d| d.cevap_yaz(q, dogru));
            if !dogru {
                self.degistir(|d| d.yanlis.push(Yanlis { soru: q, secilen: secim.map(|(k, _)| k) }));
            }
            self.ses(if dogru { crate::ses::Tur::Dogru } else { crate::ses::Tur::Yanlis });
        }
        let kayit = hepsi.iter().map(|&c| (c, Some(c.rol) == ben || uzaklar.contains(&c.rol))).collect();
        self.degistir(|d| d.kayit.push(SoruKaydi { soru: q, cevaplar: kayit }));
        let anahtar = |x: &GrupCevabi| if x.gecerli() { x.sure.unwrap() } else { 100.0 + x.sure.unwrap_or(50.0) };
        hepsi.sort_by(|a, b| anahtar(a).total_cmp(&anahtar(b)));
        (q, hepsi)
    }

    /// Sorunun sonucunu gösterir; herkes "Devam" diyene kadar bekler.
    async fn sonuc(&self, q: &Soru, cevaplar: Vec<GrupCevabi>, (ikon, baslik, alt, dugme): (Option<Rol>, String, String, &'static str)) {
        let oto = (self.d().oda == OdaTuru::Arkadas).then_some(oda::OTO_SONUC);
        let s = SoruSonucu {
            ikon,
            baslik,
            alt,
            cevaplar,
            dugme: Some(dugme),
            oto,
            dogru: q.dogru,
            dogru_metin: q.secenekler[q.dogru].clone(),
            aciklama: q.aciklama.clone(),
            kaynak: q.kaynak.clone(),
        };
        self.gec_baslat(&format!("s{}", self.soru_no.get()));
        let sinir = self.d().ayar.sure;
        self.yay(oda::sonuc_mesaji(&s, sinir));
        let bas = self.saat.get();
        self.goster(Adim::Sonuc(s));
        self.bekle_ki(oto.map_or(f64::INFINITY, |s| bas + s), || self.cevap.borrow_mut().take()).await;
        self.herkesi_bekle(oto.map_or(self.saat.get() + oda::GEC_SINIRI, |s| bas + s)).await;
        self.yay(json!({ "tip": "kapat", "sNo": self.soru_no.get() }));
    }

    // ---- Karşılaşma ----

    /// Çok doğru bilen kazanır; eşitlikte toplam süresi az olan, ikisi de bilemezse savunan.
    async fn duello(&self, sal: Rol, sav: Rol, id: Bolge, adet: u32) -> (Rol, Skor) {
        let izlenir = [sal, sav].into_iter().any(|p| self.d().ben == Some(p) || self.uzak_mi(p));
        let mut skor = Skor::default();
        if !izlenir {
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
            self.bildir(sav, format!("{} için karşılaşma!", BOLGELER[id].ad), None).await;
            for no in 1..=adet {
                let baslik = if adet > 1 {
                    format!("Karşılaşma · {no}. soru ({}–{})", skor.sal.dogru, skor.sav.dogru)
                } else {
                    format!("{}: hızlı doğru bilen alır", BOLGELER[id].ad)
                };
                let (q, cevaplar) = self.soru_sor(&[sal, sav], Some(id), baslik, Some((sal, sav))).await;
                self.say(&mut skor, sal, &cevaplar);
                let belli = skor.sal.dogru.abs_diff(skor.sav.dogru) > adet - no;
                let kart = self.duello_sonucu(sal, sav, &skor, no, adet, belli || no == adet);
                self.sonuc(q, cevaplar, kart).await;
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

    fn duello_sonucu(&self, a: Rol, b: Rol, s: &Skor, no: u32, adet: u32, bitiyor: bool) -> (Option<Rol>, String, String, &'static str) {
        let d = self.d();
        let (da, db) = (s.sal.dogru, s.sav.dogru);
        let baslik = format!("{} {da} – {db} {}", a.ad(), b.ad());
        if !bitiyor {
            let alt = format!("{no}. soru bitti. {adet} soruda daha çok doğru bilen kazanır, eşitlikte daha hızlı olan.");
            return (Some(if da >= db { a } else { b }), baslik, alt, "Sonraki soru");
        }
        let kaz = d.duello_kazanan(a, b, s);
        let kad = imli(kaz);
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
        (Some(kaz), baslik, alt, "Haritada gör")
    }
}

impl Durum {
    /// Grubun yanındaki küçük not: kendi grubunda "sen", odayı kuranın ekranında "bu cihaz".
    pub fn kim(&self, p: Rol) -> &'static str {
        if self.ben == Some(p) {
            if self.oda != OdaTuru::Yok && !self.misafir { " (bu cihaz)" } else { " (sen)" }
        } else if self.kurucu == Some(p) {
            " (oda kurucusu)"
        } else {
            ""
        }
    }
    pub fn adi(&self, p: Rol) -> String {
        format!("{}{}", p.ad(), self.kim(p))
    }
    /// Metindeki rol imlerini bu cihaza göre doldurur.
    pub fn doldur(&self, t: &str) -> String {
        t.chars().fold(String::with_capacity(t.len() + 8), |mut s, c| {
            match Rol::imden(c) {
                Some(r) => s += self.kim(r),
                None => s.push(c),
            }
            s
        })
    }
}

/// Rol adı ve "(sen)" yazılacak yerin imi.
fn imli(p: Rol) -> String {
    format!("{}{}", p.ad(), p.im())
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
    let basla = m.oda(|o| o.basla_mesaji(&m.d(), None));
    m.yay(basla.unwrap_or_default());
    let liste = oyuncular.iter().zip(&yerler).map(|(&p, &b)| (p, format!("{}: {}", imli(p), BOLGELER[b].ad))).collect();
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
    let son = oda::harita_yaz(&m.d());
    m.yay(json!({ "tip": "son", "S": son }));
}

async fn yerlesme_turu(m: &Masa) -> bool {
    let katilan = m.d().canli();
    if m.d().bos().is_empty() || m.d().tur >= YERLESME_SINIRI {
        return false;
    }
    m.degistir(|d| d.tur += 1);
    m.harita_yay();
    m.yaz(None, "Soru geliyor", "Doğru bilenler hız sırasıyla en yakın organa yerleşecek.");
    m.bekle(0.5).await;
    let (q, cevaplar) = m.soru_sor(&katilan, None, "Doğru bilen yerleşir".into(), None).await;
    let sira: Vec<Rol> = cevaplar.iter().filter(|c| c.gecerli()).map(|c| c.rol).collect();
    let (baslik, alt) = if sira.is_empty() {
        ("Kimse doğru cevap veremedi".into(), "Yeni bir soru gelecek.")
    } else {
        (sirali_adlar(&sira), "Bu sırayla en yakın boş organa yerleşecekler.")
    };
    m.sonuc(q, cevaplar, (sira.first().copied(), baslik, alt.into(), "Haritada gör")).await;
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
    m.harita_yay();
    m.yaz(None, "Sıra sorusu geliyor", "Herkes sırayla saldıracak: önce doğru bilenler hız sırasıyla, sonra yanlış bilenler.");
    m.bekle(0.5).await;
    let (q, cevaplar) = m.soru_sor(&katilan, None, "Sıra sorusu: hızlı doğru bilen önce saldırır".into(), None).await;
    let sira = yayilma_sirasi(&cevaplar);
    let alt = if cevaplar.iter().any(|c| c.gecerli()) {
        "Önce doğru bilenler hız sırasıyla, sonra yanlış bilenler saldırır. Senden önce sıralanan grubun organını seçemezsin."
    } else {
        "Kimse doğru bilemedi; herkes cevap hızına göre sırayla saldırır."
    };
    m.sonuc(q, cevaplar, (sira.first().copied(), format!("Saldırı sırası: {}", sirali_adlar(&sira)), alt.into(), "Haritada gör")).await;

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
    m.bildir(p, format!("Sıra {} grubunda", p.ad()), Some("Sıra sende!")).await;

    let id = if ben == Some(p) {
        let alt = format!(
            "{}{}",
            if spor.is_empty() { "" } else { "İstersen spor yayılımını kullanıp uzak bir organı seçebilirsin. " },
            if savunma { "Parlayan bir organa dokun. Organın sahibiyle 3 soruluk karşılaşma olur." } else { "Parlayan bir organa dokun. Organın sahibiyle aynı soruyu cevaplarsınız; hızlı doğru bilen alır." }
        );
        if m.d().oda != OdaTuru::Yok {
            m.yaz(p, format!("{} hedefini seçiyor…", p.ad()), "Odayı kuran grup parlayan bir organa dokunuyor.");
        }
        m.yaz_bana(p, "Hedefini seç", alt);
        match m.iste(Adim::Sec { hedef: hedef.clone(), spor: spor.clone() }).await {
            Cevap::Bolge(id) if hedef.contains(&id) => id,
            Cevap::SporBolge(id) if spor.contains(&id) => {
                m.mut_kullan(p, SPOR_YAZISI);
                id
            }
            _ => hedef[0],
        }
    } else if m.uzak_mi(p) {
        m.yaz(p, format!("{} hedefini seçiyor…", p.ad()), "Grup telefonundan parlayan bir organa dokunuyor.");
        let (id, sporla) = m.uzak_sec(p, &hedef, &spor).await;
        if sporla {
            m.mut_kullan(p, SPOR_YAZISI);
        }
        id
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
    m.ok(p, kaynak, id).await;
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
    let mut_var = kaybeden == Rol::Virus && m.d().mut_var(Rol::Virus);
    if mut_var && m.mutasyon_sor(Rol::Virus).await {
        m.degistir(|d| d.bellek[Rol::Virus as usize] = false);
        m.mut_kullan(Rol::Virus, "karşılaşma yeniden");
        m.bekle(1.8).await;
        (kazanan, skor) = m.duello(p, sahibi, id, adet).await;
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
        m.degistir(|d| d.odak[sahibi as usize] = None);
        let deger = m.d().deger[id];
        m.yerles(p, id, deger, Some(kaynak)).await;
        for x in devir.into_iter().filter(|&x| x != id) {
            let deger = m.d().deger[x];
            m.yerles(p, x, deger, Some(BOLGELER[id].merkez)).await;
        }
        m.degistir(|d| d.elendi[sahibi as usize] = true);
        m.harita_yay();
        m.elendi(sahibi);
        m.bekle(3.0).await;
    }
}

async fn seri_akisi(m: Rc<Masa>, ben: Rol, bot: Rol) {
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
    m.duyuru("Seri modu", baslik, metin, vec![(ben, imli(ben)), (bot, format!("{}: bilgisayar", bot.ad()))]).await;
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
        m.ok(sal, kaynak, id).await;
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
            m.bildir(bot, "Bot güçleniyor!", None).await;
        }
    }
}

// ---------- Odaya katılan cihaz ----------

fn basla_uygula(v: &Value, d: &mut Durum) {
    d.ayar = oda::ayar_oku(&v["A"]);
    d.oda = if v["A"]["arkadas"] == true { OdaTuru::Arkadas } else { OdaTuru::Ogretmen };
    d.kurucu = oda::rol_oku(&v["A"]["kurucu"]);
    if let Some(r) = oda::rol_oku(&v["ben"]) {
        d.ben = Some(r);
    }
    for r in Rol::HEPSI {
        d.grup_adi[r as usize] = v["uzak"][r.kimlik()].is_string().then(|| "telefon".into());
    }
    oda::harita_oku(&v["S"], d);
}

/// Kullanıcıdan beklenen iş; cevabı kurucuya gider.
enum Beklenen {
    Hicbiri,
    Tamam(String),
    Soru(&'static Soru),
    Secim,
    Mutasyon,
}

enum Olay {
    Mesaj(Value),
    Cevap(Cevap),
}

/// Kurucunun ekranını izler: gelen mesajları gösterir, kullanıcının cevaplarını yollar.
async fn uzak_akisi(m: Rc<Masa>) {
    let mut bekle = Beklenen::Hicbiri;
    // Son sorunun kendisi, numarası ve verilen cevap
    let mut soru: Option<(&'static Soru, u64, Option<usize>)> = None;
    // Sonuç kartında kullanıcı dokunmazsa "Devam" bu anda kendiliğinden gider
    let mut oto = f64::INFINITY;
    m.goster(Adim::Bos);
    loop {
        let olay = m
            .bekle_ki(oto, || {
                let gelen = m.gelen.borrow_mut().pop_front().map(Olay::Mesaj);
                gelen.or_else(|| m.cevap.borrow_mut().take().map(Olay::Cevap))
            })
            .await
            .unwrap_or(Olay::Cevap(Cevap::Tamam));
        let v = match olay {
            Olay::Mesaj(v) => v,
            Olay::Cevap(c) => {
                oto = f64::INFINITY;
                m.uzak_cevap(&mut bekle, c, &mut soru);
                continue;
            }
        };
        let ben = m.d().ben;
        let p = oda::rol_oku(&v["p"]);
        let id = oda::bolge_oku(&v["id"]);
        match v["tip"].as_str().unwrap_or("") {
            "basla" => {
                m.degistir(|d| basla_uygula(&v, d));
                bekle = Beklenen::Hicbiri;
                m.goster(Adim::Bos);
            }
            "harita" => {
                let once = m.d().elendi;
                m.degistir(|d| oda::harita_oku(&v["S"], d));
                let simdi = m.d().elendi;
                for r in Rol::HEPSI.into_iter().filter(|&r| simdi[r as usize] && !once[r as usize]) {
                    m.elendi(r);
                }
            }
            "yerles" => {
                if let (Some(p), Some(id)) = (p, id) {
                    m.uzak_yerles(p, id, v["deger"].as_i64().unwrap_or(0) as i32, oda::nokta_oku(&v["src"])).await;
                }
            }
            "hasar" => {
                if let (Some(p), Some(id)) = (p, id) {
                    let yer = BOLGELER[id].merkez;
                    m.ses(crate::ses::Tur::Vurus);
                    m.oynat(Adim::Ucus { rol: p, a: m.kaynak(p, id), b: yer, adet: 5 }).await;
                    m.efekt(Efekt::Halka { yer, renk: 0xff5d73, buyuk: 34.0 });
                    m.efekt(Efekt::Yazi { yer, yazi: "−1 direnç".into(), renk: 0xd9362f });
                }
            }
            "koru" => {
                if let (Some(p), Some(id)) = (p, id) {
                    let yer = BOLGELER[id].merkez;
                    m.ses(crate::ses::Tur::Dogru);
                    m.efekt(Efekt::Halka { yer, renk: p.renk().0, buyuk: 40.0 });
                    m.efekt(Efekt::Yazi { yer, yazi: format!("+{PUAN_KORUMA}"), renk: p.renk().1 });
                    m.efekt(Efekt::Parla(id));
                }
            }
            "ok" => {
                if let (Some(a), Some(b)) = (oda::nokta_oku(&v["a"]), oda::nokta_oku(&v["b"])) {
                    let renk = v["renk"].as_str().and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok());
                    let rol = Rol::HEPSI.into_iter().find(|r| Some(r.renk().0) == renk).unwrap_or(Rol::Virus);
                    m.oynat(Adim::Ok { rol, a, b }).await;
                }
            }
            "durum" => {
                let benim = p.is_some() && p == ben && ["seçiyor", "hedefini"].iter().any(|x| v["baslik"].as_str().unwrap_or("").contains(x));
                let baslik = if benim { "Hedefini seç".into() } else { oda::metin(&v["baslik"]) };
                m.degistir(|d| d.yazi = DurumYazisi { rol: p, baslik, alt: oda::metin(&v["alt"]) });
            }
            "bildir" => {
                if let Some(p) = p {
                    m.ses(crate::ses::Tur::Sira);
                    let yazi = oda::metin(&v["yazi"]);
                    // HTML sürümü sırası gelen kurucuya yazdığını herkese yollar
                    let yazi = match (Some(p) == ben, yazi == "Sıra sende!") {
                        (true, _) if yazi.starts_with("Sıra") => "Sıra sende!".into(),
                        (false, true) => format!("Sıra {} grubunda", p.ad()),
                        _ => yazi,
                    };
                    m.oynat(Adim::Bildir(p, yazi)).await;
                }
            }
            "duyuru" => {
                let arkadas = m.d().oda == OdaTuru::Arkadas;
                bekle = if arkadas { Beklenen::Tamam(v["k"].as_str().unwrap_or("").into()) } else { Beklenen::Hicbiri };
                m.goster(Adim::Duyuru {
                    ust: oda::metin(&v["ust"]),
                    baslik: oda::metin(&v["baslik"]),
                    metin: oda::metin(&v["metin"]),
                    liste: oda::liste_oku(v["ek"].as_str().unwrap_or("")),
                    tamam: arkadas,
                });
            }
            "duyuruKapat" => {
                if !matches!(bekle, Beklenen::Soru(_) | Beklenen::Secim) {
                    bekle = Beklenen::Hicbiri;
                    m.goster(Adim::Bos);
                }
            }
            "soru" => {
                if let Some(tur) = soru_oku(&v, ben) {
                    soru = Some((tur.soru, v["sNo"].as_u64().unwrap_or(0), None));
                    bekle = if tur.ben_var { Beklenen::Soru(tur.soru) } else { Beklenen::Hicbiri };
                    m.degistir(|d| {
                        d.ayar.sure = tur.sure;
                        d.cevapladi = [false; 4];
                    });
                    m.goster(Adim::Soru(Box::new(tur)));
                }
            }
            "sonuc" => {
                let Some((q, no, secilen)) = soru else { continue };
                let arkadas = m.d().oda == OdaTuru::Arkadas;
                let Some(s) = oda::sonuc_oku(&v, &q.secenekler, arkadas) else { continue };
                if s.cevaplar.iter().any(|c| Some(c.rol) == ben) {
                    let dogru = secilen == Some(s.dogru);
                    m.ses(if dogru { crate::ses::Tur::Dogru } else { crate::ses::Tur::Yanlis });
                    let tam = Soru { dogru: s.dogru, aciklama: s.aciklama.clone(), kaynak: s.kaynak.clone(), ..q.clone() }.kalici();
                    m.degistir(|d| {
                        d.cevap_yaz(tam, dogru);
                        if !dogru {
                            d.yanlis.push(Yanlis { soru: tam, secilen });
                        }
                    });
                }
                bekle = if arkadas { Beklenen::Tamam(format!("s{no}")) } else { Beklenen::Hicbiri };
                oto = s.oto.map_or(f64::INFINITY, |sn| m.saat.get() + sn);
                m.goster(Adim::Sonuc(s));
            }
            "kapat" => {
                if soru.is_none_or(|(_, no, _)| v["sNo"].as_u64().is_none_or(|n| n == no)) {
                    soru = None;
                    oto = f64::INFINITY;
                    bekle = Beklenen::Hicbiri;
                    m.goster(Adim::Bos);
                }
            }
            "sec" => {
                let (hedef, spor) = (oda::bolgeler_oku(&v["secenekler"]), oda::bolgeler_oku(&v["spor"]));
                if !hedef.is_empty() {
                    bekle = Beklenen::Secim;
                    m.goster(Adim::Sec { hedef, spor });
                }
            }
            "sure" => {
                if matches!(bekle, Beklenen::Secim) {
                    bekle = Beklenen::Hicbiri;
                    m.goster(Adim::Bos);
                }
            }
            "mutsor" => {
                if let Some(rol) = ben {
                    bekle = Beklenen::Mutasyon;
                    m.goster(Adim::MutasyonSor { rol, sure: Some(MUTASYON_SURESI) });
                }
            }
            "mutkart" => {
                if let Some(rol) = oda::rol_oku(&v["rol"]) {
                    m.ses(crate::ses::Tur::Yerles);
                    m.efekt(Efekt::MutasyonKarti { rol, ek: oda::metin(&v["ek"]) });
                }
            }
            "durak" => m.degistir(|d| d.durakladi = v["acik"] == true),
            "son" => {
                m.degistir(|d| {
                    oda::harita_oku(&v["S"], d);
                    d.durakladi = false;
                });
                return;
            }
            "kapandi" => {
                m.degistir(|d| d.kapandi = true);
                return;
            }
            _ => {}
        }
    }
}

/// Soru mesajı. Doğru cevap henüz bilinmez; sonuçla gelir.
fn soru_oku(v: &Value, ben: Option<Rol>) -> Option<SoruTuru> {
    let q = &v["q"];
    let secenekler: [String; 4] = serde_json::from_value(q["secenekler"].clone()).ok()?;
    let sira: [usize; 4] = serde_json::from_value(v["sira"].clone()).ok()?;
    let mut sirali = sira;
    sirali.sort();
    if sirali != [0, 1, 2, 3] {
        return None;
    }
    let katilan: Vec<Rol> = v["katilan"].as_array()?.iter().filter_map(oda::rol_oku).collect();
    let soru = Soru {
        sinif: q["sinif"].as_u64().unwrap_or(9) as u8,
        zorluk: serde_json::from_value(q["zorluk"].clone()).unwrap_or(Zorluk::Orta),
        konu: q["konu"].as_str().unwrap_or("").into(),
        soru: q["soru"].as_str()?.into(),
        secenekler,
        ..Soru::default()
    };
    Some(SoruTuru {
        soru: soru.kalici(),
        sira,
        ben_var: ben.is_some_and(|b| katilan.contains(&b)),
        botlar: vec![],
        karsilasma: match (v["vs"].as_str().is_some_and(|s| !s.is_empty()), &katilan[..]) {
            (true, [a, b]) => Some((*a, *b)),
            _ => None,
        },
        uzaklar: katilan,
        ust: oda::metin(&v["ust"]),
        baslik: oda::metin(&v["baslik"]),
        okuma: v["okuma"].as_f64().unwrap_or(2.0).clamp(0.0, 10.0) as f32,
        sure: v["sure"].as_f64().unwrap_or(15.0).clamp(3.0, 120.0) as f32,
    })
}

impl Masa {
    fn kurucuya(&self, v: Value) {
        self.giden.borrow_mut().push((None, v));
    }

    /// Kullanıcının verdiği cevabı kurucuya yollar.
    fn uzak_cevap(&self, bekle: &mut Beklenen, c: Cevap, soru: &mut Option<(&'static Soru, u64, Option<usize>)>) {
        match (&*bekle, c) {
            (Beklenen::Tamam(k), _) => self.kurucuya(json!({ "tip": "gec", "k": k })),
            (Beklenen::Soru(q), Cevap::Secenek(Some((k, sure)))) => {
                if let Some(s) = soru.as_mut().filter(|s| std::ptr::eq(s.0, *q)) {
                    s.2 = Some(k);
                }
                self.kurucuya(json!({ "tip": "cevap", "k": k, "sure": sure }));
            }
            (Beklenen::Secim, Cevap::Bolge(id) | Cevap::SporBolge(id)) => {
                self.kurucuya(json!({ "tip": "secim", "id": BOLGELER[id].kimlik, "spor": matches!(c, Cevap::SporBolge(_)) }));
                let ben = self.d().ben;
                if let Some(ben) = ben {
                    self.yaz_bana(ben, "Seçimin gönderildi", BOLGELER[id].ad);
                }
            }
            (Beklenen::Mutasyon, c) => {
                self.kurucuya(json!({ "tip": "mutcevap", "evet": matches!(c, Cevap::Evet(true)) }));
                self.goster(Adim::Bos);
            }
            _ => {}
        }
        *bekle = Beklenen::Hicbiri;
    }

    /// Bekletmemesi gereken bir mesaj geldiyse animasyon kısa kesilir.
    fn acele(&self) -> bool {
        let l = self.gelen.borrow();
        l.len() > 12 || l.iter().any(|v| matches!(v["tip"].as_str(), Some("soru" | "sec" | "sonuc" | "duyuru" | "mutsor" | "son" | "kapandi" | "basla")))
    }

    /// Animasyonu oynatır; acele varsa keser.
    async fn oynat(&self, a: Adim) {
        self.goster(a);
        self.bekle_ki(f64::INFINITY, || (self.cevap.borrow_mut().take().is_some() || self.acele()).then_some(())).await;
        self.goster(Adim::Bos);
    }

    async fn uzak_yerles(&self, p: Rol, id: Bolge, deger: i32, kaynak: Option<Nokta>) {
        let hedef = BOLGELER[id].merkez;
        self.ses(crate::ses::Tur::Yerles);
        if let Some(a) = kaynak {
            self.oynat(Adim::Ucus { rol: p, a, b: hedef, adet: 9 }).await;
        }
        self.efekt(Efekt::Parla(id));
        self.efekt(Efekt::Halka { yer: hedef, renk: p.renk().0, buyuk: 50.0 });
        self.oynat(Adim::Dalga { rol: p, id, kaynak: kaynak.unwrap_or(hedef) }).await;
        self.degistir(|d| {
            d.sahip[id] = Some(p);
            d.deger[id] = deger;
        });
        self.efekt(Efekt::Yazi { yer: hedef, yazi: format!("+{deger}"), renk: p.renk().1 });
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::sorular::havuz;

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
                    assert!(!hedef.is_empty() && hedef.iter().all(|&i| d.sahip[i] != d.ben));
                    match spor.choose(&mut rng) {
                        Some(&s) if rng.random_bool(0.5) => Cevap::SporBolge(s),
                        _ => Cevap::Bolge(*hedef.choose(&mut rng).unwrap()),
                    }
                }
                Adim::MutasyonSor { .. } => Cevap::Evet(true),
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
        let konu = havuz().iter().find(|q| q.sinif == 9).unwrap().ana_konu.clone();
        let ayar = Ayar { sinif: vec![9], konu: vec![konu.clone()], zorluk: Some(Zorluk::Zor), ..Ayar::default() };
        let d = oyna(Yurutucu::oyun(ayar, Rol::Virus, 5), 5, 0.3);
        assert!(!d.yanlis.is_empty());
        assert!(d.yanlis.iter().all(|y| y.soru.ana_konu == konu));
    }

    fn deneme_durumu(mutasyon: bool) -> Durum {
        Durum::yeni(Ayar { mutasyon, ..Ayar::default() }, Some(Rol::Virus), vec![Rol::Virus, Rol::Savunma], Faz::Yayilma)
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

    // ---------- Birlikte oyun ----------

    /// Ekranın yerini tutar: her işi bitme süresi dolunca ya da "kullanıcı" karar verince cevaplar.
    struct Cihaz {
        y: Yurutucu,
        adim: Option<(Adim, f64)>,
        rng: StdRng,
        /// Bir şeye hiç dokunmayan kullanıcı.
        uyuyor: bool,
        soru: usize,
        sonuc: usize,
        secim: usize,
        /// Son sonuç kartının açıldığı an ve en uzun açık kalan kart.
        sonuc_t: Option<f64>,
        en_uzun: f64,
        elenen: Vec<Rol>,
    }

    impl Cihaz {
        fn yeni(y: Yurutucu, tohum: u64) -> Self {
            Cihaz { y, adim: None, rng: StdRng::seed_from_u64(tohum), uyuyor: false, soru: 0, sonuc: 0, secim: 0, sonuc_t: None, en_uzun: 0.0, elenen: vec![] }
        }

        fn kare(&mut self, saat: f64) {
            self.y.saat(saat);
            if let Some((a, t0)) = &self.adim {
                let gecen = saat - t0;
                let c = match a {
                    Adim::Soru(t) if gecen > (t.okuma + t.sure) as f64 => Some(Cevap::Secenek(None)),
                    Adim::MutasyonSor { sure: Some(s), .. } if gecen > *s as f64 => Some(Cevap::Evet(false)),
                    Adim::Duyuru { .. } | Adim::Sonuc(_) | Adim::Sec { .. } | Adim::Soru(_) | Adim::MutasyonSor { .. } if self.uyuyor => None,
                    Adim::Soru(t) if t.ben_var && gecen > t.okuma as f64 + 2.0 => {
                        let asil = havuz().iter().find(|q| q.soru == t.soru.soru && q.secenekler == t.soru.secenekler).unwrap();
                        let k = if self.rng.random_bool(0.7) { asil.dogru } else { (asil.dogru + 1) % 4 };
                        Some(Cevap::Secenek(Some((k, 2.0 + self.rng.random_range(0.0..3.0)))))
                    }
                    Adim::Duyuru { tamam: true, .. } | Adim::Sonuc(SoruSonucu { dugme: Some(_), .. }) if gecen > 1.0 => Some(Cevap::Tamam),
                    Adim::Sec { hedef, spor } if gecen > 1.0 => Some(match spor.choose(&mut self.rng) {
                        Some(&s) if self.rng.random_bool(0.5) => Cevap::SporBolge(s),
                        _ => Cevap::Bolge(*hedef.choose(&mut self.rng).unwrap()),
                    }),
                    Adim::MutasyonSor { .. } if gecen > 1.0 => Some(Cevap::Evet(true)),
                    Adim::Bekle(_) | Adim::Bildir(..) | Adim::Ok { .. } | Adim::Ucus { .. } | Adim::Dalga { .. } if gecen > 1.0 => Some(Cevap::Tamam),
                    _ => None,
                };
                if let Some(c) = c {
                    self.adim = None;
                    self.y.cevapla(c);
                }
            }
            if let Some(a) = self.y.ilerlet() {
                if let Some(t) = self.sonuc_t.take() {
                    self.en_uzun = self.en_uzun.max(saat - t);
                }
                if matches!(a, Adim::Sonuc(_)) {
                    self.sonuc_t = Some(saat);
                }
                match &a {
                    Adim::Soru(t) => {
                        self.soru += 1;
                        assert!(!self.y.durum().misafir || t.soru.dogru == 0 && t.soru.aciklama.is_empty(), "doğru cevap telefona erken gitmemeli");
                    }
                    Adim::Sonuc(_) => self.sonuc += 1,
                    Adim::Sec { .. } => self.secim += 1,
                    _ => {}
                }
                self.adim = Some((a, saat));
            }
            for e in self.y.efektler() {
                if let Efekt::Elendi(rol) = e {
                    self.elenen.push(rol);
                }
            }
        }
    }

    fn oda(arkadas: bool, ben: Option<Rol>, telefonlar: &[(&str, Rol)]) -> Oda {
        let ayar = Ayar::default();
        let mut o = Oda::yeni(arkadas);
        o.ben = ben;
        for (kim, rol) in telefonlar {
            o.isle(&json!({ "tip": "katildi", "kim": kim }), &ayar, None);
            o.isle(&json!({ "tip": "rolsec", "kim": kim, "rol": rol, "ad": "10-A" }), &ayar, None);
            assert!(o.uzak_mi(*rol));
        }
        o.giden.clear();
        o
    }

    /// Sunucunun yerini tutar. `araya`: her karede oyuna karışabilir.
    fn birlikte(kurucu: Yurutucu, telefonlar: &[(&'static str, Rol)], tohum: u64, mut araya: impl FnMut(f64, &mut Cihaz, &mut Vec<(&'static str, Cihaz)>)) -> (Cihaz, Vec<(&'static str, Cihaz)>, f64) {
        let mut k = Cihaz::yeni(kurucu, tohum);
        let mut tel: Vec<(&'static str, Cihaz)> = vec![];
        for kare in 0..200_000 {
            let saat = kare as f64 * 0.1;
            if !k.y.bitti() {
                k.kare(saat);
            }
            for (kime, m) in k.y.gidenler() {
                for (kim, rol) in telefonlar {
                    if kime.as_deref().is_some_and(|x| x != *kim) {
                        continue;
                    }
                    match tel.iter().find(|t| t.0 == *kim) {
                        Some(t) => t.1.y.mesaj(m.clone()),
                        None if m["tip"] == "basla" => tel.push((kim, Cihaz::yeni(Yurutucu::uzak(&m, *rol), tohum ^ *rol as u64))),
                        None => {}
                    }
                }
            }
            for (kim, t) in &mut tel {
                if !t.y.bitti() {
                    t.kare(saat);
                }
                for (_, mut m) in t.y.gidenler() {
                    m["kim"] = json!(kim);
                    k.y.mesaj(m);
                }
            }
            araya(saat, &mut k, &mut tel);
            if k.y.bitti() && tel.iter().all(|t| t.1.y.bitti()) {
                return (k, tel, saat);
            }
        }
        panic!("oyun bitmedi");
    }

    #[test]
    fn arkadasla_oyun() {
        let mut elenme = 0;
        for tohum in 0..12u64 {
            let ayar = Ayar { mutasyon: tohum % 2 == 0, savunma: tohum % 3 == 0, grup: 3, ..Ayar::default() };
            let l: &[(&str, Rol)] = if tohum % 4 < 2 { &[("t1", Rol::Virus)] } else { &[("t1", Rol::Virus), ("t2", Rol::Mantar), ("t3", Rol::Bakteri)] };
            let y = Yurutucu::oda_oyunu(ayar, oda(true, Some(Rol::Savunma), l), None, tohum);
            let (k, tel, _) = birlikte(y, l, tohum, |_, _, _| {});
            let d = k.y.durum();
            assert_eq!(k.elenen.len(), d.elendi.iter().filter(|&&e| e).count(), "her elenme bir kez bildirilir");
            elenme += k.elenen.len();
            assert!(k.en_uzun < 3.0, "herkes basınca beklenmez: {}", k.en_uzun);
            assert_eq!(d.oyuncular.len(), (l.len() + 1).max(3));
            assert_eq!(tel.len(), l.len());
            for (_, t) in &tel {
                let u = t.y.durum();
                assert_eq!((&u.sahip, &u.deger, &u.oyuncular, u.hamle), (&d.sahip, &d.deger, &d.oyuncular, d.hamle), "telefon aynı haritayı görür");
                assert_eq!(t.elenen, k.elenen, "elenmeyi herkes görür");
                assert_eq!((t.soru, t.sonuc), (k.soru, k.sonuc), "her soru ve sonucu telefona ulaşır");
                assert!(t.secim > 0 || u.elendi[u.ben.unwrap() as usize] || u.hamle < 2, "telefon hedef seçer");
                assert_eq!(u.adi(Rol::Savunma), "Savunma Hücreleri (oda kurucusu)");
            }
            assert_eq!(d.adi(Rol::Savunma), "Savunma Hücreleri (bu cihaz)");
            assert!(d.kayit.iter().any(|s| s.cevaplar.iter().filter(|c| c.1).count() == l.len() + 1));
        }
        assert!(elenme > 0, "denemelerin hiçbirinde elenme olmadı");
    }

    #[test]
    fn ogretmen_odasi() {
        let l = [("t1", Rol::Virus), ("t2", Rol::Savunma)];
        let y = Yurutucu::oda_oyunu(Ayar { grup: 2, ..Ayar::default() }, oda(false, None, &l), None, 5);
        let (k, tel, _) = birlikte(y, &l, 5, |_, _, _| {});
        assert_eq!(k.secim, 0);
        assert_eq!(k.y.durum().oyuncular.len(), 2);
        assert!(tel.iter().all(|t| t.1.y.durum().sahip == k.y.durum().sahip && !t.1.y.durum().yanlis.is_empty()));
        let y = &tel[0].1.y.durum().yanlis[0];
        assert!(!y.soru.aciklama.is_empty(), "yanlışlar listesinde açıklama olur");
    }

    /// Kimse dokunmasa ya da telefon kopsa da oyun ilerler ve biter.
    #[test]
    fn uyuyan_ve_kopan_telefon() {
        let l = [("t1", Rol::Virus)];
        let kur = |t| Yurutucu::oda_oyunu(Ayar { grup: 2, mutasyon: true, ..Ayar::default() }, oda(true, Some(Rol::Bakteri), &l), None, t);
        let (k, tel, _) = birlikte(kur(1), &l, 1, |_, k, tel| {
            // Kurucu da sonuç kartına dokunmaz: harita 8 saniyede kendiliğinden açılır
            k.uyuyor = matches!(k.adim, Some((Adim::Sonuc(_), _)));
            tel.iter_mut().for_each(|t| t.1.uyuyor = true);
        });
        for c in [&k, &tel[0].1] {
            assert!((7.8..8.4).contains(&c.en_uzun), "sonuç kartı {} sn açık kaldı", c.en_uzun);
        }

        let (mut koptu, mut dondu) = (false, false);
        let (k, _, _) = birlikte(kur(2), &l, 2, |saat, k, tel| {
            if saat > 60.0 && !koptu {
                koptu = true;
                k.y.mesaj(json!({ "tip": "ayrildi", "kim": "t1" }));
                tel[0].1.uyuyor = true;
            }
            if saat > 120.0 && !dondu {
                dondu = true;
                k.y.mesaj(json!({ "tip": "katildi", "kim": "t1" }));
                tel[0].1.uyuyor = false;
            }
        });
        assert!(koptu && dondu && k.y.durum().grup_adi[Rol::Virus as usize].is_some());
    }

    #[test]
    fn duraklatma_ve_kapanma() {
        let l = [("t1", Rol::Virus)];
        let y = Yurutucu::oda_oyunu(Ayar { grup: 2, ..Ayar::default() }, oda(false, None, &l), None, 9);
        y.durakla(true);
        let m = y.gidenler();
        assert!(m.iter().any(|x| x.1 == json!({ "tip": "durak", "acik": true })));
        let mut u = Yurutucu::uzak(&json!({ "tip": "basla", "ben": "virus", "A": {}, "S": {} }), Rol::Virus);
        for v in ["durak", "kapandi"] {
            u.mesaj(json!({ "tip": v, "acik": true }));
            u.ilerlet();
        }
        assert!(u.durum().durakladi && u.durum().kapandi && u.bitti());
    }

    /// Aynı sanal öğrenci art arda oyun oynar. Konuların beşte birinde zayıftır (%30), öbürlerinde iyidir (%80).
    /// Verir: her oyunda sorulan soruların kaçı zayıf konulardandı.
    fn zayif_konu_orani(kisisel: bool, tohum: u64, oyun: usize) -> Vec<(usize, usize)> {
        use crate::ogrenme::Ogrenme;
        let ayar = Ayar { sinif: vec![9 + (tohum % 3) as u8], ..Ayar::default() };
        let mut rng = StdRng::seed_from_u64(tohum);
        let mut konular: Vec<&str> = havuz().iter().filter(|q| q.sinif == ayar.sinif[0]).map(|q| q.konu.as_str()).collect::<HashSet<_>>().into_iter().collect();
        konular.sort();
        konular.shuffle(&mut rng);
        konular.truncate(konular.len() / 5);
        let mut o = Ogrenme::default();
        (0..oyun as u64).map(|i| {
            let mut y = Yurutucu::oyun(ayar.clone(), Rol::HEPSI[(tohum % 4) as usize], tohum * 1000 + i);
            if kisisel {
                y = y.kisisel(o.clone());
            }
            while !y.bitti() {
                let Some(adim) = y.ilerlet() else { continue };
                y.efektler();
                y.cevapla(match adim {
                    Adim::Soru(t) => {
                        let bilir = rng.random_bool(if konular.contains(&t.soru.konu.as_str()) { 0.3 } else { 0.8 });
                        Cevap::Secenek(Some((if bilir { t.soru.dogru } else { (t.soru.dogru + 1) % 4 }, 4.0)))
                    }
                    Adim::Sec { hedef, .. } => Cevap::Bolge(*hedef.choose(&mut rng).unwrap()),
                    _ => Cevap::Tamam,
                });
            }
            let d = y.durum();
            d.cevaplarim.iter().for_each(|&(q, x)| o.ekle(q, x));
            if kisisel {
                assert_eq!(d.ogrenme.as_ref(), Some(&o));
            }
            (d.cevaplarim.iter().filter(|c| konular.contains(&c.0.konu.as_str())).count(), d.cevaplarim.len())
        }).collect()
    }

    /// Rapordaki tablo: `cargo test --release kisisel -- --nocapture`
    #[test]
    fn kisisel_sorular_zayif_konulara_yonelir() {
        const OGRENCI: u64 = 60;
        const OYUN: usize = 10;
        let oran = |kisisel| -> Vec<f64> {
            let l: Vec<_> = (0..OGRENCI).map(|t| zayif_konu_orani(kisisel, t, OYUN)).collect();
            (0..OYUN).map(|i| l.iter().map(|x| x[i].0).sum::<usize>() as f64 / l.iter().map(|x| x[i].1).sum::<usize>() as f64).collect()
        };
        let (kapali, acik) = (oran(false), oran(true));
        println!("oyun  rastgele  kişiye göre");
        for (i, (k, a)) in kapali.iter().zip(&acik).enumerate() {
            println!("{:>4}  %{:>6.1}  %{:>6.1}", i + 1, k * 100.0, a * 100.0);
        }
        let son = |l: &[f64]| l[5..].iter().sum::<f64>() / 5.0;
        assert!(son(&acik) > 1.4 * son(&kapali), "{} {}", son(&acik), son(&kapali));
    }
}
