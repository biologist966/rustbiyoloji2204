//! Menüler ve ekranlar arası geçiş.

use crate::arac::*;
use crate::beden::*;
use crate::cizim::{Cizim, Resim};
use crate::coklu::Coklu;
use crate::guncel::{Denetim, SURUM};
use crate::hesap::HesapEkrani;
use crate::kayit::*;
use crate::lobi::Cevrimici;
use crate::masa::{Hal, Masa, secenek};
use crate::oyun::*;
use crate::rapor::Rapor;
use crate::ses::{Ses, Tur};
use crate::sorular::*;
use crate::sorularim::{Sorularim, oda_sorulari};
use crate::telefon;
use crate::uc::{Uc, zayif_cihaz};
use eframe::egui::*;
use rand::seq::SliceRandom;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ekran {
    Ana,
    Kurulum,
    Roller,
    Seri,
    Masa,
    Son,
    Yanlislar,
    Rapor,
    Gunluk,
    /// Hesap ve rekorlar.
    Hesap,
    /// Bekleme odası (odayı kuran cihaz).
    Lobi,
    /// Odaya katılma.
    Katil,
    /// Öğretmenin birden fazla odası.
    Coklu,
    SoruEkle,
    Havuz,
    YapayZeka,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kart {
    Kurallar,
    Mutasyon(Rol),
    Menu,
    Ses,
    /// Başlık ve açıklama.
    Uyari(&'static str, &'static str),
    /// Sunucuya bağlanılamadı.
    Baglanti,
    OdalariKapat,
    /// Yeni sürüm var.
    Guncelle,
}

/// Biten oyunun son hâli.
struct Son {
    durum: Durum,
    yeni_rekor: bool,
    bas: f64,
    rapor: Option<Rapor>,
    kopyalandi: Option<f64>,
}

struct Gunluk {
    sinif: u8,
    sorular: Vec<(&'static Soru, [usize; 4])>,
    i: usize,
    dogru: u32,
    secilen: Option<usize>,
    yanlis: Vec<Yanlis>,
    /// Bitince: bugünkü en iyi sonuç mu?
    bitti: Option<bool>,
}

pub struct Uygulama {
    pub cizim: Cizim,
    pub ses: Ses,
    pub kayit: Kayit,
    pub ekran: Ekran,
    pub kart: Option<Kart>,
    pub masa: Option<Masa>,
    pub cev: Cevrimici,
    pub coklu: Option<Coklu>,
    pub sor: Sorularim,
    ek_acik: bool,
    ayar_acik: bool,
    son: Option<Son>,
    gunluk: Option<Gunluk>,
    acik_tema: HashSet<(u8, &'static str)>,
    pub hesap: HesapEkrani,
    pub guncel: Denetim,
    pub sifirla_onay: bool,
}

pub const SINIFLAR: [u8; 3] = [9, 10, 11];

impl Uygulama {
    pub fn yeni(cc: &eframe::CreationContext<'_>) -> Self {
        bicim_kur(&cc.egui_ctx);
        let kayit = Kayit::oku();
        telefon::hazirla(&cc.egui_ctx);
        let mut cizim = Cizim::yeni();
        cizim.hafif = kayit.hafif.unwrap_or_else(zayif_cihaz);
        cizim.uc = cc.gl.clone().and_then(|gl| Uc::yeni(gl, cizim.hafif, kayit.katman));
        Uygulama {
            cizim,
            ses: Ses::yeni(),
            kayit,
            ekran: Ekran::Ana,
            kart: None,
            masa: None,
            cev: Cevrimici::default(),
            coklu: None,
            sor: Sorularim::default(),
            ek_acik: false,
            ayar_acik: false,
            son: None,
            gunluk: None,
            acik_tema: HashSet::new(),
            hesap: HesapEkrani::default(),
            guncel: Denetim::default(),
            sifirla_onay: false,
        }
    }

    pub fn git(&mut self, e: Ekran) {
        self.ekran = e;
        self.sifirla_onay = false;
        self.kayit.yaz();
    }

    pub fn oyna(&mut self, y: Yurutucu) {
        self.masa = Some(Masa::yeni(y));
        self.son = None;
        self.git(Ekran::Masa);
    }

    /// Ana menüye döner; açık oda varsa bırakılır.
    fn ana_menu(&mut self) {
        self.odadan_cik();
        self.cev = Cevrimici::default();
        self.git(Ekran::Ana);
    }

    /// Bir önceki ekran; oyun içindeyse menü kartı.
    fn geri(&mut self) {
        match self.ekran {
            Ekran::Ana => telefon::arkaya_al(),
            Ekran::Masa => self.kart = Some(Kart::Menu),
            Ekran::Coklu => {
                if !self.coklu_geri() {
                    self.kart = Some(Kart::OdalariKapat);
                }
            }
            Ekran::Roller => self.git(Ekran::Kurulum),
            Ekran::SoruEkle | Ekran::Havuz | Ekran::YapayZeka if self.sor.kurulumdan => self.git(Ekran::Kurulum),
            Ekran::Yanlislar | Ekran::Rapor => self.git(Ekran::Son),
            Ekran::Gunluk if self.gunluk.is_some() => self.gunluk = None,
            Ekran::Lobi => {
                self.odadan_cik();
                self.git(Ekran::Kurulum);
            }
            _ => self.ana_menu(),
        }
    }

    // ---------- Üst çubuk ----------

    fn ust_cubuk(&mut self, ui: &mut Ui) {
        let tum = ui.available_rect_before_wrap();
        let en = tum.width().min(if genis_mi(ui.ctx().content_rect().size()) { 1080.0 } else { 520.0 });
        let r = Rect::from_min_size(pos2(tum.center().x - en / 2.0, tum.top()), vec2(en, 58.0));
        ui.allocate_rect(Rect::from_min_size(tum.min, vec2(tum.width(), 58.0)), Sense::hover());
        let mut sol = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(12., 6.))).layout(Layout::left_to_right(Align::Center)));
        let ses = if self.kayit.ses.muzik || self.kayit.ses.efekt { simge::SES } else { simge::SESSIZ };
        let mut ses_kart = false;
        match self.ekran {
            Ekran::Ana => ses_kart = hap(&mut sol, &mut self.cizim, ses, "Ses").clicked(),
            Ekran::Masa => {
                if hap(&mut sol, &mut self.cizim, simge::EV, if en < 420.0 { "" } else { "Ana menü" }).clicked() {
                    self.kart = Some(Kart::Menu);
                }
                if let Some(m) = &self.masa {
                    sol.add_space(6.0);
                    sol.label(RichText::new(m.evre_yazisi()).font(el(21.0)));
                }
            }
            _ => {
                if hap(&mut sol, &mut self.cizim, simge::GERI, "Geri").clicked() {
                    self.geri();
                }
            }
        }
        let mut sag = ui.new_child(UiBuilder::new().id_salt("sag").max_rect(r.shrink2(vec2(12., 6.))).layout(Layout::right_to_left(Align::Center)));
        if self.ekran != Ekran::Ana {
            ses_kart = hap(&mut sag, &mut self.cizim, ses, "Ses").clicked();
        }
        if ses_kart {
            self.kart = Some(Kart::Ses);
        }
        let durak = self.masa.as_ref().filter(|m| self.ekran == Ekran::Masa && m.duraklatilir());
        if let Some(m) = durak && hap(&mut sag, &mut self.cizim, simge::DURAK, if en < 480.0 { "" } else { "Duraklat" }).on_hover_text("Oyunu duraklat").clicked() {
            m.y.durakla(true);
        }
        if self.ekran == Ekran::Ana && hap(&mut sag, &mut self.cizim, simge::KISI, "Hesabım").clicked() {
            self.hesaba_git();
        }
    }

    // ---------- Ana ekran ----------

    fn ana(&mut self, ui: &mut Ui) {
        let genis = genis_mi(ui.ctx().content_rect().size());
        sutun(ui, "ana", if genis { 980.0 } else { 460.0 }, |ui| {
            if genis {
                let boy = ui.available_height() - 40.0;
                ui.add_space((ui.available_height() - 540.0).max(0.0) / 2.0);
                ui.spacing_mut().item_spacing.x = 32.0;
                ui.columns_const(|[a, b]| {
                    a.spacing_mut().item_spacing.x = 8.0;
                    b.spacing_mut().item_spacing.x = 12.0;
                    self.vitrin(a, boy.clamp(280.0, 440.0));
                    b.add_space(if boy < 440.0 { 0.0 } else { 30.0 });
                    self.ana_dugmeler(b);
                });
            } else {
                // Düğmeler de ilk bakışta görünsün diye resim kalan yere göre kısalır
                self.vitrin(ui, (ui.available_height() - 440.0).clamp(280.0, 440.0));
                ui.add_space(12.0);
                self.ana_dugmeler(ui);
            }
        });
    }

    fn vitrin(&mut self, ui: &mut Ui, boy: f32) {
        let en = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(en, boy), Sense::hover());
        golgeli(ui.painter(), r, 30, renk(0xe85f2c), renk(0xc04a1c), 5.0);
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let b = |x: f32, y: f32| r.min + vec2(x * en, y * r.height());
        for (x, y, boy, h) in [(0.12, 0.25, 58., 0xf27a49), (0.86, 0.62, 66., 0xf27a49), (0.85, 0.14, 30., 0xf27a49), (0.14, 0.8, 42., 0xf27a49), (0.1, 0.22, 16., 0xd95322), (0.88, 0.58, 19., 0xd95322), (0.15, 0.81, 13., 0xd95322)] {
            p.circle_filled(b(x, y), boy, renk(h));
        }
        let puntolar = (en / 8.2).min(54.0);
        p.text(b(0.5, 0.1) + vec2(0., 3.), Align2::CENTER_CENTER, "Cebimdeki Biyoloji", el(puntolar), renk(0xa83c12));
        p.text(b(0.5, 0.1), Align2::CENTER_CENTER, "Cebimdeki Biyoloji", el(puntolar), BEYAZ);
        let mut is = text::LayoutJob::simple("Gruplar aynı vücutta yarışıyor. Soruya en hızlı doğru cevabı veren kazanır.".into(), el(19.0), BEYAZ, 300.0);
        is.halign = Align::Center;
        let g = p.layout_job(is);
        p.galley(b(0.5, 0.1) + vec2(0., puntolar * 0.62), g, BEYAZ);
        // Vücudun üst yarısı; altı vitrinin kenarında kesilir
        let govde_en = 236.0;
        let alcak = boy < 400.0;
        let ust = r.top() + if alcak { 118.0 } else { 140.0 };
        let boy_goster = r.bottom() - ust;
        let govde_boy = govde_en * 330.0 / 260.0;
        let oran = (boy_goster / govde_boy).min(1.0);
        if let Some(doku) = self.cizim.doku_arkada(ui.ctx(), Resim::Vitrin, govde_en / 260.0 * ui.pixels_per_point()) {
            p.image(doku, Rect::from_min_size(pos2(r.center().x - govde_en / 2.0, ust), vec2(govde_en, govde_boy * oran)), Rect::from_min_max(pos2(0., 0.), pos2(1., oran)), BEYAZ);
        }
        let t = ui.input(|i| i.time) as f32;
        let (y1, y2, yaricap) = if alcak { (0.56, 0.84, 31.0) } else { (0.46, 0.76, 36.0) };
        for (i, (x, y)) in [(0.13, y1), (0.87, y1), (0.13, y2), (0.87, y2)].into_iter().enumerate() {
            let m = b(x, y) + vec2(0., -4.0 * (1.0 - (t * 2.6 + i as f32 * 1.4).cos()));
            p.circle_filled(m + vec2(0., 4.), yaricap, renk(0xa83c12));
            p.circle_filled(m, yaricap, ZEMIN);
            rol_ciz(&p, &mut self.cizim, Rol::HEPSI[i], m, yaricap * 1.55);
        }
        ui.ctx().request_repaint_after_secs(1.0 / 30.0);
    }

    fn ana_dugmeler(&mut self, ui: &mut Ui) {
        self.guncelle_dugmesi(ui);
        let c = &mut self.cizim;
        let mut hedef = None;
        let mut oda = None;
        let mut arac = None;
        let mut don = false;
        if let Some(o) = &self.kayit.oturum {
            let (zemin, golge) = o.rol.renk();
            don = Dugme::ana("Oyuna geri dön").alt(&format!("Oda {} · {}", o.kod, o.rol.ad())).renkler(zemin, golge).goster(ui, c).clicked();
        }
        if Dugme::ana("Odaya katıl").alt("Öğretmenin ya da arkadaşının verdiği kodla").renkler(0xc9471a, 0x8f2f0d).boy(27.0, 84.0).simge(simge::TELEFON, 0xffffff, 0xc9471a).goster(ui, c).clicked() {
            hedef = Some(Ekran::Katil);
        }
        if Dugme::ikinci("Arkadaşla oyna").alt("Oda kur, sen de oyna").renkler(0xdfecfd, 0xa1c5f3).boy(22.0, 66.0).simge(simge::ARKADAS, 0x2f7de1, 0xffffff).goster(ui, c).clicked() {
            oda = Some(true);
        }
        ui.columns_const(|[a, b]| {
            if Dugme::ikinci("Tek cihazda oyna").alt("Bilgisayara karşı").renkler(0xdff2df, 0xa1cea6).boy(22.0, 116.0).simge(simge::EKRAN, 0x2f8a3d, 0xffffff).dikey().goster(a, c).clicked() {
                hedef = Some(Ekran::Kurulum);
            }
            if Dugme::ikinci("Seri modu").alt("Tek kişi, bota karşı").renkler(0xffeebb, 0xe3c57a).boy(22.0, 116.0).simge(simge::SIMSEK, 0xb07b00, 0xffffff).dikey().goster(b, c).clicked() {
                hedef = Some(Ekran::Seri);
            }
        });
        if Dugme::ikinci("Nasıl oynanır?").simge(simge::SORU, 0xffe4c7, 0x4a2c1f).boy(20.0, 50.0).goster(ui, c).clicked() {
            self.kart = Some(Kart::Kurallar);
        }
        let ok = if self.ek_acik { simge::YUKARI } else { simge::ASAGI };
        if Dugme::ikinci("Ek Ayarlar").renkler(0xffe4c7, 0xf1d3b5).simge(ok, 0xffe4c7, 0x4a2c1f).boy(20.0, 46.0).goster(ui, c).clicked() {
            self.ek_acik = !self.ek_acik;
        }
        if self.ek_acik {
            if Dugme::ikinci("Oda kur").alt("Tahta / öğretmen ekranı").goster(ui, c).clicked() {
                oda = Some(false);
            }
            for (t, alt, e) in [
                ("Soru ekle", "Kendi sorunu yaz", Ekran::SoruEkle),
                ("Havuzdan soru çek", "Ders kitabı sorularından seç", Ekran::Havuz),
                ("Yapay zekâ ile soru üret", "Gemini ile", Ekran::YapayZeka),
            ] {
                if Dugme::ikinci(t).alt(alt).goster(ui, c).clicked() {
                    arac = Some(e);
                }
            }
            if Dugme::ikinci("Günün soruları").alt("Her gün havuzdan 20 soru").goster(ui, c).clicked() {
                hedef = Some(Ekran::Gunluk);
            }
        }
        yazi_orta(ui, format!("9, 10 ve 11. sınıf biyoloji · Rust sürümü {SURUM}"), el(16.0), SOLUK);
        if don {
            self.oyuna_don(&ui.ctx().clone());
        }
        if let Some(e) = arac {
            self.sorulara_git(e, false);
        }
        if let Some(e) = hedef.or(oda.map(|_| Ekran::Kurulum)) {
            self.gunluk = None;
            self.cev = Cevrimici::yeni(oda.is_some(), oda == Some(true));
            self.git(e);
        }
    }

    // ---------- Oyun kurma ----------

    fn kurulum(&mut self, ui: &mut Ui) {
        let mut baslat = false;
        let mut arac = None;
        let kur = self.cev.kur;
        // Öğretmen odasında yalnızca kullanıcının seçtiği sorular sorulur
        let ogretmen = kur && !self.cev.arkadas;
        let sorular = if ogretmen { ek_sorular() } else { butun() };
        sutun(ui, "kurulum", 560.0, |ui| {
            let c = &mut self.cizim;
            let a = &mut self.kayit.ayar;
            yazi(ui, "Oyunu kur", el(36.0), VURGU_GOLGE);
            baslik(ui, "Sınıf seviyesi", "birden fazla seçilebilir");
            let mut sinif = None;
            izgara(ui, 3, &SINIFLAR, |ui, &s| {
                let n = sorular.iter().filter(|q| q.sinif == s).count();
                if Dugme::secenek(&format!("{s}. sınıf"), a.sinif.contains(&s)).alt(&format!("{n} soru")).goster(ui, c).clicked() {
                    sinif = Some(s);
                }
            });
            if let Some(s) = sinif {
                if !a.sinif.contains(&s) {
                    a.sinif.push(s);
                    a.sinif.sort();
                } else if a.sinif.len() > 1 {
                    a.sinif.retain(|&x| x != s);
                }
                a.konu_ayikla();
            }

            baslik(ui, "Konular", "hiçbiri seçilmezse hepsinden sorulur");
            konular(ui, c, &sorular, a, &mut self.acik_tema);

            baslik(ui, "Zorluk", "");
            let zor: Vec<Option<Zorluk>> = Zorluk::HEPSI.into_iter().map(Some).chain([None]).collect();
            izgara(ui, 4, &zor, |ui, &z| {
                if Dugme::secenek(z.map_or("Karışık", Zorluk::ad), a.zorluk == z).goster(ui, c).clicked() {
                    a.zorluk = z;
                }
            });
            baslik(ui, "Grup sayısı", "");
            izgara(ui, 3, &[2, 3, 4], |ui, &g| {
                if Dugme::secenek(&format!("{g} grup"), a.grup == g).goster(ui, c).clicked() {
                    a.grup = g;
                }
            });
            if ogretmen {
                baslik(ui, "Oda sayısı", "her odaya en fazla 4 öğrenci katılır; her soru bütün odalarda aynı anda sorulur");
                izgara(ui, 3, &[1usize, 2, 3, 4, 5, 6], |ui, &n| {
                    if Dugme::secenek(&format!("{n} oda"), a.oda == n).goster(ui, c).clicked() {
                        a.oda = n;
                    }
                });
            }
            baslik(ui, "Soru süresi", "okuma süresi ayrıca eklenir");
            izgara(ui, 4, &[10.0f32, 15.0, 20.0, 30.0], |ui, &s| {
                if Dugme::secenek(&format!("{s} sn"), a.sure == s).goster(ui, c).clicked() {
                    a.sure = s;
                }
            });
            // Ayrıntılar kapalı durur; özet kartı seçilenleri gösterir
            ui.add_space(6.0);
            let ok = if self.ayar_acik { simge::YUKARI } else { simge::ASAGI };
            if Dugme::ikinci("Ayarlar").renkler(0xffe4c7, 0xf1d3b5).simge(ok, 0xffe4c7, 0x4a2c1f).boy(21.0, 50.0).goster(ui, c).clicked() {
                self.ayar_acik = !self.ayar_acik;
            }
            if self.ayar_acik {
                baslik(ui, "Savunma", "");
                izgara(ui, 2, &[(false, "Kapalı", "tek soru, hızlı olan alır"), (true, "Açık", "3 soruluk karşılaşma")], |ui, &(v, t, alt)| {
                    if Dugme::secenek(t, a.savunma == v).alt(alt).goster(ui, c).clicked() {
                        a.savunma = v;
                    }
                });
                baslik(ui, "Vücut", "");
                izgara(ui, 2, &[(false, "2D vücut", "12 bölge"), (true, "3D vücut", "12 bölge, çevirerek seç")], |ui, &(v, t, alt)| {
                    if Dugme::secenek(t, a.uc_boyut == v).alt(alt).goster(ui, c).clicked() {
                        a.uc_boyut = v;
                    }
                });
                baslik(ui, "Mutasyonlar", "her rolün gerçek biyolojiye dayanan özel gücü");
                izgara(ui, 2, &[(false, "Kapalı", "sade oyun"), (true, "Açık", "roller güç kazanır")], |ui, &(v, t, alt)| {
                    if Dugme::secenek(t, a.mutasyon == v).alt(alt).goster(ui, c).clicked() {
                        a.mutasyon = v;
                    }
                });
            }
            ui.add_space(8.0);
            if ogretmen {
                oda_sorulari(ui, c, &mut self.kayit.kendi, a);
            }
            let uygun: Vec<_> = sorular.iter().filter(|q| if ogretmen { self.kayit.kendi.secili.contains(&q.id) } else { a.uygun(q) }).collect();
            let n = uygun.len();
            kart(ui, ZEMIN2, |ui| {
                let say = |k| uygun.iter().filter(|q| q.koken == k).count();
                let durum = |a| if a { "açık" } else { "kapalı" };
                let konu = if a.konu.is_empty() { String::new() } else { format!(", konu: {}", a.konu.join(", ")) };
                let mut t = format!(
                    "{} vücut (12 bölge), savunma {}, mutasyonlar {}, {} sınıf{konu}, zorluk: {}, {} grup, soru başına {} sn. ",
                    if a.uc_boyut { "3D" } else { "2D" }, durum(a.savunma), durum(a.mutasyon),
                    a.sinif.iter().map(|s| format!("{s}.")).collect::<Vec<_>>().join(", "),
                    a.zorluk.map_or("Karışık", Zorluk::ad), a.grup, a.sure,
                );
                if ogretmen {
                    t += &format!("{n} soru seçili; oyunda yalnızca bunlar sorulur.");
                } else {
                    let ek: Vec<_> = [(say(Koken::Kendi), "senin sorun"), (say(Koken::YapayZeka), "yapay zekâ sorusu")].into_iter()
                        .filter(|x| x.0 > 0).map(|(n, t)| format!("{n} tanesi {t}")).collect();
                    t += &format!("Bu seçimde {n} soru var{}.", if ek.is_empty() { String::new() } else { format!(" ({})", ek.join(", ")) });
                }
                yazi(ui, t, el(18.0), MUREKKEP);
                // Bir oyunda grup sayısına göre yaklaşık bu kadar soru gerekir
                if n < 8 + a.grup * 10 {
                    yazi(ui, if ogretmen { "Soru sayısı az: sorular biterse baştan tekrar eder." } else { "Soru sayısı az: önce aynı konudan başka zorluktaki sorular gelir, onlar da biterse sorular tekrar eder." }, el(17.0), renk(0xa4461c));
                }
            });
            // Arkadaşla oynarken soru araçları gösterilmez
            if !self.cev.arkadas {
                izgara(ui, 3, &[("Soru ekle", Ekran::SoruEkle), ("Havuzdan soru çek", Ekran::Havuz), ("Yapay zekâ ile soru", Ekran::YapayZeka)], |ui, &(t, e)| {
                    if Dugme::ikinci(t).boy(17.0, 60.0).goster(ui, c).clicked() {
                        arac = Some(e);
                    }
                });
            }
            baslat = Dugme::ana(if kur { "Oda aç" } else { "Rolleri seç" }).goster(ui, c).clicked();
        });
        if let Some(e) = arac {
            return self.sorulara_git(e, true);
        }
        if baslat && ogretmen && self.kayit.kendi.secili.is_empty() {
            self.kart = Some(Kart::Uyari("Soru seçilmedi", "Oda kurmadan önce “Sorulacak sorular” bölümünden oyunda sorulacak soruları işaretle. Kendi sorun yoksa “Havuzdan soru çek” ile ders kitabı sorularından seçebilir, “Soru ekle” ile yazabilir ya da “Yapay zekâ ile soru” ile Gemini'ye yazdırabilirsin."));
        } else if baslat && kur {
            self.kayit.yaz();
            if ogretmen && self.kayit.ayar.oda > 1 {
                self.coklu_ac(&ui.ctx().clone());
            } else {
                self.oda_ac(&ui.ctx().clone());
            }
        } else if baslat {
            self.git(Ekran::Roller);
        }
    }

    fn roller(&mut self, ui: &mut Ui) {
        let seri = self.ekran == Ekran::Seri;
        let mutasyon = !seri && self.kayit.ayar.mutasyon;
        let mut secilen = None;
        sutun(ui, "roller", 560.0, |ui| {
            if seri {
                yazi(ui, "Seri modu", el(36.0), VURGU_GOLGE);
                yazi(ui, "Her karşılaşmada sana ve bota aynı 3 soru gelir. Kazandıkça serin artar ve bot güçlenir; ilk yenilgide oyun biter.", el(18.0), SOLUK);
            } else {
                yazi(ui, "Rolünü seç", el(36.0), VURGU_GOLGE);
                yazi(ui, format!("Kalan rollerden {} tanesini bilgisayar alacak.", self.kayit.ayar.grup - 1), el(18.0), SOLUK);
            }
            let (rol, bilgi) = rol_secimi(ui, &mut self.cizim, mutasyon, |r| (RolHal::Acik, match (seri, r) {
                (false, _) => r.bilgi(),
                (true, Rol::Savunma) => "Savunan ol: bütün vücut senin, organlarını koru.",
                (true, _) => "Saldıran ol: bir uçtan gir, vücudu organ organ al.",
            }));
            secilen = rol;
            if let Some(r) = bilgi {
                self.kart = Some(Kart::Mutasyon(r));
            }
            if seri {
                let a = &self.kayit.ayar;
                let s = a.sinif.iter().map(|s| format!("{s}.")).collect::<Vec<_>>().join(", ");
                kart(ui, ZEMIN2, |ui| {
                    yazi(ui, format!("Sorular: {s} sınıf, {}. Soru başına {} sn.", a.zorluk.map_or("Karışık", Zorluk::ad).to_lowercase(), a.sure), el(18.0), MUREKKEP);
                    yazi(ui, "Bunları “Tek cihazda oyna” ekranındaki ayarlar belirler.", el(16.0), SOLUK);
                });
            }
        });
        if let Some(r) = secilen {
            let ayar = self.kayit.ayar.clone();
            let tohum = rand::random();
            self.oyna(if seri { Yurutucu::seri(ayar, r, tohum) } else { Yurutucu::oyun(ayar, r, tohum) });
        }
    }

    // ---------- Oyun ve sonu ----------

    fn masa_ekrani(&mut self, ui: &mut Ui, yan_ust: f32) {
        let durdu = self.kart.is_some();
        let Some(m) = &mut self.masa else { return self.git(Ekran::Ana) };
        if !m.goster(ui, &mut self.cizim, &self.ses, durdu, yan_ust) {
            return;
        }
        let durum = m.y.durum().clone();
        self.gonderilecekler(); // son mesaj da ("son") telefonlara gitsin
        if durum.kapandi {
            return self.oda_kapandi("Oyun bitirildi", "Odayı kuran kişi oyunu bitirdi.");
        }
        self.masa = None;
        let (yeni_rekor, sevinc) = match durum.ben {
            // Rekorlar yalnızca bilgisayara karşı oynanan oyunlardandır
            _ if durum.oda != OdaTuru::Yok => (false, true),
            None => (false, true),
            Some(ben) if durum.faz == Faz::Seri => {
                let y = self.kayit.rekor.seri_bitti(durum.seri, durum.dogru, ben);
                (y, y || durum.tum_vucut() == Some(ben))
            }
            Some(ben) => (self.kayit.rekor.oyun_bitti(durum.puan(ben), ben, durum.siralama()[0] == ben), true),
        };
        if durum.misafir {
            self.oturumu_unut();
        }
        self.ses.cal(if sevinc { Tur::Kazan } else { Tur::Yanlis });
        let rapor = if durum.misafir { None } else { Rapor::yeni(&durum) };
        self.son = Some(Son { durum, yeni_rekor, bas: ui.input(|i| i.time), rapor, kopyalandi: None });
        self.git(Ekran::Son);
        ui.ctx().request_repaint();
    }

    fn son_ekrani(&mut self, ui: &mut Ui) {
        let Some(son) = &self.son else { return self.git(Ekran::Ana) };
        let d = &son.durum;
        let t = (ui.input(|i| i.time) - son.bas) as f32;
        let seri = d.ben.filter(|_| d.faz == Faz::Seri);
        let sira = d.siralama();
        let c = &mut self.cizim;
        let mut hedef = None;
        sutun(ui, "son", 520.0, |ui| {
            if let Some(ben) = seri {
                let saldiran = ben != Rol::Savunma;
                let tam = saldiran && d.tum_vucut() == Some(ben);
                yazi_orta(ui, if tam { "Bütün vücut senin!" } else { "Seri bitti" }, el(40.0), VURGU_GOLGE);
                ui.vertical_centered(|ui| rol_koy(ui, c, ben, 90.0));
                yazi_orta(ui, d.seri.to_string(), el(72.0), MUREKKEP);
                yazi_orta(ui, format!("{} · {} doğru cevap", if saldiran { "organ aldın" } else { "saldırı savuşturdun" }, d.dogru), el(20.0), MUREKKEP);
                if let (false, Some(r)) = (son.yeni_rekor, self.kayit.rekor.seri_yeri(ben)) {
                    yazi_orta(ui, format!("Rekorun: {}", r.deger), el(18.0), SOLUK);
                }
            } else {
                siralama_ciz(ui, c, d, &sira, t);
            }
            if son.yeni_rekor {
                yazi_orta(ui, if seri.is_some() { "Yeni rekor!" } else { "Yeni puan rekoru!" }, el(24.0), renk(0x2f7d4a));
            }
            // Katılan cihaz yeni oyun kuramaz: odayı kuran kurar
            if !d.misafir && Dugme::ana(if seri.is_some() { "Tekrar oyna" } else { "Yeni oyun kur" }).goster(ui, c).clicked() {
                hedef = Some(if seri.is_some() { Ekran::Seri } else { Ekran::Kurulum });
            }
            let alt = if d.yanlis.is_empty() { "hiç yanlış yok".to_string() } else { format!("{} soru", d.yanlis.len()) };
            if d.ben.is_some() && Dugme::ikinci("Yanlışlarım").alt(&alt).goster(ui, c).clicked() {
                hedef = Some(Ekran::Yanlislar);
            }
            if son.rapor.is_some() && Dugme::ikinci("Öğretmen raporu").alt("konular ve gruplar").goster(ui, c).clicked() {
                hedef = Some(Ekran::Rapor);
            }
            if Dugme::ikinci("Ana menü").goster(ui, c).clicked() {
                hedef = Some(Ekran::Ana);
            }
        });
        let kutla = seri.is_none() || son.yeni_rekor || d.tum_vucut() == seri;
        if kutla && t < 5.0 {
            konfeti(ui, t, rol_renk(seri.unwrap_or(sira[0])));
            ui.ctx().request_repaint();
        }
        match hedef {
            Some(Ekran::Ana) => self.ana_menu(),
            Some(e @ (Ekran::Yanlislar | Ekran::Rapor)) => self.git(e),
            Some(e) => {
                self.odadan_cik();
                self.git(e);
            }
            None => {}
        }
    }

    fn yanlislar(&mut self, ui: &mut Ui) {
        sutun(ui, "yanlis", 560.0, |ui| {
            yazi(ui, "Yanlışlarım", el(36.0), VURGU_GOLGE);
            match &self.son {
                Some(s) if !s.durum.yanlis.is_empty() => s.durum.yanlis.iter().for_each(|y| yanlis_karti(ui, y)),
                _ => {
                    yazi(ui, "Bu oyunda hiç yanlış yapmadın.", el(20.0), MUREKKEP);
                }
            }
        });
    }

    // ---------- Günün soruları ----------

    fn gunluk_ekrani(&mut self, ui: &mut Ui) {
        let tarih = bugun();
        let Some(g) = &mut self.gunluk else {
            return sutun(ui, "gunluk", 560.0, |ui| {
                yazi(ui, "Günün soruları", el(36.0), VURGU_GOLGE);
                yazi(ui, tarih_uzun(&tarih), el(19.0), SOLUK);
                yazi(ui, "Sınıfını seç. Her soruda cevabını ver, doğrusunu ve açıklamasını gör. Aynı gün herkese aynı sorular gelir.", el(18.0), MUREKKEP);
                for s in SINIFLAR {
                    let alt = match self.kayit.gunluk.get(&tarih).and_then(|g| g.get(&s)) {
                        Some(d) => format!("Bugünkü en iyi: {d}/{GUN_ADET}"),
                        None => format!("{GUN_ADET} soru"),
                    };
                    if Dugme::ikinci(&format!("{s}. sınıf")).alt(&alt).boy(23.0, 64.0).goster(ui, &mut self.cizim).clicked() {
                        let mut r = rand::rng();
                        let mut sorular: Vec<_> = gunun_sorulari(&tarih, s).into_iter().map(|q| {
                            let mut sira = [0, 1, 2, 3];
                            sira.shuffle(&mut r);
                            (q, sira)
                        }).collect();
                        sorular.shuffle(&mut r);
                        self.gunluk = Some(Gunluk { sinif: s, sorular, i: 0, dogru: 0, secilen: None, yanlis: vec![], bitti: None });
                    }
                }
            });
        };
        let top = g.sorular.len();
        let mut kapat = None;
        if let Some(yeni) = g.bitti {
            sutun(ui, "gunluk-son", 560.0, |ui| {
                yazi_orta(ui, format!("{}. sınıf", g.sinif), el(22.0), SOLUK);
                yazi_orta(ui, format!("{} / {top}", g.dogru), el(64.0), MUREKKEP);
                yazi_orta(ui, "doğru", el(22.0), MUREKKEP);
                if yeni {
                    yazi_orta(ui, "Bugünkü en iyi sonucun!", el(22.0), renk(0x2f7d4a));
                }
                if Dugme::ana("Başka sınıf").goster(ui, &mut self.cizim).clicked() {
                    kapat = Some(Ekran::Gunluk);
                }
                if Dugme::ikinci("Ana menü").goster(ui, &mut self.cizim).clicked() {
                    kapat = Some(Ekran::Ana);
                }
                if !g.yanlis.is_empty() {
                    yazi(ui, "Yanlışların", el(26.0), MUREKKEP);
                }
                g.yanlis.iter().for_each(|y| yanlis_karti(ui, y));
            });
        } else {
            let (q, sira) = g.sorular[g.i];
            let mut secim = None;
            let mut ileri = false;
            sutun(ui, &format!("gunluk-soru-{}", g.i), 560.0, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}. sınıf · {} / {top}", g.sinif, g.i + 1)).font(el(20.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(format!("{} doğru", g.dogru)).font(el(20.0))));
                });
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
                ui.painter().rect_filled(r, 5, CIZGI);
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * g.i as f32 / top as f32, 10.0)), 5, VURGU2);
                kart(ui, KART, |ui| {
                    yazi(ui, format!("{} · {}", q.konu, q.zorluk.ad()), el(16.0), SOLUK);
                    yazi(ui, q.soru.as_str(), kalin(20.0), MUREKKEP);
                });
                for (i, &k) in sira.iter().enumerate() {
                    let hal = match g.secilen {
                        Some(_) if k == q.dogru => Hal::Dogru,
                        Some(s) if s == k => Hal::Yanlis,
                        _ => Hal::Normal,
                    };
                    let tus = [Key::Num1, Key::Num2, Key::Num3, Key::Num4][i];
                    if (secenek(ui, i, &q.secenekler[k], hal, g.secilen.is_none()).clicked() || ui.input(|x| x.key_pressed(tus))) && g.secilen.is_none() {
                        secim = Some(k);
                    }
                }
                if g.secilen.is_some() {
                    kart(ui, KART, |ui| {
                        yazi(ui, q.aciklama.as_str(), duz(16.0), MUREKKEP);
                        yazi(ui, format!("Kaynak: {}", q.kaynak), duz(13.0), SOLUK);
                    });
                    let d = Dugme::ana(if g.i + 1 < top { "Sonraki soru" } else { "Sonucu gör" }).goster(ui, &mut self.cizim);
                    ileri = d.clicked() || ui.input(|i| i.key_pressed(Key::Enter));
                }
            });
            if let Some(k) = secim {
                g.secilen = Some(k);
                if k == q.dogru {
                    g.dogru += 1;
                } else {
                    g.yanlis.push(Yanlis { soru: q, secilen: Some(k) });
                }
                self.ses.cal(if k == q.dogru { Tur::Dogru } else { Tur::Yanlis });
            }
            if ileri {
                g.secilen = None;
                g.i += 1;
                if g.i == top {
                    g.bitti = Some(self.kayit.gunluk_yaz(&tarih, g.sinif, g.dogru));
                    self.kayit.yaz();
                    if g.dogru as usize == top {
                        self.ses.cal(Tur::Kazan);
                    }
                }
            }
        }
        if let Some(e) = kapat {
            self.gunluk = None;
            self.git(e);
        }
    }

    // ---------- Kartlar ----------

    /// Öğretmen oyunu durdurunca bütün cihazlarda görünür.
    fn durak_karti(&mut self, ctx: &Context) {
        let Some(m) = self.masa.as_ref().filter(|_| self.ekran == Ekran::Masa && self.kart.is_none()) else { return };
        let ogretmen = m.duraklatilir();
        let durdu = m.y.durum().durakladi;
        let bosluk = ogretmen && ctx.input(|i| i.key_pressed(Key::Space));
        let mut devam = false;
        if durdu {
            pencere(ctx, "durak", |ui| {
                yazi_orta(ui, "Oyun duraklatıldı", el(34.0), MUREKKEP);
                yazi_orta(ui, if ogretmen { "Süreler durdu. Hazır olunca devam et." } else { "Öğretmen oyunu kısa bir süre durdurdu. Süren işlemiyor; öğretmen devam deyince kaldığın yerden sürecek." }, el(18.0), SOLUK);
                devam = ogretmen && Dugme::ana("Devam et").goster(ui, &mut self.cizim).clicked();
            });
        }
        if devam || bosluk {
            m.y.durakla(!durdu);
            ctx.request_repaint();
        }
    }

    fn kart_goster(&mut self, ctx: &Context) {
        let Some(k) = self.kart else { return };
        if matches!(k, Kart::Baglanti | Kart::Guncelle) {
            if pencere(ctx, "baglanti", |ui| if k == Kart::Guncelle { self.guncelle_karti(ui) } else { self.baglanti_karti(ui) }) {
                self.kart = None;
            }
            return;
        }
        let cikis = self.masa.as_ref().map(|m| m.y.durum()).and_then(|d| match (d.oda, d.misafir) {
            (OdaTuru::Yok, _) => None,
            (_, true) => Some("Bu oyundan çıkarsın. Grubun oyunda bilgisayara kalır."),
            _ => Some("Oyun bu odadaki herkes için biter; telefonlardaki oyuncular da oyundan çıkar."),
        });
        let c = &mut self.cizim;
        let mut kapat = false;
        let mut cik = false;
        let mut odalar = false;
        pencere(ctx, "kart", |ui| match k {
            Kart::Kurallar => {
                yazi_orta(ui, "Nasıl oynanır?", el(32.0), VURGU_GOLGE);
                for (b, t) in [
                    ("1. Başlangıç", "Her grup vücudun bir ucundan başlar."),
                    ("2. Yerleşme", "Herkese aynı soru gelir. Doğru bilenler hız sırasıyla boş organlara yerleşir; vücut dolana kadar sürer."),
                    ("3. Yayılma", "Her turda bir sıra sorusu gelir; herkes sırayla saldırır: önce doğru bilenler hız sırasıyla, sonra yanlış bilenler. Saldıran komşu bir rakip organı seçer. Organın sahibiyle aynı soruyu cevaplar; hızlı doğru bilen organı alır. (Ayarlarda savunma açıksa 3 soruluk karşılaşma olur.)"),
                    ("Kazanan", "Bütün vücudu ele geçiren grup kazanır. 30 turda kimse alamazsa en çok puanı toplayan kazanır."),
                    #[cfg(not(target_os = "android"))]
                    ("Klavye", "1-4 ile cevapla, Enter ile devam et, Esc ile menüyü aç."),
                ] {
                    yazi(ui, b, el(21.0), MUREKKEP);
                    yazi(ui, t, el(17.0), SOLUK);
                }
                kapat = Dugme::ana("Tamam").goster(ui, c).clicked();
            }
            Kart::Mutasyon(r) => {
                let m = r.mutasyon();
                yazi_orta(ui, format!("Mutasyon · {}", r.ad()), el(17.0), VURGU_GOLGE);
                ui.vertical_centered(|ui| rol_koy(ui, c, r, 56.0));
                yazi_orta(ui, m.ad, el(32.0), MUREKKEP);
                yazi_orta(ui, m.tur, el(17.0), renk(r.renk().1));
                yazi(ui, m.kisa, el(18.0), SOLUK);
                kart(ui, ZEMIN2, |ui| {
                    yazi(ui, "Biliyor muydun?", kalin(15.0), MUREKKEP);
                    yazi(ui, m.bio, duz(15.0), MUREKKEP);
                });
                kapat = Dugme::ana("Anladım").goster(ui, c).clicked();
            }
            Kart::Menu => {
                yazi_orta(ui, if cikis.is_some() { "Oyundan çıkılsın mı?" } else { "Oyun duraklatıldı" }, el(32.0), MUREKKEP);
                yazi_orta(ui, cikis.unwrap_or("Ana menüye dönersen bu oyun biter."), el(18.0), SOLUK);
                kapat = Dugme::ana("Oyuna devam et").goster(ui, c).clicked();
                cik = Dugme::ikinci("Ana menüye dön").goster(ui, c).clicked();
            }
            Kart::Uyari(b, t) => {
                yazi_orta(ui, b, el(32.0), MUREKKEP);
                yazi_orta(ui, t, el(18.0), SOLUK);
                kapat = Dugme::ana("Tamam").goster(ui, c).clicked();
            }
            Kart::Baglanti | Kart::Guncelle => {}
            Kart::OdalariKapat => {
                yazi_orta(ui, "Odalar kapatılsın mı?", el(32.0), MUREKKEP);
                yazi_orta(ui, "Bütün odalardaki oyunlar biter.", el(18.0), SOLUK);
                odalar = Dugme::ana("Evet, kapat").goster(ui, c).clicked();
                kapat = Dugme::ikinci("Vazgeç").goster(ui, c).clicked();
            }
            Kart::Ses => {
                let s = &mut self.kayit.ses;
                yazi_orta(ui, "Ses", el(32.0), MUREKKEP);
                anahtar(ui, "Müzik", &mut s.muzik);
                ui.add_enabled_ui(s.muzik, |ui| {
                    ui.spacing_mut().slider_width = ui.available_width();
                    ui.add(Slider::new(&mut s.seviye, 0.0..=1.0).show_value(false));
                });
                anahtar(ui, "Ses efektleri", &mut s.efekt);
                if cfg!(target_os = "android") {
                    anahtar(ui, "Titreşim", &mut s.titresim);
                }
                if anahtar(ui, "Hafif görünüm", &mut c.hafif) {
                    self.kayit.hafif = Some(c.hafif);
                }
                yazi(ui, "Eski cihazlar için: daha az hareket, basit 3D şekiller.", el(15.0), SOLUK);
                kapat = Dugme::ana("Tamam").goster(ui, c).clicked();
            }
        });
        if cik {
            if self.masa.take().is_some_and(|m| m.y.durum().misafir) {
                self.oturumu_unut();
            }
            self.ana_menu();
        }
        if odalar {
            self.coklu_kapat();
            self.git(Ekran::Kurulum);
        }
        if kapat || cik || odalar {
            self.kart = None;
            self.kayit.yaz();
        }
    }
}

impl eframe::App for Uygulama {
    /// Çentik ve sistem çubuklarının altına düğme konmaz.
    fn raw_input_hook(&mut self, ctx: &Context, girdi: &mut RawInput) {
        telefon::olcek_ayarla(ctx, girdi);
        girdi.safe_area_insets = Some(SafeAreaInsets(telefon::kenar().pay(ctx.pixels_per_point())));
    }

    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        ZEMIN.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut Ui, kare: &mut eframe::Frame) {
        if let Some(u) = &mut self.cizim.uc {
            u.dokulari_tanit(kare);
            u.hafif_yap(self.cizim.hafif);
            self.kayit.katman = u.katman;
        }
        self.ses.guncelle(&self.kayit.ses);
        self.baglantiyi_isle(&ui.ctx().clone());
        if telefon::geri_basildi() || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::BrowserBack)) {
            match self.kart {
                Some(_) => {
                    self.kart = None;
                    self.kayit.yaz();
                }
                None => self.geri(),
            }
        }
        // Arama gelince ya da uygulamadan çıkınca oyun durur, dönünce kaldığı yerden sürer
        if telefon::duraklatildi() && self.masa.as_ref().is_some_and(|m| !m.cevrimici()) && self.kart.is_none() {
            self.kart = Some(Kart::Menu);
        }
        telefon::ekran_acik(self.odada() || matches!(self.ekran, Ekran::Masa | Ekran::Coklu) || self.ekran == Ekran::Gunluk && self.gunluk.is_some());

        let (tam, ic) = (ui.ctx().viewport_rect(), ui.ctx().content_rect());
        let p = ui.painter();
        p.rect_filled(tam, 0, ZEMIN);
        let koyu = telefon::kenar().koyu;
        if koyu.0 {
            p.rect_filled(tam.with_max_y(ic.top()), 0, MUREKKEP);
        }
        if koyu.1 {
            // Yatay telefonda gezinme düğmeleri yandadır
            p.rect_filled(tam.with_min_y(ic.bottom()), 0, MUREKKEP);
            p.rect_filled(tam.with_max_x(ic.left()), 0, MUREKKEP);
            p.rect_filled(tam.with_min_x(ic.right()), 0, MUREKKEP);
        }

        // egui'nin kök alanı bütün ekrandır; oyun yalnızca örtülmeyen kısma çizilir
        let ui = &mut ui.new_child(UiBuilder::new().id_salt("ekran").max_rect(ic));

        // Yatay telefonda üst çubuk yan sütuna sığdırılır, harita bütün yüksekliği kullanır
        let mut yan_ust = 0.0;
        match Masa::yerlesim(ui.available_rect_before_wrap()) {
            Some((_, yan)) if self.ekran == Ekran::Masa && alcak_mi(ic.size()) => {
                self.ust_cubuk(&mut ui.new_child(UiBuilder::new().id_salt("ust").max_rect(yan)));
                yan_ust = 58.0;
            }
            _ => self.ust_cubuk(ui),
        }
        match self.ekran {
            Ekran::Ana => self.ana(ui),
            Ekran::Kurulum => self.kurulum(ui),
            Ekran::Roller | Ekran::Seri => self.roller(ui),
            Ekran::Masa => self.masa_ekrani(ui, yan_ust),
            Ekran::Son => self.son_ekrani(ui),
            Ekran::Yanlislar => self.yanlislar(ui),
            Ekran::Rapor => match &mut self.son {
                Some(Son { rapor: Some(r), kopyalandi, .. }) => r.goster(ui, &mut self.cizim, kopyalandi),
                _ => self.git(Ekran::Son),
            },
            Ekran::Gunluk => self.gunluk_ekrani(ui),
            Ekran::Hesap => self.hesap_ekrani(ui),
            Ekran::Lobi => self.lobi_ekrani(ui),
            Ekran::Katil => self.katil_ekrani(ui),
            Ekran::Coklu => self.coklu_ekrani(ui),
            Ekran::SoruEkle => self.soru_ekle_ekrani(ui),
            Ekran::Havuz => self.havuz_ekrani(ui),
            Ekran::YapayZeka => self.gemini_ekrani(ui),
        }
        let ctx = ui.ctx().clone();
        self.durak_karti(&ctx);
        self.gonderilecekler();
        self.kart_goster(&ctx);
        self.baglaniyor_karti(&ctx);
        self.hat_uyarisi(&ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.kayit.yaz();
    }
}

// ---------- Ortak parçalar ----------

pub fn baslik(ui: &mut Ui, t: &str, alt: &str) {
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t).font(el(22.0)));
        ui.label(RichText::new(alt).font(el(16.0)).color(SOLUK));
    });
}

fn konular(ui: &mut Ui, c: &mut Cizim, sorular: &[&'static Soru], a: &mut Ayar, acik: &mut HashSet<(u8, &'static str)>) {
    let gruplar = tema_gruplari(sorular, &a.sinif);
    let tum: usize = gruplar.iter().flat_map(|g| &g.konular).map(|k| k.1.len()).sum();
    if Dugme::secenek("Hepsi", a.konu.is_empty()).alt(&format!("{tum} soru")).goster(ui, c).clicked() {
        a.konu.clear();
    }
    let degistir = |a: &mut Ayar, l: &[&str]| {
        if l.iter().all(|k| a.konu.iter().any(|x| x == k)) {
            a.konu.retain(|x| !l.contains(&x.as_str()));
        } else {
            for k in l {
                if !a.konu.iter().any(|x| x == k) {
                    a.konu.push(k.to_string());
                }
            }
        }
    };
    for g in &gruplar {
        let adlar: Vec<&str> = g.konular.iter().map(|k| k.0).collect();
        let secili = adlar.iter().filter(|k| a.konu.iter().any(|x| x == *k)).count();
        let anahtar = (g.sinif, g.tema);
        let acildi = acik.contains(&anahtar);
        ui.horizontal(|ui| {
            let en = ui.available_width() - 60.0;
            ui.allocate_ui(vec2(en, 0.0), |ui| {
                ui.set_width(en);
                let ad = format!("{}. sınıf · {}", g.sinif, g.tema);
                let n: usize = g.konular.iter().map(|k| k.1.len()).sum();
                let alt = if secili > 0 { format!("{n} soru · {secili}/{} konu seçili", adlar.len()) } else { format!("{n} soru · {} konu · hepsini seç", adlar.len()) };
                if Dugme::secenek(&ad, secili == adlar.len()).alt(&alt).goster(ui, c).clicked() {
                    degistir(a, &adlar);
                }
            });
            if hap(ui, c, if acildi { simge::YUKARI } else { simge::ASAGI }, "").on_hover_text(if acildi { "Konuları gizle" } else { "Konuları göster" }).clicked() {
                if acildi { acik.remove(&anahtar) } else { acik.insert(anahtar) };
            }
        });
        if acildi {
            izgara(ui, 2, &g.konular, |ui, (k, l)| {
                if Dugme::secenek(k, a.konu.iter().any(|x| x == k)).alt(&format!("{} soru", l.len())).boy(17.0, 66.0).goster(ui, c).clicked() {
                    degistir(a, &[k]);
                }
            });
        }
    }
}

fn rol_yazisi(ui: &Ui, r: Rol, alt: &str) -> std::sync::Arc<Galley> {
    let mut is = text::LayoutJob { halign: Align::Center, wrap: text::TextWrapping::wrap_at_width(ui.available_width() - 20.0), ..Default::default() };
    is.append(r.ad(), 0.0, TextFormat::simple(el(22.0), MUREKKEP));
    is.append("\n", 0.0, TextFormat::simple(el(16.0), SOLUK));
    is.append(alt, 0.0, TextFormat::simple(el(16.0), SOLUK));
    ui.painter().layout_job(is)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RolHal {
    Acik,
    Secili,
    /// Başkası aldı.
    Kapali,
}

/// Dört rol kartı. `bilgi`: kartın hâli ve alt yazısı. Seçilen rolü ve mutasyonu sorulan rolü verir.
pub fn rol_secimi(ui: &mut Ui, c: &mut Cizim, mutasyon: bool, bilgi: impl Fn(Rol) -> (RolHal, &'static str)) -> (Option<Rol>, Option<Rol>) {
    let (mut secilen, mut sorulan) = (None, None);
    for cift in Rol::HEPSI.chunks(2) {
        ui.columns(2, |s| {
            let yazilar: Vec<_> = cift.iter().map(|&r| rol_yazisi(&s[0], r, bilgi(r).1)).collect();
            // Yan yana kartlar uzun olanın boyundadır
            let boy = yazilar.iter().fold(202.0f32, |b, g| b.max(g.size().y + 114.0));
            for ((ui, &r), g) in s.iter_mut().zip(cift).zip(yazilar) {
                if rol_karti(ui, c, r, g, boy, bilgi(r).0).clicked() {
                    secilen = Some(r);
                }
                if mutasyon && Dugme::ikinci("Mutasyonu öğren").simge(simge::DNA, 0xffe4c7, 0x4a2c1f).boy(17.0, 40.0).goster(ui, c).clicked() {
                    sorulan = Some(r);
                }
            }
        });
    }
    (secilen, sorulan)
}

fn rol_karti(ui: &mut Ui, c: &mut Cizim, r: Rol, g: std::sync::Arc<Galley>, boy: f32, hal: RolHal) -> Response {
    let en = ui.available_width();
    let etkin = hal != RolHal::Kapali;
    let (yer, cevap) = ui.allocate_exact_size(vec2(en, boy + 4.0), if etkin { Sense::click() } else { Sense::hover() });
    cevap.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, etkin, r.ad()));
    let k = Rect::from_min_size(yer.min, vec2(en, boy));
    let p = &mut ui.painter().clone();
    if !etkin {
        p.multiply_opacity(0.35);
    }
    let parlak = hal == RolHal::Secili || etkin && (cevap.hovered() || cevap.has_focus());
    golgeli(p, k, 20, if parlak { renk(0xfff1e0) } else { KART }, CIZGI, 4.0);
    p.rect_stroke(k, 20, Stroke::new(if hal == RolHal::Secili || cevap.has_focus() { 6.0 } else { 3.0 }, rol_renk(r)), StrokeKind::Inside);
    rol_ciz(p, c, r, pos2(k.center().x, k.top() + 56.0), 76.0);
    p.galley(pos2(k.center().x, k.top() + 100.0), g, MUREKKEP);
    if etkin { cevap.on_hover_cursor(CursorIcon::PointingHand) } else { cevap }
}

fn yanlis_karti(ui: &mut Ui, y: &Yanlis) {
    let q = y.soru;
    kart(ui, KART, |ui| {
        yazi(ui, q.soru.as_str(), kalin(17.0), MUREKKEP);
        yazi(ui, y.secilen.map_or("Süre doldu".into(), |k| format!("Senin cevabın: {}", q.secenekler[k])), duz(16.0), YANLIS);
        yazi(ui, format!("Doğrusu: {}", q.secenekler[q.dogru]), duz(16.0), renk(0x2f7d4a));
        yazi(ui, q.aciklama.as_str(), duz(15.0), SOLUK);
        if !q.kaynak.is_empty() {
            yazi(ui, format!("Kaynak: {}", q.kaynak), duz(13.0), SOLUK);
        }
    });
}

/// Biten oyunun kazananı, kürsüsü ve puanları.
pub fn siralama_ciz(ui: &mut Ui, c: &mut Cizim, d: &Durum, sira: &[Rol], t: f32) {
    let (baslik, mesaj) = son_yazisi(d, sira);
    yazi_orta(ui, baslik, el(36.0), VURGU_GOLGE);
    yazi_orta(ui, mesaj, el(18.0), SOLUK);
    podyum(ui, c, d, sira, t);
    for (i, &p) in sira.iter().enumerate() {
        kart(ui, KART, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}", i + 1)).font(el(24.0)));
                rol_koy(ui, c, p, 42.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_max_width(ui.available_width() - 90.0); // sağda puan
                    yazi(ui, d.adi(p), el(20.0), MUREKKEP);
                    yazi(ui, if d.elendi[p as usize] { "oyun dışı".into() } else { format!("{} organ", d.bolgeleri(p).len()) }, el(16.0), SOLUK);
                });
                let r = ui.max_rect();
                ui.painter().text(pos2(r.right(), r.center().y), Align2::RIGHT_CENTER, format!("{} puan", d.puan(p)), el(21.0), MUREKKEP);
            });
        });
    }
}

fn son_yazisi(d: &Durum, sira: &[Rol]) -> (String, String) {
    if let Some(k) = d.tum_vucut() {
        return if k == Rol::Savunma {
            ("Savunma Hücreleri bütün vücudu korudu!".into(), "Vücut tamamen iyileşti: bütün mikroplar temizlendi.".into())
        } else {
            (format!("{} bütün vücudu ele geçirdi!", k.ad()), format!("Bütün organlar {} grubunun eline geçti.", k.ad()))
        };
    }
    let ilk: Vec<_> = sira.iter().filter(|&&p| d.puan(p) == d.puan(sira[0])).map(|p| p.ad()).collect();
    let baslik = if ilk.len() > 1 { format!("{} berabere", ilk.join(" ve ")) } else { format!("{} kazandı", ilk[0]) };
    let savunma = d.bolgeleri(Rol::Savunma).len();
    let ek = if savunma * 2 >= BOLGE_SAYISI { "Savunma hücreleri organların en az yarısını korudu." } else { "Mikroplar organların yarısından fazlasına yerleşti." };
    (baslik, format!("Tur sınırına gelindi ve kimse bütün vücudu alamadı; en çok puanı toplayan kazandı. {ek}"))
}

fn podyum(ui: &mut Ui, c: &mut Cizim, d: &Durum, sira: &[Rol], t: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 240.0), Sense::hover());
    let p = ui.painter();
    let ara = (r.width() / 3.0).min(126.0);
    for (yer, i) in [1usize, 0, 2].into_iter().enumerate() {
        let Some(&rol) = sira.get(i) else { continue };
        let boy = [120.0, 86.0, 62.0][i] * yumusak((t - 0.2 - i as f32 * 0.15) / 0.7);
        let x = r.center().x + (yer as f32 - 1.0) * ara;
        let blok = Rect::from_min_max(pos2(x - ara * 0.46, r.bottom() - boy), pos2(x + ara * 0.46, r.bottom()));
        p.rect_filled(blok, 10, rol_renk(rol));
        if boy > 40.0 {
            p.text(blok.center(), Align2::CENTER_CENTER, i + 1, el(30.0), BEYAZ);
        }
        let zipla = if i == 0 { 10.0 * (t * 5.0).sin().abs() } else { 0.0 };
        rol_ciz(p, c, rol, pos2(x, blok.top() - 52.0 - zipla), if i == 0 { 78.0 } else { 58.0 });
        p.text(pos2(x, blok.top() - 4.0), Align2::CENTER_BOTTOM, d.kim(rol).trim_matches([' ', '(', ')']), el(16.0), SOLUK);
    }
}

fn konfeti(ui: &Ui, t: f32, ana: Color32) {
    let ekran = ui.ctx().viewport_rect();
    let mut p = ui.ctx().layer_painter(LayerId::new(Order::Foreground, Id::unique("konfeti")));
    p.set_clip_rect(ekran);
    let renkler = [ana, VURGU, renk(0xf2b705), renk(0x2f7de1), renk(0x3fa34d), renk(0xe5383b)];
    for i in 0..70u32 {
        let r = |tuz: u32| ((i.wrapping_mul(2654435761) ^ tuz.wrapping_mul(0x9E3779B1)).wrapping_mul(0x85EBCA6B) >> 16) as f32 / 65536.0;
        let y = (t - r(1) * 1.2) / (2.2 + r(2) * 1.6);
        if !(0.0..1.0).contains(&y) {
            continue;
        }
        let m = pos2(ekran.left() + r(3) * ekran.width(), ekran.top() - 20.0 + y * (ekran.height() + 40.0));
        let a = Vec2::angled(r(4) * 6.0 + t * (3.0 + 4.0 * r(5)));
        let (u, v) = (a * 5.0, a.rot90() * 7.0);
        p.add(Shape::convex_polygon(vec![m - u - v, m + u - v, m + u + v, m - u + v], renkler[i as usize % 6], Stroke::NONE));
    }
}
