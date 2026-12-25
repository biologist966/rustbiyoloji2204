//! Çoklu oda: öğretmen 2-6 odayı aynı ekranda yürütür. Her oda ayrı bir oyundur; her soru
//! bütün odalarda aynı anda sorulur, hızlı odalar yavaş olanları bekler.

use crate::ag::{self, Baglanti, Giris, Hat, Is, OdaHatasi};
use crate::arac::*;
use crate::cizim::Cizim;
use crate::kayit::Kayit;
use crate::lobi::lobi_ciz;
use crate::masa::{Bekledigi, Masa};
use crate::oda::Oda;
use crate::oyun::{Ayar, Durum, Yurutucu};
use crate::rapor::Rapor;
use crate::ses::{Ses, Tur};
use crate::sorular::Soru;
use crate::uygulama::{Ekran, Uygulama, siralama_ciz};
use eframe::egui::{emath::TSTransform, *};
use rand::seq::IndexedRandom;
use serde_json::json;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Küçük oyunun çizildiği alan; odanın kutusuna sığacak kadar küçültülür.
const IC: Vec2 = vec2(420.0, 860.0);
/// Bir oda öbürlerini bu kadar bekletirse öğretmen beklemeden geçirebilir.
const UZUN_BEKLEME: Duration = Duration::from_secs(15);

enum Faz {
    Aciliyor(Is<Result<Giris, OdaHatasi>>),
    Acilamadi,
    Lobi(Oda),
    Oyun(Box<Masa>),
    Bitti(Box<Bitti>),
}

struct Bitti {
    durum: Durum,
    bas: f64,
    rapor: Option<Rapor>,
    rapor_acik: bool,
    kopyalandi: Option<f64>,
}

struct TekOda {
    no: usize,
    faz: Faz,
    bag: Option<Baglanti>,
    koptu: bool,
}

pub struct Coklu {
    odalar: Vec<TekOda>,
    ayar: Ayar,
    sorular: Vec<&'static Soru>,
    kullanilan: HashSet<&'static str>,
    basladi: bool,
    /// Öbürlerini bekleyen ilk odanın beklemeye başladığı an.
    bekleme: Option<Instant>,
    buyuk: Option<usize>,
}

impl TekOda {
    fn isle(&mut self, ctx: &Context, sunucu: &str, ayar: &Ayar) {
        if let Faz::Aciliyor(is) = &self.faz {
            match is.bak() {
                Some(Ok(g)) => {
                    self.bag = Some(Baglanti::ac(sunucu, g, true, Uygulama::uyandir(ctx)));
                    self.faz = Faz::Lobi(Oda::yeni(false));
                }
                Some(Err(_)) => self.faz = Faz::Acilamadi,
                None => {}
            }
        }
        let Some(bag) = &self.bag else { return };
        for v in bag.gelenler() {
            match &mut self.faz {
                Faz::Lobi(o) => o.isle(&v, ayar, None),
                Faz::Oyun(m) => m.y.mesaj(v),
                _ => {}
            }
        }
        if bag.hat() == Hat::Koptu && !self.koptu {
            self.koptu = true;
            match &self.faz {
                // Telefonlar gitti ama oyun burada: bilgisayarla sürer
                Faz::Oyun(m) => m.y.telefonlar_koptu(),
                Faz::Lobi(_) => self.faz = Faz::Acilamadi,
                _ => {}
            }
        }
        self.yolla();
    }

    fn yolla(&mut self) {
        let Some(bag) = &self.bag else { return };
        match &mut self.faz {
            Faz::Lobi(o) => o.giden.drain(..).for_each(|m| bag.yolla(m)),
            Faz::Oyun(m) => m.y.gidenler().into_iter().for_each(|m| bag.yolla(m)),
            _ => {}
        }
    }

    fn bekledigi(&self) -> Option<Bekledigi> {
        match &self.faz {
            Faz::Oyun(m) => m.bekledigi(),
            _ => None,
        }
    }

    fn hal(&self, ayar: &Ayar) -> String {
        match &self.faz {
            Faz::Aciliyor(_) => "Oda açılıyor…".into(),
            Faz::Acilamadi => "Açılamadı".into(),
            Faz::Lobi(o) => format!("{}/{} katıldı", o.dolu().len(), ayar.grup),
            Faz::Bitti(b) => format!("Bitti · kazanan: {}", b.durum.siralama()[0].ad()),
            Faz::Oyun(_) if self.bekledigi().is_some() => "Diğer odaları bekliyor".into(),
            Faz::Oyun(_) => "Oyunda".into(),
        }
    }

    /// Odanın oyun ekranı.
    fn ciz(&mut self, ui: &mut Ui, c: &mut Cizim, ses: &Ses, ayar: &Ayar) {
        let bitis = match &mut self.faz {
            Faz::Aciliyor(_) => {
                ui.add_space(300.0);
                yazi_orta(ui, "Oda açılıyor…", el(26.0), SOLUK);
                None
            }
            Faz::Acilamadi => {
                ui.add_space(300.0);
                yazi_orta(ui, "Bu oda açılamadı", el(28.0), MUREKKEP);
                yazi_orta(ui, "İnternet bağlantısı kopmuş ya da sunucu dolu olabilir. Diğer odalar etkilenmez.", el(19.0), SOLUK);
                None
            }
            Faz::Lobi(o) => {
                if let Some(bag) = &self.bag {
                    lobi_ciz(ui, c, ayar, o, bag, false);
                }
                None
            }
            Faz::Oyun(m) => {
                let ust = Frame::new().inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| ui.label(RichText::new(m.evre_yazisi()).font(el(22.0))));
                let kalan = ui.max_rect().with_min_y(ust.response.rect.bottom());
                let oyun = &mut ui.new_child(UiBuilder::new().id_salt("oyun").max_rect(kalan));
                m.goster(oyun, c, ses, false, 0.0).then(|| m.y.durum().clone())
            }
            Faz::Bitti(b) => {
                b.ciz(ui, c);
                None
            }
        };
        if let Some(durum) = bitis {
            self.yolla(); // son mesaj da telefonlara gitsin
            let rapor = Rapor::yeni(&durum);
            self.faz = Faz::Bitti(Box::new(Bitti { durum, bas: ui.input(|i| i.time), rapor, rapor_acik: false, kopyalandi: None }));
        }
    }
}

impl Bitti {
    fn ciz(&mut self, ui: &mut Ui, c: &mut Cizim) {
        if let Some(r) = self.rapor.as_ref().filter(|_| self.rapor_acik) {
            let geri = Frame::new().inner_margin(12).show(ui, |ui| hap(ui, c, simge::GERI, "Geri").clicked()).inner;
            r.goster(ui, c, &mut self.kopyalandi);
            self.rapor_acik = !geri;
            return;
        }
        let d = &self.durum;
        let t = (ui.input(|i| i.time) - self.bas) as f32;
        sutun(ui, "son", 520.0, |ui| {
            siralama_ciz(ui, c, d, &d.siralama(), t);
            if self.rapor.is_some() && Dugme::ikinci("Öğretmen raporu").alt("konular ve gruplar").goster(ui, c).clicked() {
                self.rapor_acik = true;
            }
        });
    }
}

impl Coklu {
    fn yeni(ctx: &Context, kayit: &Kayit) -> Self {
        let ayar = kayit.ayar.clone();
        let odalar = (1..=ayar.oda).map(|no| {
            let sunucu = kayit.sunucu_adresi();
            let is = Is::baslat(Uygulama::uyandir(ctx), move || ag::oda_kur(&sunucu));
            TekOda { no, faz: Faz::Aciliyor(is), bag: None, koptu: false }
        }).collect();
        Coklu { odalar, ayar, sorular: kayit.kendi.secilenler(), kullanilan: HashSet::new(), basladi: false, bekleme: None, buyuk: None }
    }

    /// Her soru oyunlarda bir kez sorulur; hepsi bitince baştan başlanır.
    fn soru_sec(&mut self) -> &'static Soru {
        if self.sorular.iter().all(|q| self.kullanilan.contains(q.id.as_str())) {
            self.kullanilan.clear();
        }
        let l: Vec<_> = self.sorular.iter().copied().filter(|q| !self.kullanilan.contains(q.id.as_str())).collect();
        let q = l.choose(&mut rand::rng()).expect("soru seçilmeden oda açılmaz");
        self.kullanilan.insert(&q.id);
        q
    }

    fn basla(&mut self) {
        for (sira, o) in self.odalar.iter_mut().enumerate() {
            if let Faz::Lobi(oda) = &mut o.faz {
                let y = Yurutucu::oda_oyunu(self.ayar.clone(), std::mem::take(oda), Some(self.sorular.clone()), rand::random());
                o.faz = Faz::Oyun(Box::new(Masa::coklu(y, sira)));
                self.basladi = true;
            }
        }
    }

    /// Bekleyen odaları birlikte ilerletir: önce kart bekleyenler geçer, herkes soru bekliyorsa soru gider.
    fn ilerlet(&mut self, zorla: bool) {
        let bekleyen: Vec<Option<Bekledigi>> = self.odalar.iter().filter(|o| matches!(o.faz, Faz::Oyun(_))).map(TekOda::bekledigi).collect();
        if bekleyen.iter().all(Option::is_none) {
            self.bekleme = None;
            return;
        }
        self.bekleme.get_or_insert_with(Instant::now);
        if !zorla && bekleyen.iter().any(Option::is_none) {
            return;
        }
        let ne = if bekleyen.contains(&Some(Bekledigi::Gecis)) { Bekledigi::Gecis } else { Bekledigi::Soru };
        let soru = (ne == Bekledigi::Soru).then(|| self.soru_sec());
        for o in self.odalar.iter_mut().filter(|o| o.bekledigi() == Some(ne)) {
            if let Faz::Oyun(m) = &mut o.faz {
                match soru {
                    Some(q) => m.soru_ver(q),
                    None => m.gecir(),
                }
            }
        }
        self.bekleme = None;
    }

    fn kapat(&self) {
        self.odalar.iter().filter_map(|o| o.bag.as_ref()).for_each(|b| b.yolla((None, json!({ "tip": "kapandi" }))));
    }
}

/// `ic`i `boy` büyüklüğünde bir ekrana çizip `yer`e sığdırır.
fn sigdir(ui: &mut Ui, no: usize, yer: Rect, boy: Vec2, ic: impl FnOnce(&mut Ui)) {
    let olcek = (yer.width() / boy.x).min(yer.height() / boy.y).max(0.05);
    let sol_ust = pos2(yer.center().x - boy.x * olcek / 2.0, yer.top());
    let donusum = TSTransform::new(sol_ust.to_vec2(), olcek);
    let katman = LayerId::new(ui.layer_id().order, ui.scope_id().with(("oda", no)));
    ui.ctx().set_sublayer(ui.layer_id(), katman);
    let mut cocuk = ui.new_child(UiBuilder::new().id_salt(("oda", no)).layer_id(katman).max_rect(Rect::from_min_size(Pos2::ZERO, boy)));
    cocuk.set_clip_rect(donusum.inverse() * yer.intersect(ui.clip_rect()));
    ic(&mut cocuk);
    ui.ctx().set_transform_layer(katman, donusum);
}

impl Uygulama {
    pub fn coklu_ac(&mut self, ctx: &Context) {
        self.coklu = Some(Coklu::yeni(ctx, &self.kayit));
        self.git(Ekran::Coklu);
    }

    /// Geri: büyütülmüş oda varsa küçülür.
    pub fn coklu_geri(&mut self) -> bool {
        self.coklu.as_mut().is_some_and(|k| k.buyuk.take().is_some())
    }

    /// Bütün odalar kapanır, telefonlardaki oyuncular oyundan çıkar.
    pub fn coklu_kapat(&mut self) {
        if let Some(k) = self.coklu.take() {
            k.kapat();
        }
    }

    pub fn coklu_ekrani(&mut self, ui: &mut Ui) {
        let sunucu = self.kayit.sunucu_adresi();
        let Some(k) = &mut self.coklu else { return self.git(Ekran::Kurulum) };
        let c = &mut self.cizim;
        k.odalar.iter_mut().for_each(|o| o.isle(ui.ctx(), &sunucu, &k.ayar));

        let hazir = k.odalar.iter().any(|o| matches!(o.faz, Faz::Lobi(_)));
        let bitti = k.basladi && k.odalar.iter().all(|o| matches!(o.faz, Faz::Bitti(_) | Faz::Acilamadi));
        let not = if bitti {
            "Bütün odalarda oyun bitti.".into()
        } else if k.basladi {
            "Oyunlar sürüyor. Her soru bütün odalarda aynı anda sorulur; hızlı odalar yavaş olanları bekler.".into()
        } else {
            format!("Her odaya en fazla {} grup katılır, her grubu bir öğrenci yönetir. Gruplar odanın kodunu girerek katılır; boş kalan yerlerde bilgisayar oynar.", k.ayar.grup)
        };
        let uzun = k.bekleme.is_some_and(|t| t.elapsed() > UZUN_BEKLEME);
        let mut zorla = false;
        let mut basla = false;
        let en = ui.available_width();
        let genis = en >= 900.0;
        Frame::new().inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
            let mut dugmeler = |ui: &mut Ui| {
                if !k.basladi {
                    ui.add_enabled_ui(hazir, |ui| basla = Dugme::ana("Oyunları başlat").goster(ui, c).clicked());
                }
                if uzun {
                    zorla = Dugme::ikinci("Bekleyen odaları şimdi devam ettir").boy(18.0, 44.0).goster(ui, c).clicked();
                }
            };
            let yazilar = |ui: &mut Ui| {
                yazi(ui, format!("{} oda", k.odalar.len()), el(30.0), VURGU_GOLGE);
                yazi(ui, not.as_str(), el(17.0), SOLUK);
            };
            if genis {
                ui.horizontal(|ui| {
                    let dugme_en = 280.0;
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - dugme_en - 12.0);
                        yazilar(ui);
                    });
                    ui.vertical(|ui| dugmeler(ui));
                });
            } else {
                yazilar(ui);
                dugmeler(ui);
            }
        });

        // Geniş ekranda odalar yan yana, darda alt alta
        let n = k.odalar.len();
        let tum = ui.available_rect_before_wrap().shrink2(vec2(12.0, 6.0));
        let ses = &self.ses;
        let sutunlar = n.min((tum.width() / 200.0) as usize).max(1);
        let satirlar = n.div_ceil(sutunlar);
        const ARA: f32 = 10.0;
        let oda_en = (tum.width() - ARA * (sutunlar - 1) as f32) / sutunlar as f32;
        let oda_boy = ((tum.height() - ARA * (satirlar - 1) as f32) / satirlar as f32).max((oda_en * 1.5).min(tum.height()));
        let buyuk = k.buyuk;
        let mut tikla = None;
        ScrollArea::vertical().id_salt("odalar").auto_shrink(false).show_viewport(ui, |ui, _| {
            let bas = ui.max_rect().min + vec2(12.0, 6.0);
            ui.allocate_space(vec2(tum.width(), satirlar as f32 * (oda_boy + ARA)));
            for o in &mut k.odalar {
                let i = o.no - 1;
                let (x, y) = ((i % sutunlar) as f32, (i / sutunlar) as f32);
                let mut r = Rect::from_min_size(bas + vec2(x * (oda_en + ARA), y * (oda_boy + ARA)), vec2(oda_en, oda_boy));
                let mut oda_ui = ui.new_child(UiBuilder::new().id_salt(("kutu", o.no)).max_rect(r));
                if buyuk == Some(o.no) {
                    r = tum;
                    oda_ui.set_clip_rect(tum.expand(6.0));
                } else if buyuk.is_some() {
                    // Arkada kalan oda çizilmez ama oyunu sürer
                    oda_ui.set_clip_rect(Rect::from_min_size(r.min, Vec2::ZERO));
                }
                if kutu_ciz(&mut oda_ui, r, o, &k.ayar, buyuk == Some(o.no)) {
                    tikla = Some(o.no);
                }
                let yer = r.with_min_y(r.top() + 44.0).shrink(4.0);
                // Büyütülen oda, tek odadaki gibi ekranı doldurur
                let boy = if buyuk == Some(o.no) { yer.size() } else { IC };
                sigdir(&mut oda_ui, o.no, yer, boy, |ui| o.ciz(ui, c, ses, &k.ayar));
            }
        });
        if let Some(no) = tikla {
            k.buyuk = if k.buyuk == Some(no) { None } else { Some(no) };
        }
        if basla {
            k.basla();
            self.ses.cal(Tur::Dogru);
        }
        k.ilerlet(zorla);
        k.odalar.iter_mut().for_each(TekOda::yolla);
        if k.basladi && !bitti {
            ui.ctx().request_repaint_after_secs(1.0 / 30.0);
        } else {
            ui.ctx().request_repaint_after_secs(1.0);
        }
    }
}

/// Odanın çerçevesi ve başlığı; "Büyüt"e basıldıysa `true`.
fn kutu_ciz(ui: &mut Ui, r: Rect, o: &TekOda, ayar: &Ayar, buyuk: bool) -> bool {
    golgeli(ui.painter(), r, 18, ZEMIN, CIZGI, 3.0);
    let ust = Rect::from_min_size(r.min, vec2(r.width(), 44.0));
    ui.painter().rect_filled(ust, CornerRadius { nw: 18, ne: 18, sw: 0, se: 0 }, BEYAZ);
    let ui = &mut ui.new_child(UiBuilder::new().id_salt("bas").max_rect(ust.shrink2(vec2(10.0, 4.0))).layout(Layout::left_to_right(Align::Center)));
    ui.label(RichText::new(format!("Oda {}", o.no)).font(el(18.0)));
    ui.label(RichText::new(o.bag.as_ref().map_or("····", |b| b.kod())).font(el(22.0)).background_color(ZEMIN2));
    let renk = if o.bekledigi().is_some() { VURGU_GOLGE } else { SOLUK };
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let tik = kucuk_dugme(ui, if buyuk { "Küçült" } else { "Büyüt" }).clicked();
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(o.hal(ayar)).font(el(15.0)).color(renk)).truncate()));
        tik
    }).inner
}
