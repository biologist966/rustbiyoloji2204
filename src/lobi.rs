//! Birlikte oyunun ekranları: oda kurma, odaya katılma, bağlantı uyarıları.

use crate::ag::{self, Baglanti, Giris, Hat, Is, OdaHatasi, Uyandir};
use crate::arac::*;
use crate::beden::*;
use crate::cizim::{Cizim, HARITA_BOY, HARITA_EN, Resim};
use crate::kayit::Oturum;
use crate::oda::{Oda, rol_oku};
use crate::oyun::{Ayar, Yurutucu};
use crate::ses::Tur;
use crate::uygulama::{Ekran, Kart, RolHal, Uygulama, rol_secimi};
use eframe::egui::*;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Kurucudan cevap gelmezse mesaj bu arayla yinelenir.
const YINELEME: Duration = Duration::from_secs(3);
/// Rol isteği en çok bu kadar yinelenir.
const ROL_DENEMESI: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Istek {
    Kur,
    Katil,
    /// Yarıda kalan oyuna dönüş; kimlik kayıttan gelir.
    Don,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Asama {
    #[default]
    Kod,
    Rol,
    Hazir,
}

/// Kurucunun gönderdiği bekleme odası bilgisi.
struct LobiBilgisi {
    dolu: Vec<Rol>,
    grup: usize,
    mutasyon: bool,
    arkadas: bool,
}

/// Aynı mesajın belli aralıklarla yinelenmesi.
struct Yineleme {
    son: Instant,
    sayi: u32,
}

impl Yineleme {
    /// Sırası geldiyse kaçıncı kez olduğunu verir.
    fn sira(y: &mut Option<Yineleme>) -> Option<u32> {
        let y = y.get_or_insert_with(|| Yineleme { son: Instant::now() - YINELEME, sayi: 0 });
        (y.son.elapsed() >= YINELEME).then(|| {
            y.son = Instant::now();
            y.sayi += 1;
            y.sayi
        })
    }
}

#[derive(Default)]
pub struct Cevrimici {
    /// "Oyunu kur" ekranı oda açmak için açıldı.
    pub kur: bool,
    /// Arkadaşla oyun; değilse öğretmen odası.
    pub arkadas: bool,
    is: Option<(Istek, Is<Result<Giris, OdaHatasi>>)>,
    hata: Option<(Istek, OdaHatasi)>,
    adres: String,
    bag: Option<Baglanti>,
    hat: Option<Hat>,
    /// Bağlantının düzeldiği an.
    duzeldi: Option<Instant>,

    /// Odayı kuran cihazda, oyun başlayana kadar.
    oda: Option<Oda>,

    // Odaya katılan cihazda
    kod: String,
    ad: String,
    not: String,
    asama: Asama,
    lobi: Option<LobiBilgisi>,
    benim: Option<Rol>,
    secilen: Option<Rol>,
    lobi_iste: Option<Yineleme>,
    rol_iste: Option<Yineleme>,
}

impl Cevrimici {
    pub fn yeni(kur: bool, arkadas: bool) -> Self {
        Cevrimici { kur, arkadas, ..Default::default() }
    }
}

impl Uygulama {
    pub fn uyandir(ctx: &Context) -> Uyandir {
        let ctx = ctx.clone();
        Arc::new(move || ctx.request_repaint())
    }

    fn istek_baslat(&mut self, ctx: &Context, istek: Istek) {
        let sunucu = self.kayit.sunucu_adresi();
        let kod = match istek {
            Istek::Don => self.kayit.oturum.as_ref().map_or(String::new(), |o| o.kod.clone()),
            _ => self.cev.kod.clone(),
        };
        self.cev.hata = None;
        self.cev.is = Some((istek, Is::baslat(Self::uyandir(ctx), move || match istek {
            Istek::Kur => ag::oda_kur(&sunucu),
            _ => ag::odaya_katil(&sunucu, &kod),
        })));
    }

    pub fn oda_ac(&mut self, ctx: &Context) {
        self.istek_baslat(ctx, Istek::Kur);
    }

    pub fn oyuna_don(&mut self, ctx: &Context) {
        self.istek_baslat(ctx, Istek::Don);
    }

    fn istek_bitti(&mut self, ctx: &Context, istek: Istek, sonuc: Result<Giris, OdaHatasi>) {
        let sunucu = self.kayit.sunucu_adresi();
        let kurucu = istek == Istek::Kur;
        let giris = match (sonuc, istek) {
            // Oda duruyor: eski kimlikle dönülür, kurucu rolü geri verir
            (Ok(_), Istek::Don) => {
                let Some(o) = self.kayit.oturum.clone() else { return };
                self.cev.benim = Some(o.rol);
                self.cev.asama = Asama::Hazir;
                self.git(Ekran::Katil);
                Giris { kod: o.kod, id: o.id }
            }
            (Ok(g), _) => g,
            (Err(OdaHatasi::OdaYok), Istek::Don) => {
                self.kayit.oturum = None;
                self.kayit.yaz();
                self.kart = Some(Kart::Uyari("Sorun var", "Bu oda kapanmış. Odayı kuran kişiden yeni kodu iste."));
                return;
            }
            (Err(OdaHatasi::OdaYok), _) => {
                self.cev.not = "Oda bulunamadı. Kodu kontrol edin.".into();
                return;
            }
            (Err(OdaHatasi::Dolu), _) => {
                self.kart = Some(Kart::Uyari("Sorun var", "Sunucu şu an dolu. Biraz sonra tekrar dene."));
                return;
            }
            (Err(h), _) => {
                self.cev.adres = sunucu;
                self.cev.hata = Some((istek, h));
                self.kart = Some(Kart::Baglanti);
                return;
            }
        };
        self.cev.bag = Some(Baglanti::ac(&sunucu, giris, kurucu, Self::uyandir(ctx)));
        self.cev.hat = None;
        self.cev.not.clear();
        match istek {
            Istek::Kur => {
                self.cev.oda = Some(Oda::yeni(self.cev.arkadas));
                self.git(Ekran::Lobi);
            }
            Istek::Katil => {
                self.cev.asama = Asama::Rol;
                self.cev.lobi = None;
                self.cev.lobi_iste = None;
            }
            Istek::Don => {}
        }
    }

    /// Odadan çıkar. Kurucu çıkarsa oda herkes için kapanır.
    pub fn odadan_cik(&mut self) {
        let eski = std::mem::take(&mut self.cev);
        if let Some(b) = &eski.bag
            && eski.kur
        {
            b.yolla((None, json!({ "tip": "kapandi" })));
        }
        self.cev = Cevrimici::yeni(eski.kur, eski.arkadas);
    }

    pub fn oturumu_unut(&mut self) {
        if self.kayit.oturum.take().is_some() {
            self.kayit.yaz();
        }
    }

    /// Ağdan gelenleri işler, gidecekleri yollar. Her karede bir kez çağrılır.
    pub fn baglantiyi_isle(&mut self, ctx: &Context) {
        if let Some((istek, is)) = &self.cev.is {
            ctx.request_repaint_after_secs(0.5);
            if let Some(s) = is.bak() {
                let istek = *istek;
                self.cev.is = None;
                self.istek_bitti(ctx, istek, s);
            }
        }
        let Some(bag) = &self.cev.bag else { return };
        let (gelen, hat) = (bag.gelenler(), bag.hat());
        for v in gelen {
            self.mesaj_geldi(v);
        }
        self.hat_degisti(hat);
        if self.cev.oda.is_none() && self.masa.is_none() && self.cev.asama != Asama::Kod {
            self.lobi_yinele();
            ctx.request_repaint_after_secs(1.0);
        }
        self.gonderilecekler();
    }

    /// Bekleyen mesajları ağa verir; oyun ekranından sonra bir kez daha çağrılır ki kare beklemesin.
    pub fn gonderilecekler(&mut self) {
        let Some(bag) = &self.cev.bag else { return };
        if let Some(o) = &mut self.cev.oda {
            o.giden.drain(..).for_each(|m| bag.yolla(m));
        }
        if let Some(m) = &self.masa {
            m.y.gidenler().into_iter().for_each(|m| bag.yolla(m));
        }
    }

    fn mesaj_geldi(&mut self, v: Value) {
        if let Some(m) = &self.masa {
            return m.y.mesaj(v);
        }
        if let Some(o) = &mut self.cev.oda {
            return o.isle(&v, &self.kayit.ayar, None);
        }
        if self.cev.kur {
            return; // oyun bitti, sonuç ekranındayız
        }
        let c = &mut self.cev;
        match v["tip"].as_str().unwrap_or("") {
            "toplu" => {
                for x in v["liste"].as_array().into_iter().flatten() {
                    self.mesaj_geldi(x.clone());
                }
            }
            "lobi" => {
                c.lobi = Some(LobiBilgisi {
                    dolu: v["dolu"].as_array().into_iter().flatten().filter_map(rol_oku).collect(),
                    grup: v["grup"].as_u64().unwrap_or(4) as usize,
                    mutasyon: v["mut"] == true,
                    arkadas: v["arkadas"] != false,
                });
                if c.secilen.is_none() {
                    c.not.clear();
                }
            }
            "kabul" => {
                let Some(rol) = rol_oku(&v["rol"]) else { return };
                c.benim = Some(rol);
                c.secilen = None;
                c.not.clear();
                c.asama = Asama::Hazir;
                if let Some(b) = &c.bag {
                    let Giris { kod, id } = b.giris().clone();
                    self.kayit.oturum = Some(Oturum::yeni(kod, id, rol));
                    self.kayit.yaz();
                }
                self.ses.cal(Tur::Dogru);
            }
            "red" => {
                c.secilen = None;
                c.not = v["neden"].as_str().unwrap_or("Bu rol alınamadı.").into();
            }
            "basla" => {
                if let Some(rol) = rol_oku(&v["ben"]).or(c.benim) {
                    c.benim = Some(rol);
                    self.oyna(Yurutucu::uzak(&v, rol));
                }
            }
            "kapandi" => self.oda_kapandi("Oyun bitirildi", "Odayı kuran kişi oyunu bitirdi."),
            _ => {}
        }
    }

    /// Oda artık yok: ana menüye dönülür.
    pub fn oda_kapandi(&mut self, baslik: &'static str, neden: &'static str) {
        if matches!(self.ekran, Ekran::Son | Ekran::Yanlislar | Ekran::Rapor) {
            return; // oyun zaten bitti
        }
        self.oturumu_unut();
        self.cev = Cevrimici::default();
        self.masa = None;
        self.git(Ekran::Ana);
        self.kart = Some(Kart::Uyari(baslik, neden));
    }

    fn hat_degisti(&mut self, hat: Hat) {
        let onceki = self.cev.hat.replace(hat);
        if onceki == Some(hat) || onceki.is_none() && hat == Hat::Iyi {
            return;
        }
        match hat {
            Hat::Iyi => self.cev.duzeldi = Some(Instant::now()),
            Hat::Zayif => {}
            Hat::Koptu => {
                if let (true, Some(m)) = (self.cev.kur, &self.masa) {
                    // Telefonlar gitti ama oyun bu cihazda: bilgisayarla sürer
                    m.y.telefonlar_koptu();
                    self.kart = Some(Kart::Uyari("Bağlantı koptu", "Oda kapandı. Oyun bu cihazda sürüyor; telefonların yerine bilgisayar oynuyor."));
                } else if self.cev.kur {
                    self.oda_kapandi("Bağlantı koptu", "Sunucuyla bağlantı koptu. İnternet bağlantını kontrol edip odayı yeniden kur.");
                } else {
                    self.oda_kapandi("Bağlantı koptu", "Oda kapandı ya da sunucuyla bağlantı koptu. İnternet bağlantını kontrol edip odaya yeniden katıl.");
                }
            }
        }
    }

    /// Kurucunun ekranı kapalıysa cevap gecikir; istekler birkaç saniyede bir yinelenir.
    fn lobi_yinele(&mut self) {
        let c = &mut self.cev;
        let Some(bag) = &c.bag else { return };
        if c.asama != Asama::Rol {
            return;
        }
        if c.lobi.is_none()
            && let Some(n) = Yineleme::sira(&mut c.lobi_iste)
        {
            bag.yolla((None, json!({ "tip": "lobiiste" })));
            if n == 4 {
                c.not = "Oda kurucusuna ulaşılmayı bekliyor… Kurucunun telefonunda oyun ekranı açık olmalı.".into();
            }
        }
        if let Some(rol) = c.secilen
            && let Some(n) = Yineleme::sira(&mut c.rol_iste)
        {
            if n > ROL_DENEMESI {
                c.secilen = None;
                c.not = "Oda kurucusundan cevap gelmedi. Rolünü yeniden seç.".into();
            } else {
                bag.yolla((None, json!({ "tip": "rolsec", "rol": rol, "ad": c.ad.trim() })));
            }
        }
    }

    // ---------- Bekleme odası (kurucu) ----------

    pub fn lobi_ekrani(&mut self, ui: &mut Ui) {
        let (Some(bag), Some(oda)) = (&self.cev.bag, &mut self.cev.oda) else { return self.git(Ekran::Kurulum) };
        let ayar = &self.kayit.ayar;
        let (basla, mutasyon) = lobi_ciz(ui, &mut self.cizim, ayar, oda, bag, true);
        if let Some(r) = mutasyon {
            self.kart = Some(Kart::Mutasyon(r));
        }
        if !basla {
            return;
        }
        if oda.arkadas && oda.ben.is_none() {
            self.kart = Some(Kart::Uyari("Rolünü seç", "Önce kendi rolünü seç."));
            return;
        }
        let oda = self.cev.oda.take().unwrap();
        // Öğretmen odasında yalnızca seçtiği sorular sorulur
        let secili = (!oda.arkadas).then(|| self.kayit.kendi.secilenler());
        let y = Yurutucu::oda_oyunu(self.kayit.ayar.clone(), oda, secili, rand::random());
        self.oyna(y);
    }

    // ---------- Odaya katılma ----------

    pub fn katil_ekrani(&mut self, ui: &mut Ui) {
        let mut katil = false;
        let mesgul = self.cev.is.is_some();
        let v = &mut self.cev;
        let c = &mut self.cizim;
        sutun(ui, "katil", if v.asama == Asama::Rol { 560.0 } else { 400.0 }, |ui| {
            yazi(ui, "Odaya katıl", el(36.0), VURGU_GOLGE);
            match v.asama {
                Asama::Kod => {
                    yazi(ui, "Oda kodu", el(20.0), MUREKKEP);
                    let k = YaziKutusu { ad: "Oda kodu", ipucu: "0000", tur: YaziTuru::Sayi, en_cok: 4, boy: 34.0 }.goster(ui, &mut v.kod);
                    // Bilgisayarda ekran açılınca hemen yazılabilsin
                    if ui.memory(|m| m.focused().is_none()) && v.kod.is_empty() {
                        k.request_focus();
                    }
                    yazi(ui, "Grup adı (isteğe bağlı)", el(20.0), MUREKKEP);
                    YaziKutusu { ad: "Grup adı", ipucu: "Örneğin 10-A 1. grup", tur: YaziTuru::Satir, en_cok: 20, boy: 22.0 }.goster(ui, &mut v.ad);
                    if !v.not.is_empty() {
                        yazi(ui, v.not.as_str(), el(18.0), YANLIS);
                    }
                    ui.add_enabled_ui(!mesgul, |ui| {
                        katil = Dugme::ana(if mesgul { "Bağlanılıyor…" } else { "Katıl" }).goster(ui, c).clicked();
                    });
                    katil |= !mesgul && self.kart.is_none() && ui.input(|i| i.key_pressed(Key::Enter));
                }
                Asama::Rol => {
                    yazi(ui, "Grubunun rolünü seç.", el(18.0), SOLUK);
                    let (dolu, sinir, mutasyon) = v.lobi.as_ref().map_or((&[][..], 4, false), |l| (&l.dolu[..], l.grup, l.mutasyon));
                    let tam = dolu.len() >= sinir;
                    if tam {
                        v.not = "Oda dolu.".into();
                    }
                    if !v.not.is_empty() {
                        yazi(ui, v.not.as_str(), el(18.0), if v.secilen.is_some() { SOLUK } else { YANLIS });
                    }
                    let (rol, bilgi) = rol_secimi(ui, c, mutasyon, |r| match r {
                        r if dolu.contains(&r) => (RolHal::Kapali, "Başka bir grup aldı"),
                        r if tam => (RolHal::Kapali, r.bilgi()),
                        r if v.secilen == Some(r) => (RolHal::Secili, r.bilgi()),
                        r => (RolHal::Acik, r.bilgi()),
                    });
                    if let Some(r) = bilgi {
                        self.kart = Some(Kart::Mutasyon(r));
                    }
                    if let Some(r) = rol {
                        v.secilen = Some(r);
                        v.rol_iste = None;
                        v.not = format!("{} seçildi, onay bekleniyor…", r.ad());
                        ui.ctx().request_repaint();
                    }
                }
                Asama::Hazir => {
                    ui.add_space(30.0);
                    if let Some(r) = v.benim {
                        let t = ui.input(|i| i.time) as f32;
                        let (yer, _) = ui.allocate_exact_size(vec2(ui.available_width(), 110.0), Sense::hover());
                        rol_ciz(ui.painter(), c, r, yer.center() - vec2(0., 5.0 * (1.0 - (t * 4.5).cos())), 90.0);
                        ui.ctx().request_repaint_after_secs(1.0 / 30.0);
                    }
                    // Oyun başlayınca harita beklemeden görünsün
                    let ekran = ui.ctx().content_rect().size();
                    c.doku_arkada(ui.ctx(), Resim::Harita, (ekran.x / HARITA_EN).min(ekran.y / HARITA_BOY) * ui.pixels_per_point());
                    yazi_orta(ui, "Hazırsın!", el(30.0), MUREKKEP);
                    let ogretmen = v.lobi.as_ref().is_some_and(|l| !l.arkadas);
                    yazi_orta(ui, if ogretmen { "Öğretmen oyunu başlatınca harita burada açılacak." } else { "Oyun birazdan başlayacak." }, el(18.0), SOLUK);
                }
            }
        });
        if katil {
            self.cev.not.clear();
            if self.cev.kod.len() == 4 {
                self.istek_baslat(ui.ctx(), Istek::Katil);
            } else {
                self.cev.not = "Oda kodu 4 rakamdır.".into();
            }
        }
    }

    // ---------- Bağlantı kartları ----------

    /// Sunucu uyuyorsa uyanması bir dakikayı bulur; geçen süre gösterilir.
    pub fn baglaniyor_karti(&mut self, ctx: &Context) {
        let Some((_, is)) = &self.cev.is else { return };
        let sn = is.bas.elapsed().as_secs_f32();
        if sn < 1.2 {
            return;
        }
        let c = &mut self.cizim;
        let vazgec = pencere(ctx, "baglaniyor", |ui| {
            yazi_orta(ui, "Bağlantı", el(17.0), VURGU_GOLGE);
            yazi_orta(ui, "Sunucuya bağlanılıyor…", el(30.0), MUREKKEP);
            yazi(ui, "Sunucu bir süredir kullanılmadıysa uyanması 1 dakika kadar sürebilir.", el(18.0), SOLUK);
            yazi_orta(ui, format!("{sn:.0} sn"), el(32.0), VURGU_GOLGE);
            Dugme::ikinci("Vazgeç").goster(ui, c).clicked()
        });
        if vazgec {
            self.cev.is = None;
        }
    }

    /// Bağlantı sorununu anlatır; adres değiştirilip yeniden denenebilir. Kart kapanacaksa `true`.
    pub fn baglanti_karti(&mut self, ui: &mut Ui) -> bool {
        let Some((istek, hata)) = self.cev.hata else { return true };
        let c = &mut self.cizim;
        yazi_orta(ui, "Bağlantı", el(17.0), VURGU_GOLGE);
        yazi_orta(ui, "Bağlanamadı", el(32.0), MUREKKEP);
        yazi(ui, match hata {
            OdaHatasi::Internet => "Bu cihazın internet bağlantısı yok. Wi-Fi ya da mobil veriyi açıp tekrar dene.",
            OdaHatasi::Islem => "Sunucu cevap verdi ama işlem tamamlanamadı. Tekrar dene.",
            _ => "Oyun sunucusuna ulaşılamadı. Sunucu kapalı olabilir ya da adresi yanlış olabilir.",
        }, el(18.0), SOLUK);
        yazi(ui, "Sunucu adresi", el(16.0), SOLUK);
        YaziKutusu { ad: "Sunucu adresi", ipucu: ag::SUNUCU, tur: YaziTuru::Adres, en_cok: 200, boy: 17.0 }.goster(ui, &mut self.cev.adres);
        let tekrar = Dugme::ana("Tekrar dene").goster(ui, c).clicked();
        let kapat = Dugme::ikinci("Kapat").goster(ui, c).clicked();
        if tekrar {
            self.kayit.sunucu_yaz(&self.cev.adres);
            self.istek_baslat(&ui.ctx().clone(), istek);
        } else if kapat {
            self.cev.hata = None;
        }
        tekrar || kapat
    }

    /// Bağlantı zayıflayınca ekranın altında uyarı.
    pub fn hat_uyarisi(&self, ctx: &Context) {
        let (t, r) = match self.cev.hat {
            Some(Hat::Zayif) => ("Bağlantı zayıf · tekrar deneniyor", renk(0xd98a00)),
            Some(Hat::Iyi) if self.cev.duzeldi.is_some_and(|t| t.elapsed().as_secs() < 2) => {
                ctx.request_repaint_after_secs(0.5);
                ("Bağlantı geri geldi", renk(0x2f7d4a))
            }
            _ => return,
        };
        let ekran = ctx.content_rect();
        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("hat")));
        let g = p.layout_no_wrap(t.into(), el(17.0), BEYAZ);
        let k = Rect::from_center_size(ekran.center_bottom() - vec2(0., 28.0), g.size() + vec2(32., 14.));
        p.rect_filled(k, 18, r);
        p.galley(k.center() - g.size() / 2.0, g, BEYAZ);
    }

    /// Ekran kapanmasın: kod paylaşılırken ya da kurucu beklenirken.
    pub fn odada(&self) -> bool {
        self.cev.bag.is_some()
    }
}

fn bos_yer(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
    let p = ui.painter();
    let k = r.shrink(2.0);
    let kose = [k.left_top(), k.right_top(), k.right_bottom(), k.left_bottom(), k.left_top()];
    p.extend(Shape::dashed_line(&kose, Stroke::new(2.0, CIZGI), 7.0, 5.0));
    p.text(k.left_top() + vec2(14., 6.), Align2::LEFT_TOP, "Boş yer", el(19.0), SOLUK);
    p.text(k.left_bottom() + vec2(14., -6.), Align2::LEFT_BOTTOM, "Kimse katılmazsa bilgisayar oynar", el(15.0), SOLUK);
}

fn kod_ciz(ui: &mut Ui, kod: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
    let k = Rect::from_center_size(r.center(), vec2(r.width().min(300.0), 92.0));
    golgeli(ui.painter(), k, 22, KART, CIZGI, 5.0);
    for (i, h) in kod.chars().enumerate() {
        let x = k.center().x + (i as f32 - 1.5) * 54.0;
        ui.painter().text(pos2(x, k.center().y), Align2::CENTER_CENTER, h, el(76.0), MUREKKEP);
    }
}

fn qr_ciz(ui: &mut Ui, metin: &str) {
    let Ok(q) = qrcodegen::QrCode::encode_text(metin, qrcodegen::QrCodeEcc::Medium) else { return };
    let n = q.size() + 8;
    // Kareler tam piksele otursun: kamera kolay okur
    let px = ui.pixels_per_point();
    let kare = (190.0 * px / n as f32).round().max(1.0) / px;
    let boy = kare * n as f32;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), boy), Sense::hover());
    let sol = ((r.center().x - boy / 2.0) * px).round() / px;
    let ust = (r.top() * px).round() / px;
    let k = Rect::from_min_size(pos2(sol, ust), Vec2::splat(boy));
    let p = ui.painter();
    golgeli(p, k, 12, BEYAZ, CIZGI, 3.0);
    let mut m = Mesh::default();
    for y in 0..q.size() {
        for x in (0..q.size()).filter(|&x| q.get_module(x, y)) {
            let yer = k.min + vec2((x + 4) as f32, (y + 4) as f32) * kare;
            m.add_colored_rect(Rect::from_min_size(yer, Vec2::splat(kare)), MUREKKEP);
        }
    }
    p.add(m);
}

/// Bekleme odası. "Oyunu başlat"a basıldı mı ve bilgisi istenen mutasyon.
pub fn lobi_ciz(ui: &mut Ui, c: &mut Cizim, ayar: &Ayar, oda: &mut Oda, bag: &Baglanti, dugme: bool) -> (bool, Option<Rol>) {
    let (kod, sunucu) = (bag.kod(), bag.sunucu());
    let (mut basla, mut mutasyon) = (false, None);
    sutun(ui, "lobi", 560.0, |ui| {
        yazi(ui, "Bekleme odası", el(36.0), VURGU_GOLGE);
        yazi_orta(ui, "Gruplar nerede olursa olsun bu kodla katılabilir.", el(18.0), SOLUK);
        kod_ciz(ui, kod);
        qr_ciz(ui, &format!("{sunucu}/?oda={kod}"));
        yazi_orta(ui, "Telefon kamerasıyla okut, doğrudan katıl", el(16.0), SOLUK);
        kart(ui, ZEMIN2, |ui| {
            let kim = if oda.arkadas { "Arkadaşların" } else { "Gruplar" };
            yazi_orta(ui, format!("{kim} Cebimdeki Biyoloji uygulamasında “Odaya katıl”a basıp bu kodu girsin."), el(19.0), MUREKKEP);
            yazi_orta(ui, format!("Uygulaması olmayan tarayıcıdan açabilir: {sunucu}"), el(16.0), SOLUK);
        });
        if oda.arkadas {
            yazi(ui, "Sen hangi rolde oynayacaksın?", el(24.0), MUREKKEP);
            let hal = |r: Rol| match r {
                r if oda.uzak_mi(r) => (RolHal::Kapali, "Arkadaşın seçti"),
                r if oda.ben == Some(r) => (RolHal::Secili, "Senin rolün"),
                r => (RolHal::Acik, r.bilgi()),
            };
            let (rol, bilgi) = rol_secimi(ui, c, ayar.mutasyon, hal);
            mutasyon = bilgi;
            if rol.is_some() {
                oda.ben = rol;
                oda.lobi_yay(ayar);
            }
        }
        let mut satir = |rol: Rol, alt: String| kart(ui, KART, |ui| {
            ui.horizontal(|ui| {
                rol_koy(ui, c, rol, 40.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    yazi(ui, rol.ad(), el(20.0), MUREKKEP);
                    yazi(ui, alt, el(16.0), SOLUK);
                });
            });
        });
        if let Some(b) = oda.ben {
            satir(b, "Oda kurucusu · bu cihaz".into());
        }
        for r in Rol::HEPSI {
            if let Some(t) = &oda.telefon[r as usize] {
                satir(r, format!("{} · telefondan", if t.ad.is_empty() { "Grup" } else { &t.ad }));
            }
        }
        for _ in oda.dolu().len()..ayar.grup {
            bos_yer(ui);
        }
        basla = dugme && Dugme::ana("Oyunu başlat").goster(ui, c).clicked();
        let s = ayar.sinif.iter().map(|s| format!("{s}.")).collect::<Vec<_>>().join(", ");
        yazi_orta(ui, format!("{} grup · {s} sınıf · soru başına {} sn", ayar.grup, ayar.sure), el(16.0), SOLUK);
    });
    (basla, mutasyon)
}
