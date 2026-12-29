//! Menüler ve ekranlar arası geçiş.

use crate::arac::*;
use crate::beden::*;
use crate::cizim::{Cizim, Resim};
use crate::coklu::Coklu;
use crate::guncel::Denetim;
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

pub struct Gunluk {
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
    /// Oyundaki cevaplardan kaçı konu sonuçlarına yazıldı.
    ogrenildi: usize,
    pub cev: Cevrimici,
    pub coklu: Option<Coklu>,
    pub sor: Sorularim,
    pub ek_acik: bool,
    ayar_acik: bool,
    ses_acik: bool,
    son: Option<Son>,
    pub gunluk: Option<Gunluk>,
    acik_unite: HashSet<(u8, &'static str)>,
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
            ogrenildi: 0,
            cev: Cevrimici::default(),
            coklu: None,
            sor: Sorularim::default(),
            ek_acik: false,
            ayar_acik: false,
            ses_acik: false,
            son: None,
            gunluk: None,
            acik_unite: HashSet::new(),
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
        self.ogrenildi = 0;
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

    /// Köşelerde duran düğmeler; menü ekranlarında sayfa altlarından kayar. `r`: düğmelerin sığdığı yer.
    fn kose_dugmeleri(&mut self, ui: &mut Ui, r: Rect) {
        let dar = r.width() < 420.0;
        let ana = self.ekran == Ekran::Ana;
        let mut sol = ui.new_child(UiBuilder::new().id_salt("sol").max_rect(r).layout(Layout::left_to_right(Align::Min)));
        let mut sag = ui.new_child(UiBuilder::new().id_salt("sag").max_rect(r).layout(Layout::right_to_left(Align::Min)));
        let ses = if self.kayit.ses.muzik || self.kayit.ses.efekt { simge::SES } else { simge::SESSIZ };
        let s = hap(if ana { &mut sol } else { &mut sag }, &mut self.cizim, ses, "Ses");
        if s.clicked() {
            self.ses_acik = !self.ses_acik;
        }
        if self.ses_acik {
            let k = s.rect;
            self.ses_paneli(ui.ctx(), if ana { k.left_bottom() } else { k.right_bottom() } + vec2(0., 6.), if ana { Align2::LEFT_TOP } else { Align2::RIGHT_TOP }, s.clicked());
        }
        if ana && hap(&mut sag, &mut self.cizim, simge::KISI, "Hesabım").clicked() {
            self.hesaba_git();
        }
        if self.ekran == Ekran::Masa {
            if hap(&mut sol, &mut self.cizim, simge::EV, "Ana menü").clicked() {
                self.kart = Some(Kart::Menu);
            }
            let durak = self.masa.as_ref().filter(|m| m.duraklatilir());
            if let Some(m) = durak && hap(&mut sag, &mut self.cizim, simge::DURAK, if dar { "" } else { "Duraklat" }).on_hover_text("Oyunu duraklat").clicked() {
                m.y.durakla(true);
            }
        }
    }

    /// "Ses" düğmesinin altında açılan küçük panel; dışına dokununca kapanır.
    fn ses_paneli(&mut self, ctx: &Context, yer: Pos2, kose: Align2, yeni: bool) {
        let c = &mut self.cizim;
        let r = Area::new(Id::unique("ses-paneli")).order(Order::Foreground).pivot(kose).fixed_pos(yer).show(ctx, |ui| {
            let golge = Shadow { offset: [0, 6], blur: 20, spread: 0, color: MUREKKEP.gamma_multiply(0.2) };
            Frame::new().fill(BEYAZ).corner_radius(18).inner_margin(8).shadow(golge).show(ui, |ui| {
                ui.set_width(204.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                let s = &mut self.kayit.ses;
                let ic = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui)| Frame::new().inner_margin(Margin::symmetric(10, 0)).show(ui, |ui| f(ui));
                ic(ui, &mut |ui| {
                    anahtar(ui, "Müzik", &mut s.muzik);
                });
                ic(ui, &mut |ui| {
                    yazi(ui, "Müzik sesi", el(16.0), SOLUK);
                    ui.add_enabled_ui(s.muzik, |ui| {
                        ui.spacing_mut().slider_width = ui.available_width();
                        ui.add(Slider::new(&mut s.seviye, 0.0..=1.0).show_value(false));
                    });
                });
                ic(ui, &mut |ui| {
                    anahtar(ui, "Ses efektleri", &mut s.efekt);
                    if cfg!(target_os = "android") {
                        anahtar(ui, "Titreşim", &mut s.titresim);
                    }
                    if anahtar(ui, "Hafif görünüm", &mut c.hafif) {
                        self.kayit.hafif = Some(c.hafif);
                    }
                    yazi(ui, "eski cihazlar için", el(14.0), SOLUK);
                });
            });
        });
        if !yeni && r.response.clicked_elsewhere() {
            self.ses_acik = false;
            self.kayit.yaz();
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
        sayfa(ui, "kurulum", |ui| {
            let c = &mut self.cizim;
            let a = &mut self.kayit.ayar;
            yazi(ui, "Oyunu kur", el(36.0), VURGU);
            ui.add_space(-4.0);
            yazi(ui, "Kuralları oyunu kuran kişi belirler.", el(19.0), SOLUK);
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
            konular(ui, c, &sorular, a, &mut self.acik_unite);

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
                izgara(ui, sutun_sayisi(ui, 64.0).min(6), &[1usize, 2, 3, 4, 5, 6], |ui, &n| {
                    if Dugme::secenek(&format!("{n} oda"), a.oda == n).goster(ui, c).clicked() {
                        a.oda = n;
                    }
                });
            }
            baslik(ui, "Soru süresi", "soruyu okuma süresi ayrıca eklenir");
            izgara(ui, 4, &[10.0f32, 15.0, 20.0, 30.0], |ui, &s| {
                if Dugme::secenek(&format!("{s} sn"), a.sure == s).goster(ui, c).clicked() {
                    a.sure = s;
                }
            });
            // Ayrıntılar kapalı durur; özet kartı seçilenleri gösterir
            ui.add_space(10.0);
            acilir_kutu(ui, "Ayarlar", &mut self.ayar_acik, 22.0, false, |ui| {
                baslik(ui, "Savunma", "açıkken saldırıda 3 soruluk karşılaşma olur");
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
            });
            ui.add_space(10.0);
            if ogretmen {
                oda_sorulari(ui, c, &mut self.kayit.kendi, a);
            }
            let uygun: Vec<_> = sorular.iter().filter(|q| if ogretmen { self.kayit.kendi.secili.contains(&q.id) } else { a.uygun(q) }).collect();
            let n = uygun.len();
            kart(ui, ZEMIN2, |ui| {
                let say = |k| uygun.iter().filter(|q| q.koken == k).count();
                let durum = |a| if a { "açık" } else { "kapalı" };
                let k = |t: String| (true, t);
                let n_ = |t: String| (false, t);
                let mut t = vec![
                    k(format!("{} vücut (12 bölge)", if a.uc_boyut { "3D" } else { "2D" })),
                    n_(format!(", savunma {}, mutasyonlar {}, ", durum(a.savunma), durum(a.mutasyon))),
                    k(a.sinif.iter().map(|s| format!("{s}.")).collect::<Vec<_>>().join(", ") + " sınıf"),
                ];
                if !a.konu.is_empty() {
                    t.extend([n_(", konu: ".into()), k(a.konu.join(", "))]);
                }
                t.extend([n_(", zorluk: ".into()), k(a.zorluk.map_or("Karışık", Zorluk::ad).into()), n_(", ".into()), k(format!("{} grup", a.grup)), n_(", soru başına ".into()), k(format!("{} sn", a.sure)), n_(". ".into())]);
                if ogretmen {
                    t.extend([k(format!("{n} soru seçili")), n_("; oyunda yalnızca bunlar sorulur.".into())]);
                } else {
                    let ek: Vec<_> = [(say(Koken::Kendi), "senin sorun"), (say(Koken::YapayZeka), "yapay zekâ sorusu")].into_iter()
                        .filter(|x| x.0 > 0).map(|(n, t)| format!("{n} tanesi {t}")).collect();
                    t.push(n_(format!("Bu seçimde {n} soru var{}.", if ek.is_empty() { String::new() } else { format!(" ({})", ek.join(", ")) })));
                }
                yazi_kalinli(ui, &t, 17.0, MUREKKEP);
                // Bir oyunda grup sayısına göre yaklaşık bu kadar soru gerekir
                let gerek = 8 + a.grup * 10;
                if n < gerek {
                    yazi(ui, format!("Bir oyun yaklaşık {gerek} soru kullanır. {}", if ogretmen { "Seçtiğin sorular biterse baştan tekrar eder." } else { "Soru az olduğu için tekrar edebilir ya da başka zorluktan soru gelebilir." }), el(17.0), renk(0xa4461c));
                }
            });
            ui.add_space(8.0);
            // Arkadaşla oynarken soru araçları gösterilmez
            if !self.cev.arkadas {
                ui.spacing_mut().item_spacing = vec2(12.0, 10.0);
                izgara(ui, 2, &[("Soru ekle", Ekran::SoruEkle), ("Havuzdan soru çek", Ekran::Havuz), ("Yapay zekâ ile soru", Ekran::YapayZeka)], |ui, &(t, e)| {
                    if Dugme::arac(t).goster(ui, c).clicked() {
                        arac = Some(e);
                    }
                });
            }
            ui.add_space(6.0);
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
        sayfa(ui, "roller", |ui| {
            if seri {
                yazi(ui, "Seri modu", el(36.0), VURGU);
                yazi(ui, "Bota karşı tek başına oynarsın. Her karşılaşmada ikinize aynı 3 soru gelir; daha çok doğru bilen kazanır, eşitlikte daha hızlı olan. Her kazandığın karşılaşma serini bir artırır, bot da giderek güçlenir. İlk yenilgide oyun biter.", el(19.0), SOLUK);
            } else {
                yazi(ui, "Rolünü seç", el(36.0), VURGU);
                yazi(ui, format!("Kalan rollerden {} tanesini bilgisayar alacak.", self.kayit.ayar.grup - 1), el(19.0), SOLUK);
            }
            let (rol, bilgi) = rol_secimi(ui, &mut self.cizim, mutasyon, |r| (RolHal::Acik, match (seri, r) {
                (false, _) => r.bilgi(),
                (true, Rol::Savunma) => "Savunan ol: bütün vücut senin, bota karşı organlarını koru.",
                (true, _) => "Saldıran ol: bir uçtan gir, vücudu bota karşı organ organ al.",
            }));
            secilen = rol;
            if let Some(r) = bilgi {
                self.kart = Some(Kart::Mutasyon(r));
            }
            if seri {
                ui.add_space(6.0);
                let a = &self.kayit.ayar;
                let s = a.sinif.iter().map(|s| format!("{s}.")).collect::<Vec<_>>().join(", ");
                kart(ui, ZEMIN2, |ui| {
                    let konu = if a.konu.is_empty() { String::new() } else { format!(" ({})", a.konu.join(", ")) };
                    // Türkçe küçük harf: "Karışık", "Kolay", "Orta" ve "Zor"da yalnızca ilk harf değişir
                    yazi_kalinli(ui, &[(false, "Sorular: ".into()), (true, format!("{s} sınıf")), (false, format!("{konu}, {} · soru başına {} sn", a.zorluk.map_or("Karışık", Zorluk::ad).to_lowercase(), a.sure))], 17.0, MUREKKEP);
                    yazi(ui, "Bunları “Tek cihazda oyna” ekranındaki ayarlar belirler.", el(17.0), SOLUK);
                });
            }
        });
        if let Some(r) = secilen {
            let ayar = self.kayit.ayar.clone();
            let tohum = rand::random();
            self.oyna(if seri { Yurutucu::seri(ayar, r, tohum) } else { Yurutucu::oyun(ayar, r, tohum) }.kisisel(self.kayit.ogrenme.clone()));
        }
    }

    // ---------- Oyun ve sonu ----------

    fn masa_ekrani(&mut self, ui: &mut Ui, yan_ust: f32) {
        let durdu = self.kart.is_some();
        let Some(m) = &mut self.masa else { return self.git(Ekran::Ana) };
        let bitti = m.goster(ui, &mut self.cizim, &self.ses, durdu, yan_ust);
        // Her cevap hemen saklanır: oyun yarıda kalsa da kaybolmaz
        let yeni = m.y.durum().cevaplarim[self.ogrenildi..].to_vec();
        if !yeni.is_empty() {
            self.ogrenildi += yeni.len();
            yeni.iter().for_each(|&(q, d)| self.kayit.ogrenme.ekle(q, d));
            self.kayit.yaz();
        }
        if !bitti {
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
        sutun(ui, "son", SUTUN, |ui| {
            if let Some(ben) = seri {
                let saldiran = ben != Rol::Savunma;
                let tam = saldiran && d.tum_vucut() == Some(ben);
                son_basligi(ui, if tam { "Bütün vücut senin!" } else { "Seri bitti" });
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.0), Sense::hover());
                rol_ciz(ui.painter(), c, ben, r.center() + vec2(0., 8.0 - 14.0 * (t * 3.5).sin().abs()), 84.0);
                sayi_kutusu(ui, &d.seri.to_string());
                yazi_orta(ui, format!("{} · {} doğru cevap", if saldiran { "organ aldın" } else { "saldırı savuşturdun" }, d.dogru), el(19.0), SOLUK);
                match self.kayit.rekor.seri_yeri(ben) {
                    _ if son.yeni_rekor => rozet(ui, "Yeni rekor!"),
                    Some(r) => _ = yazi_orta(ui, format!("Rekorun: {}", r.deger), el(19.0), SOLUK),
                    None => {}
                }
            } else {
                siralama_ciz(ui, c, d, &sira, t, son.yeni_rekor);
            }
            ui.add_space(4.0);
            let alt = if d.yanlis.is_empty() { "hiç yanlış yok".to_string() } else { format!("{} soru", d.yanlis.len()) };
            if d.ben.is_some() && Dugme::ikinci("Yanlışlarım").alt(&alt).goster(ui, c).clicked() {
                hedef = Some(Ekran::Yanlislar);
            }
            if son.rapor.is_some() && Dugme::ikinci("Öğretmen raporu").alt("konular ve gruplar").goster(ui, c).clicked() {
                hedef = Some(Ekran::Rapor);
            }
            // Katılan cihaz yeni oyun kuramaz: odayı kuran kurar
            if !d.misafir && Dugme::ana(if seri.is_some() { "Tekrar oyna" } else { "Yeni oyun kur" }).goster(ui, c).clicked() {
                hedef = Some(if seri.is_some() { Ekran::Seri } else { Ekran::Kurulum });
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
            // Aynı rolle yeni seri
            Some(Ekran::Seri) => {
                if let Some(ben) = seri {
                    self.oyna(Yurutucu::seri(self.kayit.ayar.clone(), ben, rand::random()).kisisel(self.kayit.ogrenme.clone()));
                }
            }
            Some(e) => {
                self.odadan_cik();
                self.git(e);
            }
            None => {}
        }
    }

    fn yanlislar(&mut self, ui: &mut Ui) {
        sayfa(ui, "yanlis", |ui| {
            yazi(ui, "Yanlışlarım", el(36.0), VURGU);
            yazi(ui, "Bu oyunda yanlış cevapladığın ya da süresi dolan sorular.", el(19.0), SOLUK);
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
            return sayfa(ui, "gunluk", |ui| {
                yazi(ui, "Günün soruları", el(36.0), VURGU);
                yazi(ui, tarih_uzun(&tarih), el(19.0), SOLUK);
                yazi(ui, "Sınıfını seç. Her soruda cevabını ver, doğrusunu ve açıklamasını gör. Aynı gün herkese aynı sorular gelir.", el(18.0), MUREKKEP);
                for s in SINIFLAR {
                    let alt = match self.kayit.gunluk.get(&tarih).and_then(|g| g.get(&s)) {
                        Some(d) => format!("Bugünkü en iyi: {d}/{GUN_ADET}"),
                        None => format!("{GUN_ADET} soru"),
                    };
                    if Dugme::ikinci(&format!("{s}. sınıf")).alt(&alt).sola().boy(20.0, 64.0).goster(ui, &mut self.cizim).clicked() {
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
            sayfa(ui, "gunluk-son", |ui| {
                yazi(ui, "Günün soruları", el(36.0), VURGU);
                yazi(ui, tarih_uzun(&tarih), el(19.0), SOLUK);
                yazi_orta(ui, format!("{}. sınıf", g.sinif), el(22.0), SOLUK);
                sayi_kutusu(ui, &format!("{} / {top}", g.dogru));
                yazi_orta(ui, "doğru", el(22.0), MUREKKEP);
                if yeni {
                    rozet(ui, "Bugünkü en iyi sonucun!");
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
            sayfa(ui, &format!("gunluk-soru-{}", g.i), |ui| {
                yazi(ui, "Günün soruları", el(36.0), VURGU);
                yazi(ui, tarih_uzun(&tarih), el(19.0), SOLUK);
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
                self.kayit.ogrenme.ekle(q, k == q.dogru);
                self.kayit.yaz();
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
                yazi_orta(ui, "Oyun duraklatıldı", el(34.0), VURGU);
                yazi_orta(ui, if ogretmen { "Süreler durdu. Hazır olunca devam et." } else { "Öğretmen oyunu kısa bir süre durdurdu. Süren işlemiyor; öğretmen devam deyince kaldığın yerden sürecek." }, el(19.0), MUREKKEP);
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
                yazi_orta(ui, "Kurallar", el(17.0), VURGU);
                yazi_orta(ui, "Nasıl oynanır?", el(34.0), MUREKKEP);
                for (b, t) in [
                    ("1. Başlangıç:", " Her grup vücudun bir ucundan başlar."),
                    ("2. Yerleşme:", " Herkese aynı soru gelir. Doğru bilenler hız sırasıyla boş organlara yerleşir; vücut dolana kadar sürer."),
                    ("3. Yayılma:", " Her turda bir sıra sorusu gelir; herkes sırayla saldırır: önce doğru bilenler hız sırasıyla, sonra yanlış bilenler. Saldıran komşu bir rakip organı seçer. Organın sahibiyle aynı soruyu cevaplar; hızlı doğru bilen organı alır. (Ayarlarda savunma açıksa 3 soruluk karşılaşma olur.)"),
                    ("Bütün vücudu ele geçiren grup kazanır.", " 30 turda kimse alamazsa en çok puanı toplayan kazanır."),
                    #[cfg(not(target_os = "android"))]
                    ("Klavye:", " 1-4 ile cevapla, Enter ile devam et, Esc ile menüyü aç."),
                ] {
                    yazi_kalinli(ui, &[(true, b.into()), (false, t.into())], 18.0, MUREKKEP);
                }
                kapat = Dugme::ana("Tamam").boy(21.0, 48.0).goster(ui, c).clicked();
            }
            Kart::Mutasyon(r) => {
                let m = r.mutasyon();
                yazi_orta(ui, format!("Mutasyon · {}", r.ad()), el(17.0), VURGU);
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
                yazi_orta(ui, "Ana menü", el(17.0), VURGU);
                yazi_orta(ui, "Oyundan çıkılsın mı?", el(34.0), MUREKKEP);
                yazi_orta(ui, cikis.unwrap_or("Bu oyun biter; kaldığın yerden devam edemezsin."), el(19.0), SOLUK);
                kapat = Dugme::ana("Oyuna devam et").boy(21.0, 48.0).goster(ui, c).clicked();
                cik = Dugme::arac("Evet, ana menüye dön").goster(ui, c).clicked();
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
                _ if self.ses_acik => self.ses_acik = false,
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

        let tum = ui.available_rect_before_wrap();
        // HTML sürümündeki gibi düğmeler sütunun köşelerinde durur; geniş ana ekranda sütun da geniştir
        let en = match self.ekran {
            Ekran::Ana if genis_mi(tum.size()) => tum.width().min(960.0),
            Ekran::Coklu => tum.width(),
            _ => tum.width().min(480.0),
        };
        let mut kose = Rect::from_min_size(pos2(tum.center().x - en / 2.0, tum.top()), vec2(en, 60.0));
        let mut yan_ust = 0.0;
        if self.ekran == Ekran::Masa {
            match Masa::yerlesim(tum) {
                // Yatay telefonda düğmeler yan sütuna sığdırılır, harita bütün yüksekliği kullanır
                Some((_, yan)) => {
                    kose = yan.with_max_y(yan.top() + 60.0);
                    yan_ust = 58.0;
                }
                None => {
                    ui.allocate_rect(tum.with_max_y(kose.bottom() - ui.spacing().item_spacing.y), Sense::hover());
                    if let Some(m) = &self.masa {
                        m.serit(ui.painter(), kose, 132.0);
                    }
                }
            }
        }
        let kose = kose.shrink2(vec2(10.0, 10.0));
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
        self.kose_dugmeleri(ui, kose);
        if geri_istendi(ui.ctx()) {
            self.geri();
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
    let p = ui.painter();
    let g = p.layout_job(text::LayoutJob::single_section(t.into(), TextFormat { line_height: Some(24.0), ..TextFormat::simple(el(22.0), MUREKKEP) }));
    let en = ui.available_width();
    // Açıklama sağa yaslanır; sığmazsa alt satıra geçer
    let a = p.layout(alt.into(), el(16.0), SOLUK, en);
    let yanyana = g.size().x + 8.0 + a.size().x <= en;
    let boy = if yanyana || alt.is_empty() { g.size().y } else { g.size().y + a.size().y };
    let (r, _) = ui.allocate_exact_size(vec2(en, boy), Sense::hover());
    let a_yer = if yanyana { r.right_top() + vec2(-a.size().x, (g.size().y - a.size().y) * 0.75) } else { r.left_top() + vec2(0., g.size().y) };
    ui.painter().galley(r.min, g, MUREKKEP);
    ui.painter().galley(a_yer, a, SOLUK);
}

/// Oyun sonunun başlığı; sağ üstteki "Ses" düğmesinin altına girmez.
fn son_basligi(ui: &mut Ui, t: &str) {
    let en = ui.available_width();
    let mut is = text::LayoutJob::single_section(t.into(), TextFormat { line_height: Some(44.0), ..TextFormat::simple(el(40.0), VURGU) });
    (is.halign, is.wrap) = (Align::Center, text::TextWrapping::wrap_at_width(en - 90.0));
    let g = ui.painter().layout_job(is);
    let (r, cevap) = ui.allocate_exact_size(vec2(en, g.size().y), Sense::hover());
    cevap.widget_info(|| WidgetInfo::labeled(accesskit::Role::Heading, true, t));
    // Sığıyorsa tam ortada, sığmıyorsa düğmenin solunda
    let x = r.center().x.min(r.right() - 84.0 - g.size().x / 2.0);
    ui.painter().galley(pos2(x, r.top()), g, VURGU);
}

/// Sarı "Yeni rekor!" rozeti.
fn rozet(ui: &mut Ui, t: &str) {
    let g = ui.painter().layout_no_wrap(t.into(), el(19.0), renk(0x7a4b00));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 8.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_center_size(r.center(), g.size() + vec2(28.0, 8.0)), r.height() / 2.0, renk(0xffe08a));
    ui.painter().galley(r.center() - g.size() / 2.0, g, BEYAZ);
}

/// Sonuç sayısı, oda kodunun kutusunda.
fn sayi_kutusu(ui: &mut Ui, t: &str) {
    let g = ui.painter().layout_no_wrap(t.into(), el(64.0), MUREKKEP);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 93.0), Sense::hover());
    let k = Rect::from_center_size(r.center() - vec2(0., 2.5), vec2(g.size().x + 52.0, 88.0));
    golgeli(ui.painter(), k, 22, KART, CIZGI, 5.0);
    ui.painter().galley(k.center() - g.size() / 2.0, g, MUREKKEP);
}

fn konular(ui: &mut Ui, c: &mut Cizim, sorular: &[&'static Soru], a: &mut Ayar, acik: &mut HashSet<(u8, &'static str)>) {
    let gruplar = unite_gruplari(sorular, &a.sinif);
    let tum: usize = gruplar.iter().flat_map(|g| &g.konular).map(|k| k.1.len()).sum();
    let sutunlar = sutun_sayisi(ui, 140.0);
    izgara(ui, sutunlar, &[()], |ui, _| {
        if Dugme::secenek("Hepsi", a.konu.is_empty()).alt(&format!("{tum} soru")).boy(17.0, 48.0).goster(ui, c).clicked() {
            a.konu.clear();
        }
    });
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
        let anahtar = (g.sinif, g.unite);
        let acildi = acik.contains(&anahtar);
        let satir = ui.available_rect_before_wrap();
        let mut sol = ui.new_child(UiBuilder::new().id_salt(anahtar).max_rect(satir.with_max_x(satir.right() - 64.0)));
        {
            let ui = &mut sol;
                let ad = if a.sinif.len() > 1 { format!("{}. sınıf · {}", g.sinif, g.unite) } else { g.unite.to_string() };
                let n: usize = g.konular.iter().map(|k| k.1.len()).sum();
                let kac = if secili > 0 && secili < adlar.len() { format!("{secili}/{} konu seçili", adlar.len()) } else { format!("{} konu", adlar.len()) };
                let alt = format!("{n} soru · {kac} · {}", if secili == adlar.len() { "seçimi bırak" } else { "hepsini seç" });
                let d = Dugme::secenek(&ad, secili == adlar.len()).alt(&alt).sola();
                if (if secili == adlar.len() { d } else { d.renkler(0xffe4c7, 0xf1d3b5) }).goster(ui, c).clicked() {
                    degistir(a, &adlar);
                }
        }
        {
            let boy = sol.min_rect().height();
            let (r, _) = ui.allocate_exact_size(vec2(satir.width(), boy), Sense::hover());
            let r = r.with_min_x(r.right() - 56.0);
            let d = ui.interact(r, ui.scope_id().with(anahtar), Sense::click());
            d.widget_info(|| WidgetInfo::selected(accesskit::Role::Button, true, acildi, format!("{}: konuları {}", g.unite, if acildi { "gizle" } else { "göster" })));
            let k = r.with_max_y(r.bottom() - 2.0);
            golgeli(ui.painter(), k, 16, ZEMIN2, CIZGI, 2.0);
            if d.has_focus() {
                ui.painter().rect_stroke(k, 16, Stroke::new(2.0, VURGU), StrokeKind::Outside);
            }
            resim(ui.painter(), c, Resim::Simge(if acildi { simge::YUKARI } else { simge::ASAGI }, 0x4a2c1f), Rect::from_center_size(k.center(), Vec2::splat(26.0)), 24.0, BEYAZ);
            if d.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                if acildi { acik.remove(&anahtar) } else { acik.insert(anahtar) };
            }
        }
        if acildi {
            izgara(ui, sutunlar, &g.konular, |ui, (k, l)| {
                if Dugme::secenek(k, a.konu.iter().any(|x| x == k)).alt(&format!("{} soru", l.len())).boy(17.0, 56.0).goster(ui, c).clicked() {
                    degistir(a, &[k]);
                }
            });
        }
    }
}

fn rol_yazisi(ui: &Ui, r: Rol, alt: &str) -> std::sync::Arc<Galley> {
    let mut is = text::LayoutJob { wrap: text::TextWrapping::wrap_at_width(ui.available_width() - 34.0), ..Default::default() };
    is.append(r.ad(), 0.0, TextFormat { line_height: Some(27.0), ..TextFormat::simple(el(24.0), MUREKKEP) });
    is.append("\n", 0.0, TextFormat { line_height: Some(21.0), ..TextFormat::simple(el(16.0), SOLUK) });
    is.append(alt, 0.0, TextFormat { line_height: Some(21.0), ..TextFormat::simple(el(16.0), SOLUK) });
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
    ui.spacing_mut().item_spacing.x = 12.0;
    for cift in Rol::HEPSI.chunks(2) {
        ui.columns(2, |s| {
            let yazilar: Vec<_> = cift.iter().map(|&r| rol_yazisi(&s[0], r, bilgi(r).1)).collect();
            // Yan yana kartlar uzun olanın boyundadır
            let boy = yazilar.iter().fold(0.0f32, |b, g| b.max(g.size().y + 34.0 + 68.0));
            for ((ui, &r), g) in s.iter_mut().zip(cift).zip(yazilar) {
                if rol_karti(ui, c, r, g, boy, bilgi(r).0).clicked() {
                    secilen = Some(r);
                }
                if mutasyon && mutasyon_dugmesi(ui, c).clicked() {
                    sorulan = Some(r);
                }
            }
        });
    }
    (secilen, sorulan)
}

/// Kesik çizgili, küçük "Mutasyonu öğren" düğmesi.
fn mutasyon_dugmesi(ui: &mut Ui, c: &mut Cizim) -> Response {
    let g = ui.painter().layout_no_wrap("Mutasyonu öğren".into(), el(16.0), MUREKKEP);
    let (yer, r) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, true, "Mutasyonu öğren"));
    let k = yer.shrink(1.0);
    let p = ui.painter();
    if r.hovered() || r.has_focus() {
        p.rect_filled(k, 12, ZEMIN2);
    }
    kesik_kenar(p, k, 12.0);
    let sol = k.center().x - (g.size().x + 24.0) / 2.0;
    resim(p, c, Resim::Simge(simge::DNA, 0x4a2c1f), Rect::from_center_size(pos2(sol + 9.0, k.center().y), Vec2::splat(18.0)), 24.0, BEYAZ);
    p.galley(pos2(sol + 24.0, k.center().y - g.size().y / 2.0), g, MUREKKEP);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

fn rol_karti(ui: &mut Ui, c: &mut Cizim, r: Rol, g: std::sync::Arc<Galley>, boy: f32, hal: RolHal) -> Response {
    let en = ui.available_width();
    let etkin = hal != RolHal::Kapali;
    let (yer, cevap) = ui.allocate_exact_size(vec2(en, boy + 3.0), if etkin { Sense::click() } else { Sense::hover() });
    cevap.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, etkin, r.ad()));
    let k = Rect::from_min_size(yer.min, vec2(en, boy));
    let p = &mut ui.painter().clone();
    if !etkin {
        p.multiply_opacity(0.35);
    }
    let parlak = hal == RolHal::Secili || etkin && (cevap.hovered() || cevap.has_focus());
    golgeli(p, k, 16, if parlak { renk(0xfff1e0) } else { KART }, CIZGI, 3.0);
    p.rect_stroke(k, 16, Stroke::new(3.0, rol_renk(r)), StrokeKind::Inside);
    if hal == RolHal::Secili || cevap.has_focus() {
        p.rect_stroke(k.expand(2.0), 18, Stroke::new(4.0, VURGU), StrokeKind::Outside);
    }
    rol_ciz(p, c, r, k.min + vec2(17.0 + 32.0, 17.0 + 32.0), 66.0);
    p.galley(k.min + vec2(17.0, 17.0 + 64.0 + 4.0), g, MUREKKEP);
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
pub fn siralama_ciz(ui: &mut Ui, c: &mut Cizim, d: &Durum, sira: &[Rol], t: f32, yeni_rekor: bool) {
    let (baslik, mesaj) = son_yazisi(d, sira);
    son_basligi(ui, &baslik);
    if yeni_rekor {
        rozet(ui, "Yeni puan rekoru!");
    }
    yazi_orta(ui, mesaj, el(19.0), SOLUK);
    podyum(ui, c, d, sira, t);
    for (i, &p) in sira.iter().enumerate() {
        kart(ui, KART, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}", i + 1)).font(el(24.0)));
                rol_koy(ui, c, p, 44.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_max_width(ui.available_width() - 90.0); // sağda puan
                    yazi(ui, format!("{}{}", d.adi(p), if d.elendi[p as usize] { " · oyun dışı" } else { "" }), el(19.0), MUREKKEP);
                    yazi(ui, format!("{} organ", d.bolgeleri(p).len()), el(16.0), SOLUK);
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
            ("Savunma Hücreleri bütün vücudu korudu!".into(), "Vücut tamamen iyileşti: bütün mikroplar temizlendi. Kazanan Savunma Hücreleri.".into())
        } else {
            (format!("{} bütün vücudu ele geçirdi!", k.ad()), format!("Bütün organlar {0} grubunun eline geçti. Kazanan {0}.", k.ad()))
        };
    }
    let ilk: Vec<_> = sira.iter().filter(|&&p| d.puan(p) == d.puan(sira[0])).map(|p| p.ad()).collect();
    let baslik = if ilk.len() > 1 { format!("{} berabere", ilk.join(" ve ")) } else { format!("{} kazandı", ilk[0]) };
    let savunma = d.bolgeleri(Rol::Savunma).len();
    let ek = if savunma * 2 >= BOLGE_SAYISI { "Savunma hücreleri organların en az yarısını korudu." } else { "Mikroplar organların yarısından fazlasına yerleşti." };
    (baslik, format!("Tur sınırına gelindi ve kimse bütün vücudu alamadı; en çok puanı toplayan kazandı. {ek}"))
}

fn podyum(ui: &mut Ui, c: &mut Cizim, d: &Durum, sira: &[Rol], t: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0 + 4.0 + 54.0 + 4.0 + 84.0 + 14.0), Sense::hover());
    let p = ui.painter();
    let ara = (r.width() / 3.0).min(126.0);
    for (yer, i) in [1usize, 0, 2].into_iter().enumerate() {
        let Some(&rol) = sira.get(i) else { continue };
        let boy = [120.0, 86.0, 62.0][i] * yumusak((t - 0.2 - i as f32 * 0.15) / 0.7);
        let x = r.center().x + (yer as f32 - 1.0) * ara;
        let blok = Rect::from_min_max(pos2(x - ara * 0.46, r.bottom() - boy), pos2(x + ara * 0.46, r.bottom()));
        p.rect_filled(blok, CornerRadius { nw: 14, ne: 14, sw: 4, se: 4 }, rol_renk(rol));
        if boy > 40.0 {
            p.text(blok.center(), Align2::CENTER_CENTER, i + 1, el(30.0), BEYAZ);
        }
        let zipla = if i == 0 { 10.0 * (t * 5.0).sin().abs() } else { 0.0 };
        let g = p.layout_job(text::LayoutJob { halign: Align::Center, wrap: text::TextWrapping::wrap_at_width(ara - 6.0), ..text::LayoutJob::single_section(d.adi(rol), TextFormat { line_height: Some(18.0), ..TextFormat::simple(el(16.0), SOLUK) }) });
        let ad_y = blok.top() - 4.0 - g.size().y;
        let yaricap = if i == 0 { 42.0 } else { 32.0 };
        rol_ciz(p, c, rol, pos2(x, ad_y - 4.0 - yaricap - zipla), 2.0 * yaricap);
        p.galley(pos2(x, ad_y), g, SOLUK);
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
