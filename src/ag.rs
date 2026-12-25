//! Oyun sunucusuyla konuşma. Sunucu HTML sürümünün sunucusudur (biyoloji2204 deposu, sunucu/sunucu.js);
//! oda kurallarını bilmez, yalnızca mesaj taşır. Bekleyen her iş ayrı iş parçacığındadır.

use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, ErrorKind};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;

/// İnternetteki oyun sunucusu; ayarlardan değiştirilebilir.
pub const SUNUCU: &str = "https://biyoloji2204.onrender.com";
/// Uyuyan sunucunun uyanması bir dakikayı bulabilir.
const UYANMA: Duration = Duration::from_secs(90);
/// Sunucu 15 saniyede bir nabız gönderir; bu kadar ses çıkmazsa bağlantı ölmüştür.
const SESSIZLIK: Duration = Duration::from_secs(40);
const TOPLU_SINIR: usize = 40;

/// Ekranı uyandıran işlev: ağdan bir şey gelince çağrılır.
pub type Uyandir = Arc<dyn Fn() + Send + Sync>;

pub fn istemci() -> &'static Agent {
    static AJAN: OnceLock<Agent> = OnceLock::new();
    AJAN.get_or_init(|| {
        #[allow(deprecated)] // uyarı kuantum sonrası şifreleme içindir; öbür sağlayıcı CMake ister
        let saglayici = rustls::crypto::ring::default_provider();
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(Arc::new(saglayici))
            .build();
        Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .build()
            .into()
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgHatasi {
    /// Bu cihaz internete bağlı değil.
    Internet,
    /// Sunucuya hiç ulaşılamadı.
    Ulasilamadi,
    /// Sunucu cevap verdi ama cevap beklenen gibi değil.
    BozukCevap,
}

pub fn getir(adres: &str, sure: Duration) -> Result<(u16, Value), AgHatasi> {
    let r = istemci().get(adres).config().timeout_global(Some(sure)).build().call();
    cevabi_oku(r)
}

pub fn gonder(adres: &str, veri: &Value, sure: Duration) -> Result<(u16, Value), AgHatasi> {
    let r = istemci().post(adres).config().timeout_global(Some(sure)).build().send_json(veri);
    cevabi_oku(r)
}

fn cevabi_oku(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<(u16, Value), AgHatasi> {
    let mut r = r.map_err(|h| match h {
        ureq::Error::HostNotFound => AgHatasi::Internet,
        ureq::Error::Io(e) if matches!(e.kind(), ErrorKind::NetworkUnreachable | ErrorKind::NetworkDown) => AgHatasi::Internet,
        _ => AgHatasi::Ulasilamadi,
    })?;
    let kod = r.status().as_u16();
    let veri = r.body_mut().read_json().map_err(|_| AgHatasi::BozukCevap)?;
    Ok((kod, veri))
}

/// Arka planda yürüyen tek seferlik iş.
pub struct Is<T> {
    kanal: Receiver<T>,
    pub bas: Instant,
}

impl<T: Send + 'static> Is<T> {
    pub fn baslat(uyandir: Uyandir, f: impl FnOnce() -> T + Send + 'static) -> Self {
        let (g, kanal) = channel();
        thread::spawn(move || {
            let _ = g.send(f());
            uyandir();
        });
        Is { kanal, bas: Instant::now() }
    }

    /// Bittiyse sonucu bir kez verir.
    pub fn bak(&self) -> Option<T> {
        self.kanal.try_recv().ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OdaHatasi {
    Internet,
    /// Sunucuya ulaşılamadı.
    Sunucu,
    /// Sunucu cevap verdi ama iş tamamlanamadı.
    Islem,
    OdaYok,
    Dolu,
}

/// Odaya giriş bilgisi.
#[derive(Clone, Debug, PartialEq)]
pub struct Giris {
    pub kod: String,
    pub id: String,
}

fn oda_istegi(sunucu: &str, yol: &str, veri: Value) -> Result<Giris, OdaHatasi> {
    // Önce uyandır: uyuyan sunucu ilk isteği bekletir
    let (kod, bilgi) = getir(&format!("{sunucu}/api/bilgi"), UYANMA).map_err(|h| match h {
        // Yanlış yazılmış adres de "bulunamadı" der; yalnızca bilinen adreste internet sorunu sayılır
        AgHatasi::Internet if sunucu == SUNUCU => OdaHatasi::Internet,
        _ => OdaHatasi::Sunucu,
    })?;
    if kod != 200 || !bilgi["adresler"].is_array() {
        return Err(OdaHatasi::Sunucu);
    }
    match gonder(&format!("{sunucu}{yol}"), &veri, Duration::from_secs(20)) {
        Ok((200, v)) => match (v["kod"].as_str(), v["id"].as_str()) {
            (Some(kod), Some(id)) => Ok(Giris { kod: kod.into(), id: id.into() }),
            _ => Err(OdaHatasi::Islem),
        },
        Ok((404, _)) => Err(OdaHatasi::OdaYok),
        Ok((503, _)) => Err(OdaHatasi::Dolu),
        _ => Err(OdaHatasi::Islem),
    }
}

pub fn oda_kur(sunucu: &str) -> Result<Giris, OdaHatasi> {
    oda_istegi(sunucu, "/api/oda", json!({}))
}

pub fn odaya_katil(sunucu: &str, kod: &str) -> Result<Giris, OdaHatasi> {
    oda_istegi(sunucu, "/api/katil", json!({ "kod": kod }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Hat {
    Iyi,
    /// Yeniden deneniyor.
    Zayif,
    /// Oda sunucuda yok; yeniden denenmez.
    Koptu,
}

struct Ortak {
    adres: String,
    giris: Giris,
    kurucu: bool,
    hat: AtomicU8,
    kapali: AtomicBool,
    uyandir: Uyandir,
}

impl Ortak {
    fn hat(&self, h: Hat) {
        let eski = self.hat.swap(h as u8, Relaxed);
        if eski != h as u8 {
            (self.uyandir)();
        }
    }
    fn koptu(&self) -> bool {
        self.hat.load(Relaxed) == Hat::Koptu as u8
    }
}

/// Alıcı (yoksa herkes ya da kurucu) ve mesaj.
pub type Giden = (Option<String>, Value);

/// Açık oda bağlantısı. Bırakılınca kapanır; sıradaki mesajlar yine de gönderilir.
pub struct Baglanti {
    ortak: Arc<Ortak>,
    giden: Sender<Giden>,
    gelen: Receiver<Value>,
}

impl Drop for Baglanti {
    fn drop(&mut self) {
        self.ortak.kapali.store(true, Relaxed);
    }
}

impl Baglanti {
    pub fn ac(sunucu: &str, giris: Giris, kurucu: bool, uyandir: Uyandir) -> Self {
        let ortak = Arc::new(Ortak { adres: sunucu.into(), giris, kurucu, hat: AtomicU8::new(Hat::Iyi as u8), kapali: AtomicBool::new(false), uyandir });
        let (giden, giden_al) = channel();
        let (gelen_ver, gelen) = channel();
        let o = ortak.clone();
        thread::spawn(move || gonderici(&o, giden_al));
        let o = ortak.clone();
        thread::spawn(move || dinleyici(&o, gelen_ver));
        Baglanti { ortak, giden, gelen }
    }

    pub fn kod(&self) -> &str {
        &self.ortak.giris.kod
    }
    pub fn giris(&self) -> &Giris {
        &self.ortak.giris
    }
    pub fn sunucu(&self) -> &str {
        &self.ortak.adres
    }

    /// Kurucudan tek bir cihaza (`kime`) ya da herkese; telefondan kurucuya.
    pub fn yolla(&self, m: Giden) {
        let _ = self.giden.send(m);
    }

    pub fn gelenler(&self) -> Vec<Value> {
        self.gelen.try_iter().collect()
    }

    pub fn hat(&self) -> Hat {
        match self.ortak.hat.load(Relaxed) {
            0 => Hat::Iyi,
            1 => Hat::Zayif,
            _ => Hat::Koptu,
        }
    }
}

/// Art arda aynı yere giden mesajlar tek istekte toplanır; sıra korunur.
fn topla(sira: &mut VecDeque<Giden>, sinir: usize) -> Giden {
    let (kime, ilk) = sira.pop_front().expect("sıra boş olamaz");
    let mut l = vec![ilk];
    while l.len() < sinir && sira.front().is_some_and(|(k, _)| *k == kime) {
        l.push(sira.pop_front().unwrap().1);
    }
    let mesaj = if l.len() == 1 { l.pop().unwrap() } else { json!({ "tip": "toplu", "liste": l }) };
    (kime, mesaj)
}

fn gonderici(o: &Ortak, kanal: Receiver<Giden>) {
    let mut sira = VecDeque::new();
    loop {
        if sira.is_empty() {
            match kanal.recv() {
                Ok(m) => sira.push_back(m),
                Err(_) => return,
            }
        }
        loop {
            match kanal.try_recv() {
                Ok(m) => sira.push_back(m),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        // Kurucu, telefondan toplu mesaj beklemez: telefonunkiler tek tek gider
        let (kime, mesaj) = topla(&mut sira, if o.kurucu { TOPLU_SINIR } else { 1 });
        tek_gonder(o, kime.as_deref(), &mesaj);
    }
}

fn tek_gonder(o: &Ortak, kime: Option<&str>, mesaj: &Value) {
    let mut veri = json!({ "oda": o.giris.kod, "id": o.giris.id, "mesaj": mesaj });
    if let Some(k) = kime {
        veri["kime"] = k.into();
    }
    let adres = format!("{}/api/gonder", o.adres);
    for deneme in 0..8u64 {
        if o.koptu() || deneme > 1 && o.kapali.load(Relaxed) {
            return;
        }
        match gonder(&adres, &veri, Duration::from_secs(10)) {
            Ok((200, _)) => return,
            // Oda ya da cihaz sunucuda yok: yeniden göndermek işe yaramaz; dinleyici durumu öğrenir
            Ok((400..=499, _)) => return,
            _ => {
                o.hat(Hat::Zayif);
                thread::sleep(Duration::from_millis((400 * (deneme + 1)).min(4000)));
            }
        }
    }
}

/// Sunucunun olay akışını (SSE) okur; koparsa yeniden bağlanır. Bu arada gelen mesajları sunucu saklar.
fn dinleyici(o: &Ortak, kanal: Sender<Value>) {
    let adres = format!("{}/api/olay?oda={}&id={}", o.adres, o.giris.kod, o.giris.id);
    let mut bekle = 1;
    while !o.kapali.load(Relaxed) {
        let cevap = istemci()
            .get(&adres)
            .config()
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_per_read(Some(SESSIZLIK))
            .build()
            .call();
        match cevap {
            Ok(r) if r.status() == 200 => {
                o.hat(Hat::Iyi);
                bekle = 1;
                for satir in BufReader::new(r.into_body().into_reader()).lines() {
                    let Ok(satir) = satir else { break };
                    if o.kapali.load(Relaxed) {
                        return;
                    }
                    let Some(v) = satir.strip_prefix("data: ").and_then(|s| serde_json::from_str(s).ok()) else { continue };
                    if kanal.send(v).is_err() {
                        return;
                    }
                    (o.uyandir)();
                }
            }
            Ok(r) if r.status() == 404 => {
                o.hat(Hat::Koptu);
                return;
            }
            _ => {}
        }
        if !o.kapali.load(Relaxed) {
            o.hat(Hat::Zayif);
            thread::sleep(Duration::from_secs(bekle));
            bekle = (bekle * 2).min(8);
        }
    }
}

/// Kullanıcının yazdığı sunucu adresini düzeltir; boşsa varsayılan.
pub fn adres_duzelt(t: &str) -> String {
    let t = t.trim().trim_end_matches('/');
    if t.is_empty() {
        SUNUCU.into()
    } else if t.starts_with("http://") || t.starts_with("https://") {
        t.into()
    } else {
        format!("https://{t}")
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn mesajlar_sirayla_toplanir() {
        let m = |k: Option<&str>, n: i32| (k.map(String::from), json!(n));
        let mut s = VecDeque::from([m(None, 1), m(None, 2), m(Some("a"), 3), m(None, 4)]);
        assert_eq!(topla(&mut s, 40), (None, json!({"tip": "toplu", "liste": [1, 2]})));
        assert_eq!(topla(&mut s, 40), (Some("a".into()), json!(3)));
        assert_eq!(topla(&mut s, 40), (None, json!(4)));
    }

    #[test]
    fn adres() {
        assert_eq!(adres_duzelt("  "), SUNUCU);
        assert_eq!(adres_duzelt("ornek.com/"), "https://ornek.com");
        assert_eq!(adres_duzelt("http://192.168.1.5:3000"), "http://192.168.1.5:3000");
    }
}
