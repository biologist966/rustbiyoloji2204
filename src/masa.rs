//! Oyun ekranı: vücut haritası, efektler ve soru kartı.

use crate::arac::*;
use crate::beden::*;
use crate::cizim::{Cizim, HARITA_BOY, HARITA_EN, Kat, Resim};
use crate::oyun::*;
use crate::ses::{Ses, Tur};
use crate::uc::{Bakis, Boya};
use eframe::egui::*;
use std::f32::consts::{PI, TAU};

struct SoruEkrani {
    tur: Box<SoruTuru>,
    /// Sorunun ekrana geldiği an.
    bas: f64,
    secilen: Option<usize>,
    sonuc: Option<(SoruSonucu, f64)>,
    son_saniye: i32,
    kaydirildi: bool,
}

impl SoruEkrani {
    /// Cevap süresinin geçen kısmı; okuma sürüyorsa eksi.
    fn gecen(&self, saat: f64) -> f32 {
        (saat - self.bas) as f32 - self.tur.okuma
    }
}

pub struct Masa {
    pub y: Yurutucu,
    /// Ekranın şu an yaptığı iş ve başladığı an.
    adim: Option<(Adim, f64)>,
    /// Bu ekran üstüne düşeni yaptı; öbür cihazlar bekleniyor.
    yanitlandi: bool,
    /// Oyun saati: menü açıkken ve öğretmen duraklatınca durur.
    saat: f64,
    son_kare: Option<f64>,
    efektler: Vec<(Efekt, f64)>,
    soru: Option<SoruEkrani>,
    spor_acik: bool,
    balon: Option<(Bolge, f64)>,
    mut_kart: Option<(Rol, String, f64)>,
    /// Elenen grup ve yazının çıktığı an.
    elenen: Option<(Rol, f64)>,
    /// Çoklu odadaki odalardan biri: küçük ve sessiz; kartlar süre dolunca bütün odalarda birlikte geçer.
    coklu: bool,
    /// 3D vücudun açısı ve hareketi.
    bakis: Bakis,
    /// Bu karede harita 3D çizildi.
    uc_boyut: bool,
    /// Alttaki durum kartının bu oyundaki en uzun hâli: harita her yazıda oynamaz, yalnızca bir kez küçülür.
    kart_boyu: f32,
}

/// Çoklu odada bütün odaların birbirini beklediği iki yer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bekledigi {
    /// "Tamam" ya da "Haritada gör".
    Gecis,
    Soru,
}

/// Çoklu odada kartlar bu kadar saniye sonra kendiliğinden geçer.
const OTO_SURE: f64 = 6.0;

const UCUS_ARA: f32 = 0.07;
const UCUS_SURE: f32 = 0.9;

fn sure(a: &Adim) -> Option<f32> {
    match a {
        Adim::Bekle(s) => Some(*s),
        Adim::Bildir(..) => Some(1.25),
        Adim::Ok { .. } => Some(0.6),
        Adim::Ucus { adet, .. } => Some((*adet - 1) as f32 * UCUS_ARA + UCUS_SURE),
        Adim::Dalga { .. } => Some(1.0),
        _ => None,
    }
}

/// Haritanın (360×640) ekrandaki yeri.
#[derive(Clone, Copy)]
struct Donusum {
    sol_ust: Pos2,
    k: f32,
}

impl Donusum {
    fn p(&self, (x, y): Nokta) -> Pos2 {
        self.sol_ust + vec2(x, y) * self.k
    }
    fn kutu(&self, r: Rect) -> Rect {
        Rect::from_min_size(self.sol_ust + r.min.to_vec2() * self.k, r.size() * self.k)
    }
}

impl Masa {
    pub fn yeni(y: Yurutucu) -> Self {
        Masa { y, adim: None, yanitlandi: false, saat: 0.0, son_kare: None, efektler: vec![], soru: None, spor_acik: false, balon: None, mut_kart: None, elenen: None, coklu: false, bakis: Bakis::yeni(0), uc_boyut: false, kart_boyu: 64.0 }
    }

    /// `sira`: odanın sırası.
    pub fn coklu(y: Yurutucu, sira: usize) -> Self {
        Masa { coklu: true, bakis: Bakis::yeni(sira), ..Self::yeni(y.coklu()) }
    }

    /// Bu odanın öbür odaları beklediği şey.
    pub fn bekledigi(&self) -> Option<Bekledigi> {
        match self.acik_adim()? {
            (Adim::SoruIste, _) => Some(Bekledigi::Soru),
            (Adim::Duyuru { .. } | Adim::Sonuc(_), t0) if self.coklu && self.saat - t0 >= OTO_SURE => Some(Bekledigi::Gecis),
            _ => None,
        }
    }
    pub fn gecir(&mut self) {
        self.yanitla(Cevap::Tamam);
    }
    pub fn soru_ver(&mut self, q: &'static crate::sorular::Soru) {
        self.yanitla(Cevap::Soru(q));
    }

    /// Kartı geçen düğme. Çoklu odada geri sayar, sonra öbür odaları bekler.
    /// `oto`: arkadaşla oyunda kartın kendiliğinden kapanacağı süre.
    fn gec_dugmesi(coklu: bool, oto: Option<f64>, gecen: f64, ui: &mut Ui, c: &mut Cizim, t: &str, boy: f32, en_az: f32) -> bool {
        let kalan = OTO_SURE - gecen.floor();
        if !coklu {
            let kalan = oto.map(|s| (s - gecen).ceil()).filter(|&k| k > 0.0);
            let t = kalan.map_or(t.into(), |k| format!("{t} ({k})"));
            Dugme::ana(&t).boy(boy, en_az).goster(ui, c).clicked()
        } else if kalan > 0.0 {
            Dugme::ana(&format!("{t} ({kalan})")).boy(boy, en_az).goster(ui, c).clicked()
        } else {
            ui.add_enabled_ui(false, |ui| Dugme::ana("Diğer odalardaki gruplar bekleniyor…").boy(17.0, en_az).goster(ui, c));
            false
        }
    }

    fn yanitla(&mut self, c: Cevap) {
        self.y.cevapla(c);
        self.yanitlandi = true;
    }

    /// Kullanıcıdan beklenen iş ve başladığı an.
    fn acik_adim(&self) -> Option<(&Adim, f64)> {
        self.adim.as_ref().filter(|_| !self.yanitlandi).map(|(a, t)| (a, *t))
    }

    pub fn cevrimici(&self) -> bool {
        self.y.durum().oda != OdaTuru::Yok
    }

    /// Duraklatma yalnızca öğretmen odasında, odayı kuranındır.
    pub fn duraklatilir(&self) -> bool {
        let d = self.y.durum();
        d.oda == OdaTuru::Ogretmen && !d.misafir
    }

    /// Süresi dolan işleri bitirir ve oyunu ilerletir. Oyun bittiyse `true`.
    fn ilerle(&mut self, ses: &Ses) -> bool {
        self.y.saat(self.saat);
        loop {
            if let Some((a, t0)) = self.acik_adim() {
                let gecen = self.saat - t0;
                match a {
                    Adim::MutasyonSor { sure: Some(s), .. } if gecen >= *s as f64 => self.yanitla(Cevap::Evet(false)),
                    a if sure(a).is_some_and(|s| gecen >= s as f64) => self.yanitla(Cevap::Tamam),
                    _ => {}
                }
            }
            let adim = self.y.ilerlet();
            for e in self.y.efektler() {
                match e {
                    Efekt::Ses(_) if self.coklu => {}
                    Efekt::Ses(t) => ses.cal(t),
                    Efekt::MutasyonKarti { rol, ek } => self.mut_kart = Some((rol, ek, self.saat)),
                    Efekt::Elendi(rol) => self.elenen = Some((rol, self.saat)),
                    e => self.efektler.push((e, self.saat)),
                }
            }
            let Some(a) = adim else { return self.y.bitti() };
            match &a {
                Adim::Soru(tur) => {
                    self.soru = Some(SoruEkrani { tur: tur.clone(), bas: self.saat, secilen: None, sonuc: None, son_saniye: 99, kaydirildi: false });
                }
                Adim::Sonuc(s) => {
                    if let Some(q) = &mut self.soru {
                        q.sonuc = Some((s.clone(), self.saat));
                    }
                }
                _ => self.soru = None,
            }
            self.spor_acik = false;
            self.yanitlandi = false;
            self.adim = Some((a, self.saat));
        }
    }

    /// Yatay telefonda harita ile yan sütunun yerleri; öbür ekranlarda `None`.
    pub fn yerlesim(tum: Rect) -> Option<(Rect, Rect)> {
        // Yalnızca yatay telefonda; büyük ekranda HTML sürümündeki gibi tek sütun ortada durur
        if !(genis_mi(tum.size()) && alcak_mi(tum.size())) {
            return None;
        }
        const ARA: f32 = 24.0;
        let en_az = if tum.width() >= 900.0 { 380.0 } else { 0.0 };
        let en = (tum.height() * 0.62).max(en_az).min(tum.width() * 0.5);
        let yan = (tum.width() - en - ARA - 16.0).min(520.0);
        let sol = tum.center().x - (en + ARA + yan) / 2.0;
        Some((
            Rect::from_min_size(pos2(sol, tum.top()), vec2(en, tum.height())),
            Rect::from_min_size(pos2(sol + en + ARA, tum.top()), vec2(yan, tum.height())),
        ))
    }

    /// Ekranı çizer; oyun bittiyse `true` döner. `durdu`: menü açık.
    /// `yan_ust`: yan sütunun üstünde başka şeye (üst çubuk) ayrılan yükseklik.
    pub fn goster(&mut self, ui: &mut Ui, c: &mut Cizim, ses: &Ses, durdu: bool, yan_ust: f32) -> bool {
        let simdi = ui.input(|i| i.time);
        // Birlikte oyunda menü açmak oyunu durdurmaz, uygulamadan çıkanı da öbürleri beklemez
        let cevrimici = self.cevrimici();
        let durdu = durdu && !cevrimici;
        let durakladi = self.y.durum().durakladi;
        if let (Some(o), false) = (self.son_kare, durdu || durakladi) {
            self.saat += if cevrimici { simdi - o } else { (simdi - o).min(0.5) };
        }
        self.son_kare = Some(simdi);
        if !durdu && self.ilerle(ses) {
            return true;
        }
        let durdu = durdu || durakladi;

        let tum = ui.available_rect_before_wrap();
        let (genis, harita, yan) = match Self::yerlesim(tum) {
            Some((h, mut y)) => {
                y.min.y += yan_ust;
                (true, h, y)
            }
            None => {
                let r = Rect::from_center_size(tum.center(), vec2(tum.width().min(480.0), tum.height()));
                (false, r, r)
            }
        };
        if genis || self.soru.is_none() {
            self.harita_ekrani(ui, c, harita, !genis);
        }
        let mut bol = ui.new_child(UiBuilder::new().id_salt("yan").max_rect(yan));
        if self.soru.is_some() {
            if self.soru_ekrani(&mut bol, c, ses, durdu) == Some(true) {
                self.yanitla(Cevap::Tamam);
            }
        } else if genis {
            self.yan_ekran(&mut bol, c);
        }
        if !durdu {
            self.kartlar(ui, tum, c);
            self.elenme_yazisi(ui, tum, c);
        }
        self.sonraki_kare(ui.ctx(), durdu, c.hafif);
        false
    }

    /// Hareketli anlarda ekranın tam hızında, beklerken saniyede 30 kare çizilir (pil ve ısınma).
    /// Hafif görünümde ikisi de azalır.
    fn sonraki_kare(&self, ctx: &Context, durdu: bool, hafif: bool) {
        if durdu {
            return;
        }
        let hareketli = !self.efektler.is_empty()
            || matches!(self.adim, Some((Adim::Ok { .. } | Adim::Ucus { .. } | Adim::Dalga { .. } | Adim::Bildir(..), _)))
            || self.elenen.is_some()
            || self.soru.as_ref().and_then(|q| q.sonuc.as_ref()).is_some_and(|(_, t0)| self.saat - t0 < 1.5);
        if hareketli && !hafif {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after_secs(if !hafif { 1.0 / 30.0 } else if hareketli { 0.045 } else { 0.1 });
        }
    }

    // ---------- Harita ----------

    fn harita_ekrani(&mut self, ui: &mut Ui, c: &mut Cizim, r: Rect, durum_altta: bool) {
        let mut ui = ui.new_child(UiBuilder::new().id_salt("harita").max_rect(r));
        if durum_altta {
            ui.add_space(4.0);
            self.skorlar(&mut ui, c);
        }
        let mut alan = ui.available_rect_before_wrap();
        if durum_altta {
            alan.max.y -= self.kart_boyu + 19.0;
        }
        self.harita(&mut ui, c, alan);
        // Sıra bu cihazdaki gruptayken haritanın çevresi rol rengindedir
        if let Some((ben, t)) = self.sira_bende() {
            ui.painter().rect_stroke(alan.shrink(3.0), 22, Stroke::new(5.0, rol_renk(ben)), StrokeKind::Middle);
            self.sira_yazisi(&ui, c, ben, t);
        }
        if durum_altta {
            let kart = Rect::from_min_max(pos2(r.left() + 10.0, alan.bottom()), r.max - vec2(10., 15.));
            self.durum_karti(&mut ui, c, kart, true);
        }
    }

    /// Hedef seçme sırası bu cihazdaysa: grubu ve sıranın başlamasından beri geçen saniye.
    fn sira_bende(&self) -> Option<(Rol, f32)> {
        let ben = self.y.durum().ben?;
        match self.acik_adim() {
            Some((Adim::Sec { .. }, t0)) => Some((ben, (self.saat - t0) as f32)),
            _ => None,
        }
    }

    /// Üstte kısa süre duran "Sıra sende!" yazısı.
    fn sira_yazisi(&self, ui: &Ui, c: &mut Cizim, ben: Rol, t: f32) {
        if t > 3.0 {
            return;
        }
        let soluk = ((3.0 - t) / 0.4).min(1.0);
        let boy = yumusak(t / 0.35) * if c.hafif || !(0.45..2.65).contains(&t) { 1.0 } else { 1.0 + 0.035 * (1.0 - ((t - 0.45) * TAU / 1.1).cos()) };
        // Büyüyüp küçülen kutu; yazı her boyda yeniden çizilmesin diye sabit kalır
        let mut p = ui.ctx().layer_painter(LayerId::new(Order::Foreground, ui.scope_id().with("sira")));
        p.multiply_opacity(soluk);
        let (ust, alt) = (p.layout_no_wrap("Sıra sende!".into(), el(21.0), BEYAZ), p.layout_no_wrap("Parlayan bir organa dokun".into(), el(15.0), BEYAZ));
        let g = vec2(8.0 + 38.0 + 8.0 + ust.size().x.max(alt.size().x) + 18.0, 54.0);
        let m = pos2(ui.max_rect().center().x, if self.coklu { ui.max_rect().top() } else { ui.ctx().content_rect().top() } + 6.0 + g.y / 2.0);
        let k = Rect::from_center_size(m, g * boy);
        golgeli(&p, k, 27, rol_renk(ben), Color32::from_black_alpha(51), 4.0);
        if boy > 0.9 {
            let sol = m.x - g.x / 2.0;
            p.circle_filled(pos2(sol + 27.0, m.y), 19.0, BEYAZ);
            rol_ciz(&p, c, ben, pos2(sol + 27.0, m.y), 36.0);
            p.galley(pos2(sol + 54.0, m.y - 24.0), ust, BEYAZ);
            p.galley(pos2(sol + 54.0, m.y + 1.0), alt, BEYAZ);
        }
    }

    /// Bir grup oyundan çıkınca ortada 3 saniye duran yazı.
    fn elenme_yazisi(&mut self, ui: &Ui, alan: Rect, c: &mut Cizim) {
        let Some((rol, t0)) = self.elenen else { return };
        let t = (self.saat - t0) as f32;
        if t > 3.0 {
            self.elenen = None;
            return;
        }
        let d = self.y.durum();
        let (baslik, alt) = if d.ben == Some(rol) {
            ("Elendin!".into(), "Başlangıç bölgen düştü. Oyunu izlemeye devam edebilirsin.")
        } else {
            (format!("{} elendi!", rol.ad()), "Başlangıç bölgesi düştü, oyundan çıktı.")
        };
        let en = (alan.width() - 32.0).min(330.0);
        let ortali = |t: String, f, r| {
            let mut is = text::LayoutJob::simple(t, f, r, en - 36.0);
            is.halign = Align::Center;
            ui.painter().layout_job(is)
        };
        let (ust, alt) = (ortali(baslik, el(32.0), MUREKKEP), ortali(alt.into(), el(19.0), SOLUK));
        let mut p = ui.ctx().layer_painter(LayerId::new(Order::Foreground, ui.scope_id().with("elenme")));
        p.multiply_opacity((t / 0.2).min((3.0 - t) / 0.4).clamp(0.0, 1.0));
        let k = Rect::from_center_size(alan.center(), vec2(en, 124.0 + ust.size().y + alt.size().y));
        golgeli(&p, k, 24, KART, CIZGI, 6.0);
        p.rect_stroke(k, 24, Stroke::new(3.0, rol_renk(rol)), StrokeKind::Inside);
        rol_ciz(&p, c, rol, pos2(k.center().x, k.top() + 56.0), 72.0);
        let y = k.top() + 100.0;
        let alt_y = y + ust.size().y + 4.0;
        p.galley(pos2(k.center().x, y), ust, MUREKKEP);
        p.galley(pos2(k.center().x, alt_y), alt, SOLUK);
    }

    fn secilebilir(&self) -> &[Bolge] {
        match self.acik_adim() {
            Some((Adim::Sec { spor, .. }, _)) if self.spor_acik => spor,
            Some((Adim::Sec { hedef, .. }, _)) => hedef,
            _ => &[],
        }
    }

    fn harita(&mut self, ui: &mut Ui, c: &mut Cizim, alan: Rect) {
        let k = (alan.width() / HARITA_EN).min(alan.height() / HARITA_BOY).max(0.1);
        let yer = Rect::from_center_size(alan.center(), vec2(HARITA_EN, HARITA_BOY) * k);
        let d = Donusum { sol_ust: yer.min, k };
        self.uc_boyut = self.y.durum().ayar.uc_boyut && c.uc.is_some();
        let cevap = ui.interact(yer, ui.scope_id().with("vucut"), if self.uc_boyut { Sense::click_and_drag() } else { Sense::click() });
        let p = ui.painter().with_clip_rect(ui.clip_rect());
        let saat = self.saat;
        let sec = self.secilebilir().to_vec();
        let durum = self.y.durum().clone();

        if self.uc_boyut {
            self.vucut_3d(ui, c, &cevap, yer, &durum, &sec);
        } else {
            self.vucut_2d(ui.ctx(), &p, c, &d, &durum, &sec);
        }

        // İşaretler: hangi organ kimde, başlangıç bölgesinin kaç direnci var
        for id in 0..BOLGE_SAYISI {
            let Some(o) = durum.sahip[id] else { continue };
            let m = d.p(self.merkez(id));
            let odak = durum.odak_mi(id);
            // 3D'de işaretler yarı saydam: altındaki organ görünsün
            let mut p = p.clone();
            if self.uc_boyut {
                p.multiply_opacity(if odak.is_some() { 0.72 } else { 0.5 });
            }
            if let Some(odak) = odak {
                p.circle_filled(m, (19.0 + 3.0 * (saat as f32 * TAU / 1.6).sin()) * k, rol_renk(o).gamma_multiply(0.45));
                p.circle(m, 17.0 * k, BEYAZ, Stroke::new(2.2 * k, renk(o.renk().1)));
                rol_ciz(&p, c, o, m, 28.0 * k);
                for i in 0..KULE {
                    let x = m + vec2((i as f32 - (KULE - 1) as f32 / 2.0) * 10.0, 23.0) * k;
                    p.circle(x, 4.0 * k, if i < odak.can { renk(0xff5d73) } else { BEYAZ }, Stroke::new(1.2 * k, MUREKKEP));
                }
            } else {
                p.circle(m, 12.5 * k, Color32::from_white_alpha(217), Stroke::new(1.8 * k, renk(o.renk().1)));
                rol_ciz(&p, c, o, m, 20.0 * k);
            }
        }

        self.efektleri_ciz(&p, c, &d);

        if self.uc_boyut {
            // Yanda boş yer varsa düğmeler vücudun üstüne binmez
            self.uc_dugmeleri(ui, c, pos2(alan.right().min(yer.right() + 60.0), yer.center().y));
        }

        // Dokunma: seçilebilir organ seçilir, öbürlerinin adı görünür
        // 3D'de üstüne gelince ad çıkmaz: her karede yüz bin üçgen aranmaz, çevirirken de göz yormaz
        if let Some(yer) = cevap.hover_pos().or(cevap.interact_pointer_pos()).filter(|_| !self.uc_boyut || cevap.clicked()) {
            let q = (yer - d.sol_ust) / k;
            let organ = match &c.uc {
                Some(u) if self.uc_boyut => u.dokunulan(&self.bakis, q.x, q.y),
                _ => c.bolge_bul(q.x, q.y),
            };
            if let Some(id) = organ {
                let olur = sec.contains(&id);
                if olur {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if cevap.clicked() {
                    if olur {
                        let spor = self.spor_acik;
                        self.yanitla(if spor { Cevap::SporBolge(id) } else { Cevap::Bolge(id) });
                    } else {
                        self.balon = Some((id, saat));
                    }
                } else if olur || cevap.hovered() && ui.input(|i| !i.any_touches()) {
                    self.balon_ciz(&p, &d, &durum, id, yer_siniri(alan));
                    return;
                }
            }
        }
        if let Some((id, t0)) = self.balon {
            if saat - t0 < 1.6 {
                self.balon_ciz(&p, &d, &durum, id, yer_siniri(alan));
            } else {
                self.balon = None;
            }
        }
    }

    /// Bölgenin ekranda o an durduğu yer (360×640).
    fn merkez(&self, id: Bolge) -> Nokta {
        if self.uc_boyut { self.bakis.yer(id) } else { BOLGELER[id].merkez }
    }

    /// Kurallar noktaları 2D haritaya göre verir; 3D'de organın o anki yerine çevrilir.
    fn nokta(&self, n: Nokta) -> Nokta {
        BOLGELER.iter().position(|b| b.merkez == n).map_or(n, |id| self.merkez(id))
    }

    fn vucut_3d(&mut self, ui: &mut Ui, c: &mut Cizim, cevap: &Response, yer: Rect, durum: &Durum, sec: &[Bolge]) {
        let (saat, t) = (self.saat, ui.input(|i| i.time));
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        let p = ui.painter().clone();
        let zemin = c.doku(ui.ctx(), Resim::KoyuZemin, yer.width() / HARITA_EN * ui.pixels_per_point());
        p.image(zemin, yer, uv, BEYAZ);
        if cevap.dragged() {
            self.bakis.cevir(cevap.drag_delta());
        }
        self.bakis.surukleniyor = cevap.dragged();
        if cevap.hovered() {
            let (teker, sol, sag) = ui.input(|i| (i.smooth_scroll_delta().y, i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight)));
            if teker != 0.0 {
                self.bakis.cevir(vec2(-teker * 0.36, 0.0));
            }
            if sol != sag {
                self.bakis.dondur(if sag { 0.3 } else { -0.3 }, t);
            }
        }
        let boya = Boya {
            sahip: durum.sahip,
            sec: sec.iter().chain(&durum.vurgu).copied().collect(),
            parla: self.efektler.iter().find_map(|(e, t0)| match e {
                Efekt::Parla(id) => Some((*id, (saat - t0) as f32 / 0.5)).filter(|x| x.1 < 1.0),
                _ => None,
            }),
            gecis: match &self.adim {
                Some((Adim::Dalga { rol, id, .. }, t0)) => Some((*id, *rol, (saat - t0) as f32 / 0.9)),
                _ => None,
            },
        };
        let Some(u) = &mut c.uc else { return };
        match u.ciz(ui.ctx(), &mut self.bakis, boya, yer.size()) {
            // Dokunun ilk satırı alttadır
            Some(doku) => drop(p.image(doku, yer, Rect::from_min_max(pos2(0., 1.), pos2(1., 0.)), BEYAZ)),
            None => ui.ctx().request_repaint_after_secs(0.05),
        }
        if u.ayrintili() {
            p.text(yer.left_bottom() + vec2(24.0, -10.0), Align2::LEFT_BOTTOM, "3D model: BodyParts3D, © DBCLS, CC BY 4.0", duz(10.0), Color32::from_white_alpha(128));
        }
        let ipucu = ui.ctx().animate_bool_with_time(cevap.id.with("ipucu"), !self.bakis.cevrildi, 0.6);
        if ipucu > 0.0 {
            let renk = BEYAZ.gamma_multiply(ipucu);
            let g = p.layout_no_wrap("Çevirmek için sürükle".into(), el(16.0), renk);
            let r = Rect::from_center_size(pos2(yer.center().x, yer.top() + 22.0), g.size() + vec2(28., 8.));
            p.rect_filled(r, 14, Color32::from_white_alpha((38.0 * ipucu) as u8));
            p.galley(r.min + vec2(14., 4.), g, renk);
        }
    }

    /// 3D görünümün sağındaki düğmeler: kemik, damar, sola ve sağa çevir.
    fn uc_dugmeleri(&mut self, ui: &mut Ui, c: &mut Cizim, sag: Pos2) {
        let t = ui.input(|i| i.time);
        let Some(mut k) = c.uc.as_ref().map(|u| u.katman) else { return };
        let mut dugme = |ui: &mut Ui, y: f32, svg: &'static str, ad: &str, acik: Option<bool>, ayna: bool| {
            let r = Rect::from_min_size(pos2(sag.x - 60.0, y), vec2(52.0, 48.0));
            let cevap = ui.interact(r, ui.scope_id().with(ad), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            cevap.widget_info(|| match acik {
                Some(a) => WidgetInfo::selected(accesskit::Role::CheckBox, true, a, ad),
                None => WidgetInfo::labeled(accesskit::Role::Button, true, ad),
            });
            let soluk = if acik == Some(false) { 0.55 } else { 1.0 };
            let p = ui.painter();
            golgeli(p, r, 14, Color32::from_white_alpha(232).gamma_multiply(soluk), Color32::from_black_alpha(68).gamma_multiply(soluk), 2.0);
            let i = Rect::from_center_size(r.center() - vec2(0., if acik.is_some() { 8. } else { 0. }), Vec2::splat(22.0));
            let doku = c.doku(ui.ctx(), Resim::Simge(svg, 0x4a2c1f), 22.0 / 24.0 * ui.pixels_per_point());
            let (a, b) = if ayna { (1.0, 0.0) } else { (0.0, 1.0) };
            p.image(doku, i, Rect { min: pos2(a, 0.), max: pos2(b, 1.) }, BEYAZ.gamma_multiply(soluk));
            if acik.is_some() {
                p.text(r.center_bottom() - vec2(0., 4.), Align2::CENTER_BOTTOM, ad, duz(12.0), MUREKKEP.gamma_multiply(soluk));
            }
            if cevap.has_focus() {
                p.rect_stroke(r.expand(1.0), 15, Stroke::new(2.0, VURGU), StrokeKind::Outside);
            }
            cevap.clicked()
        };
        let y = sag.y - 113.0;
        k.kemik ^= dugme(ui, y, simge::KEMIK, "Kemik", Some(k.kemik), false);
        k.damar ^= dugme(ui, y + 56.0, simge::DAMAR, "Damar", Some(k.damar), false);
        let sola = dugme(ui, y + 122.0, simge::SOLA_CEVIR, "Sola çevir", None, false);
        let saga = dugme(ui, y + 178.0, simge::SOLA_CEVIR, "Sağa çevir", None, true);
        if sola != saga {
            self.bakis.dondur(if saga { PI / 2.0 } else { -PI / 2.0 }, t);
        }
        if let Some(u) = &mut c.uc {
            u.katman = k;
        }
    }

    fn vucut_2d(&self, ctx: &Context, p: &Painter, c: &mut Cizim, d: &Donusum, durum: &Durum, sec: &[Bolge]) {
        let (k, saat) = (d.k, self.saat);
        c.hazirla(ctx, k * ctx.pixels_per_point(), &durum.oyuncular);
        if let Some(doku) = c.doku_arkada(ctx, Resim::Harita, k * ctx.pixels_per_point()) {
            let yer = d.kutu(Rect::from_min_size(Pos2::ZERO, vec2(HARITA_EN, HARITA_BOY)));
            p.image(doku, yer, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), BEYAZ);
        }
        let bolge = |c: &mut Cizim, id: Bolge, kat: Kat, renk: Color32| {
            let kutu = c.kutu(id);
            resim(p, c, Resim::Bolge(id, kat), d.kutu(kutu), kutu.width(), renk);
        };
        for id in 0..BOLGE_SAYISI {
            if let Some(o) = durum.sahip[id] {
                bolge(c, id, Kat::Desen(o), BEYAZ);
            }
        }
        if let Some((Adim::Dalga { rol, id, kaynak }, t0)) = &self.adim {
            // Renk dalgası, geldiği yerden başlayarak organın içinde yayılır
            let t = (saat - t0) as f32;
            let r = 6.0 + yumusak(t) * 190.0;
            dalga(p, c, d, *id, Kat::Desen(*rol), *kaynak, 0.0, r, BEYAZ);
            dalga(p, c, d, *id, Kat::Beyaz, *kaynak, r - 6.0, r, rol_renk(*rol).gamma_multiply(1.0 - t));
        }
        for (e, t0) in &self.efektler {
            if let Efekt::Parla(id) = e {
                let t = (saat - t0) as f32 / 0.5;
                if t < 1.0 {
                    bolge(c, *id, Kat::Beyaz, Color32::from_white_alpha((140.0 * (t * PI).sin()) as u8));
                }
            }
        }
        let nabiz = 0.5 - 0.5 * (saat as f32 * TAU / 1.2).cos();
        for &id in sec.iter().chain(&durum.vurgu) {
            bolge(c, id, Kat::Beyaz, Color32::from_white_alpha((30.0 + 85.0 * nabiz) as u8));
            bolge(c, id, Kat::Kenar, BEYAZ);
        }
    }

    fn balon_ciz(&self, p: &Painter, d: &Donusum, durum: &Durum, id: Bolge, sinir: Rangef) {
        let t = match durum.sahip[id] {
            Some(o) => format!("{} · {}", BOLGELER[id].ad, o.ad()),
            None => BOLGELER[id].ad.to_string(),
        };
        let m = d.p(self.merkez(id));
        let g = p.layout_no_wrap(t, el(18.0), BEYAZ);
        let yarim = g.size().x / 2.0 + 12.0;
        let x = m.x.clamp(sinir.min + yarim, (sinir.max - yarim).max(sinir.min + yarim));
        let koyu = MUREKKEP.gamma_multiply(0.93);
        let kutu = Rect::from_center_size(pos2(x, m.y - 26.0 * d.k - 14.0), vec2(yarim * 2.0, 30.0));
        p.rect_filled(kutu, 15, koyu);
        let u = pos2(m.x, kutu.bottom());
        p.add(Shape::convex_polygon(vec![u - vec2(6., 0.), u + vec2(6., 0.), u + vec2(0., 8.)], koyu, Stroke::NONE));
        p.galley(kutu.center() - g.size() / 2.0, g, BEYAZ);
    }

    fn efektleri_ciz(&mut self, p: &Painter, c: &mut Cizim, d: &Donusum) {
        let (saat, k) = (self.saat, d.k);
        match &self.adim {
            Some((Adim::Ok { rol, a, b }, _)) => {
                let (a, b) = (&self.nokta(*a), &self.nokta(*b));
                let orta = ((a.0 + b.0) / 2.0 + (b.1 - a.1) * 0.25, (a.1 + b.1) / 2.0 - (b.0 - a.0) * 0.25);
                let egri: Vec<Pos2> = (0..=32).map(|i| d.p(bezier(*a, orta, *b, i as f32 / 32.0))).collect();
                p.line(egri.clone(), Stroke::new(7.0 * k, Color32::from_white_alpha(200)));
                let kay = (saat as f32 * 50.0).rem_euclid(15.0) * k;
                p.extend(Shape::dashed_line_with_offset(&egri, Stroke::new(3.5 * k, rol_renk(*rol)), &[8.0 * k], &[7.0 * k], 15.0 * k - kay));
                p.circle_stroke(d.p(*b), (12.0 + 4.0 * (saat as f32 * TAU).sin()) * k, Stroke::new(3.0 * k, rol_renk(*rol)));
            }
            Some((Adim::Ucus { rol, a, b, adet }, t0)) => {
                let (a, b) = (&self.nokta(*a), &self.nokta(*b));
                for i in 0..*adet {
                    let t = ((saat - t0) as f32 - i as f32 * UCUS_ARA) / (UCUS_SURE - 0.25 * sapma(i, 3));
                    if !(0.0..1.0).contains(&t) {
                        continue;
                    }
                    let orta = ((a.0 + b.0) / 2.0 + (sapma(i, 1) - 0.5) * 70.0, (a.1 + b.1) / 2.0 + (sapma(i, 2) - 0.5) * 50.0 - 20.0);
                    let yer = d.p(bezier(*a, orta, *b, yumusak(t)));
                    rol_ciz(p, c, *rol, yer, 16.0 * k * (0.7 + 0.5 * (t * PI).sin()));
                }
            }
            _ => {}
        }
        let mut efektler = std::mem::take(&mut self.efektler);
        efektler.retain(|(e, t0)| {
            let t = (saat - t0) as f32;
            match e {
                Efekt::Halka { yer, renk: r, buyuk } => {
                    let q = t / 0.7;
                    if q < 1.0 {
                        p.circle_stroke(d.p(self.nokta(*yer)), (4.0 + yumusak(q) * buyuk) * k, Stroke::new((4.0 * (1.0 - q) + 1.0) * k, renk(*r).gamma_multiply(1.0 - q)));
                    }
                    q < 1.0
                }
                Efekt::Yazi { yer, yazi, renk: r } => {
                    let q = t / 1.3;
                    if q < 1.0 {
                        let soluk = if q < 0.7 { 1.0 } else { (1.0 - q) / 0.3 };
                        let yer = self.nokta(*yer);
                        let m = d.p((yer.0, yer.1 - 24.0 - 34.0 * yumusak(q)));
                        let boy = el(20.0 * k.max(0.9));
                        for i in 0..8 {
                            let a = i as f32 * PI / 4.0;
                            p.text(m + 2.0 * vec2(a.cos(), a.sin()), Align2::CENTER_CENTER, yazi, boy.clone(), BEYAZ.gamma_multiply(soluk));
                        }
                        p.text(m, Align2::CENTER_CENTER, yazi, boy, renk(*r).gamma_multiply(soluk));
                    }
                    q < 1.0
                }
                Efekt::Parla(_) => t < 0.5,
                _ => false,
            }
        });
        self.efektler = efektler;
        if let Some((Adim::Bildir(rol, yazi), t0)) = &self.adim {
            let t = (saat - t0) as f32;
            let g = p.layout(yazi.clone(), el(28.0), MUREKKEP, 230.0);
            let boy = vec2(g.size().x + 60.0 + 44.0, g.size().y.max(60.0) + 24.0);
            let orta = d.p((180.0, 270.0));
            let buyume = 0.6 + 0.4 * yumusak(t / 0.2);
            let kutu = Rect::from_center_size(orta, boy * buyume);
            golgeli(p, kutu, 24, KART, CIZGI, 6.0);
            p.rect_stroke(kutu, 24, Stroke::new(3.0, rol_renk(*rol)), StrokeKind::Inside);
            if t > 0.12 {
                rol_ciz(p, c, *rol, pos2(kutu.left() + 46.0, orta.y), 60.0);
                p.galley(pos2(kutu.left() + 84.0, orta.y - g.size().y / 2.0), g, MUREKKEP);
            }
        }
    }

    // ---------- Skor ve durum ----------

    /// Üst şeritteki iki satır.
    pub fn evre_yazisi(&self) -> (&'static str, String) {
        let d = self.y.durum();
        match d.faz {
            Faz::Baslangic => ("1. evre", "Başlangıç".into()),
            Faz::Yerlesme => ("2. evre", "Yerleşme".into()),
            Faz::Yayilma => ("3. evre", format!("Yayılma · {}. tur", d.hamle.max(1))),
            Faz::Seri => ("Seri modu", format!("Seri {}", d.seri)),
        }
    }

    /// Haritanın üstündeki şerit: evre yazısı `sol` kadar içeriden başlar. Soru açıkken görünmez.
    pub fn serit(&self, p: &Painter, r: Rect, sol: f32) {
        if self.soru.is_some() {
            return;
        }
        p.rect_filled(r, 0, ZEMIN2);
        let (ust, alt) = self.evre_yazisi();
        let m = pos2(r.left() + sol, r.center().y - 4.0);
        p.text(m, Align2::LEFT_BOTTOM, ust, el(15.0), SOLUK);
        p.text(m - vec2(0., 2.), Align2::LEFT_TOP, alt, el(21.0), MUREKKEP);
    }

    /// Haritanın üstündeki puan satırı.
    fn skorlar(&self, ui: &mut Ui, c: &mut Cizim) {
        let d = self.y.durum();
        let p = ui.painter().clone();
        let l: Vec<_> = d.oyuncular.iter().map(|&o| {
            let n = if d.faz == Faz::Seri { d.bolgeleri(o).len() as i32 } else { d.puan(o) };
            (o, n, p.layout_no_wrap(if d.faz == Faz::Seri { format!("{n} organ") } else { n.to_string() }, el(18.0), MUREKKEP))
        }).collect();
        const ARA: f32 = 6.0;
        let toplam = l.iter().map(|x| x.2.size().x + 43.0 + ARA).sum::<f32>() - ARA;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let mut x = r.center().x - toplam / 2.0;
        for (o, n, g) in l {
            let k = Rect::from_min_size(pos2(x, r.top() + 2.0), vec2(g.size().x + 43.0, 32.0));
            let mut p = p.clone();
            p.multiply_opacity(if d.elendi[o as usize] { 0.4 } else { 1.0 });
            // Puan değişince kısa süre büyür ve sararır
            let kimlik = ui.scope_id().with(("puan", o as usize));
            let (eski, an) = ui.data(|d| d.get_temp(kimlik)).unwrap_or((n, f64::MIN));
            let an = if eski != n { self.saat } else { an };
            ui.data_mut(|d| d.insert_temp(kimlik, (n, an)));
            let t = (self.saat - an) as f32 / 0.6;
            let buyume = if t < 1.0 { (t * PI).sin() } else { 0.0 };
            let kutu = Rect::from_center_size(k.center(), k.size() * (1.0 + 0.16 * buyume));
            let zemin = BEYAZ.lerp_to_gamma(renk(0xfff1c9), buyume);
            if Some(o) == d.ben {
                golgeli(&p, kutu, 19, zemin, zemin, 0.0);
                p.rect_stroke(kutu, 19, Stroke::new(2.5, VURGU), StrokeKind::Outside);
            } else {
                golgeli(&p, kutu, 19, zemin, CIZGI, 2.0);
            }
            rol_ciz(&p, c, o, pos2(k.left() + 16.0, k.center().y), 28.0);
            let y = k.center().y;
            p.galley(pos2(k.left() + 33.0, y - g.size().y / 2.0), g.clone(), MUREKKEP);
            if d.elendi[o as usize] {
                p.hline(k.left() + 4.0..=k.right() - 8.0, y, Stroke::new(1.5, MUREKKEP));
            }
            x += k.width() + ARA;
        }
    }

    /// Oyunda ne olduğunu yazan kart, `alan`ın altına (ya da üstüne) dayalı.
    fn durum_karti(&mut self, ui: &mut Ui, c: &mut Cizim, alan: Rect, altta: bool) {
        let d = self.y.durum().clone();
        let sira = self.sira_bende().map(|x| x.0);
        let (y1, y2) = if sira.is_some() { (BEYAZ, BEYAZ) } else { (MUREKKEP, SOLUK) };
        let p = ui.painter().clone();
        let sol = 14.0 + if d.yazi.rol.is_some() { 54.0 } else { 0.0 };
        let en = (alan.width() - sol - 14.0).max(40.0);
        let (b, a) = if altta { (21.0, if sira.is_some() { 19.0 } else { 17.0 }) } else { (18.0, 15.0) };
        let satir = |t: &str, boy: f32, satir: f32, renk| {
            let mut is = text::LayoutJob { wrap: text::TextWrapping::wrap_at_width(en), ..Default::default() };
            is.append(&d.doldur(t), 0.0, TextFormat { line_height: Some((boy * satir).round()), ..TextFormat::simple(el(boy), renk) });
            p.layout_job(is)
        };
        let (g1, g2) = (satir(&d.yazi.baslik, b, 1.15, y1), satir(&d.yazi.alt, a, 1.3, y2));
        let yazi_boyu = g1.size().y + if d.yazi.alt.is_empty() { 0.0 } else { g2.size().y };
        let sporlu = matches!(self.acik_adim(), Some((Adim::Sec { spor, .. }, _)) if !spor.is_empty());
        let govde = yazi_boyu.max(if d.yazi.rol.is_some() { 44.0 } else { 0.0 });
        let boy = (govde + 20.0 + if sporlu { 46.0 } else { 0.0 }).max(if altta { 64.0 } else { 0.0 });
        self.kart_boyu = self.kart_boyu.max(boy);
        let ust = if altta { alan.bottom() - boy } else { alan.top() };
        let k = Rect::from_min_size(pos2(alan.left(), ust), vec2(alan.width(), boy));
        golgeli(&p, k, 18, sira.map_or(KART, rol_renk), CIZGI, 3.0);
        ui.interact(k, ui.scope_id().with("durum"), Sense::hover()).widget_info(|| WidgetInfo::labeled(accesskit::Role::Label, true, format!("{}. {}", d.doldur(&d.yazi.baslik), d.doldur(&d.yazi.alt))));
        let orta = if sporlu { k.top() + 10.0 + govde / 2.0 } else { k.center().y };
        if let Some(r) = d.yazi.rol {
            let m = pos2(k.left() + 14.0 + 22.0, orta);
            if sira.is_some() {
                p.circle_filled(m, 23.0, BEYAZ);
            }
            rol_ciz(&p, c, r, m, if sira.is_some() { 38.0 } else { 44.0 });
        }
        let y = orta - yazi_boyu / 2.0;
        let g1_boy = g1.size().y;
        p.galley(pos2(k.left() + sol, y), g1, y1);
        p.galley(pos2(k.left() + sol, y + g1_boy), g2, y2);
        if sporlu {
            let t = if self.spor_acik { "Vazgeç, komşu organ seç" } else { "Spor yayılımını kullan (1 kez)" };
            let r = Rect::from_min_size(pos2(k.left() + 14.0, k.bottom() - 48.0), vec2(k.width() - 28.0, 38.0));
            let cevap = ui.interact(r, ui.scope_id().with("spor"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            cevap.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, true, t));
            p.rect(r, 12, if cevap.hovered() { renk(0xeef9f0) } else { BEYAZ }, Stroke::new(if cevap.has_focus() { 4.0 } else { 2.0 }, rol_renk(Rol::Mantar)), StrokeKind::Inside);
            let g = p.layout_no_wrap(t.into(), el(16.0), MUREKKEP);
            let sol = r.center().x - (g.size().x + 24.0) / 2.0;
            resim(&p, c, Resim::Simge(simge::DNA, 0x4a2c1f), Rect::from_center_size(pos2(sol + 9.0, r.center().y), Vec2::splat(18.0)), 24.0, BEYAZ);
            p.galley(pos2(sol + 24.0, r.center().y - g.size().y / 2.0), g, MUREKKEP);
            if cevap.clicked() {
                self.spor_acik = !self.spor_acik;
            }
        }
    }

    /// Yatay telefonda haritanın yanında, soru yokken: puanlar ve durum.
    fn yan_ekran(&mut self, ui: &mut Ui, c: &mut Cizim) {
        self.skorlar(ui, c);
        ui.add_space(6.0);
        let alan = ui.available_rect_before_wrap();
        self.durum_karti(ui, c, alan, false);
    }

    // ---------- Soru ----------

    /// Sonuç kartında "Devam" denirse `Some(true)`.
    fn soru_ekrani(&mut self, ui: &mut Ui, c: &mut Cizim, ses: &Ses, durdu: bool) -> Option<bool> {
        let saat = self.saat;
        let d = self.y.durum().clone();
        let sinir = d.ayar.sure;
        let yanitlandi = self.yanitlandi;
        let q = self.soru.as_mut()?;
        let gecen = q.gecen(saat);
        let acik = gecen >= 0.0 && q.sonuc.is_none() && !yanitlandi;
        let kalan = (q.tur.sure - gecen.max(0.0)).max(0.0);
        let mut cevap = None;

        if acik && !durdu {
            if kalan <= 0.0 {
                cevap = Some(None);
            }
            let sn = kalan.ceil() as i32;
            if q.tur.ben_var && sn != q.son_saniye && (1..=3).contains(&sn) {
                ses.cal(Tur::Tik);
            }
            q.son_saniye = sn;
            if q.tur.ben_var {
                for (i, tus) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4].into_iter().enumerate() {
                    if ui.input(|x| x.key_pressed(tus)) {
                        cevap = Some(Some(q.tur.sira[i]));
                    }
                }
            }
        }

        let mut devam = false;
        // Yatay telefon: soru ve dört seçenek kaydırmadan görünsün
        let alcak = alcak_mi(ui.max_rect().size());
        let zaman = match (acik, q.tur.ben_var) {
            _ if q.sonuc.is_some() => String::new(),
            _ if yanitlandi && q.secilen.is_some() => (if alcak { "Cevabın alındı" } else { "Cevabın alındı · diğerleri bekleniyor" }).into(),
            _ if yanitlandi && q.tur.ben_var => "Süre doldu".into(),
            (false, true) => (if alcak { "Soruyu oku…" } else { "Soruyu oku, süre birazdan başlıyor…" }).into(),
            (false, false) => (if alcak { "İzliyorsun" } else { "Bu soruyu izliyorsun" }).into(),
            (true, true) => format!("{} saniye", kalan.ceil()),
            (true, false) => (if alcak { "Cevaplıyorlar…" } else { "Gruplar cevaplıyor…" }).into(),
        };
        let acil = acik && q.tur.ben_var && kalan <= 3.0;
        let zaman_renk = if acil { renk(0xd9362f) } else { SOLUK };
        // Kaydırma yeri soruya özeldir: yeni soru hep en üstten başlar
        ScrollArea::vertical().id_salt(("soru", q.bas.to_bits())).auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(if alcak { 6 } else { 14 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = if alcak { 4.0 } else { 10.0 };
                let soru = q.tur.soru;
                let zaman_en = if alcak { ui.painter().layout_no_wrap(zaman.clone(), el(18.0), SOLUK).size().x + 8.0 } else { 0.0 };
                let ust = ui.horizontal(|ui| {
                    if let Some((a, b)) = q.tur.karsilasma {
                        rol_koy(ui, c, a, 42.0);
                        ui.label(RichText::new("ile").font(el(16.0)).color(SOLUK));
                        rol_koy(ui, c, b, 42.0);
                    }
                    ui.vertical(|ui| {
                        ui.set_max_width(ui.available_width() - zaman_en);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if !alcak {
                            yazi(ui, d.doldur(&q.tur.ust), el(16.0), SOLUK);
                        }
                        yazi(ui, d.doldur(&q.tur.baslik), el(if alcak { 20.0 } else { 23.0 }), MUREKKEP);
                    });
                }).response.rect;
                if alcak {
                    let sag = pos2(ui.max_rect().right(), ust.center().y);
                    ui.painter().text(sag, Align2::RIGHT_CENTER, &zaman, el(18.0), zaman_renk);
                }
                // Süre çubuğu
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
                ui.painter().rect_filled(r, 6, CIZGI);
                if q.sonuc.is_none() {
                    let oran = kalan / q.tur.sure;
                    let dolu = Rect::from_min_size(r.min, vec2(r.width() * oran, r.height()));
                    ui.painter().rect_filled(dolu, 6, if oran < 0.25 { renk(0xff5d5d) } else { VURGU2 });
                    if !alcak {
                        yazi_orta(ui, zaman.as_str(), el(if acil { 24.0 } else { 18.0 }), zaman_renk);
                    }
                }
                kart(ui, KART, |ui| yazi(ui, soru.soru.as_str(), kalin(if alcak { 17.0 } else { 21.0 }), MUREKKEP));
                ui.scope(|ui| {
                    if gecen < 0.0 {
                        ui.set_opacity(0.35);
                    }
                    let dogru = q.sonuc.as_ref().map(|(s, _)| s.dogru);
                    let siralar: Vec<_> = q.tur.sira.iter().copied().enumerate().collect();
                    izgara(ui, if alcak && ui.available_width() > 390.0 { 2 } else { 1 }, &siralar, |ui, &(i, k)| {
                        let hal = match dogru {
                            Some(x) if k == x => Hal::Dogru,
                            Some(_) if q.secilen == Some(k) => Hal::Yanlis,
                            None if q.secilen == Some(k) => Hal::Secili,
                            _ => Hal::Normal,
                        };
                        let r = secenek(ui, i, &soru.secenekler[k], hal, acik && q.tur.ben_var);
                        if r.clicked() && acik && q.tur.ben_var && !durdu {
                            cevap = Some(Some(k));
                        }
                    });
                });
                if !q.tur.ben_var && q.sonuc.is_none() {
                    yazi_orta(ui, "Bu soruyu cevaplayanlar · sen de cevabı aklından geçir", el(17.0), SOLUK);
                    // Botun cevap anı izleme süresine sığdırılır
                    let bot = |b: &GrupCevabi| b.sure.is_some_and(|s| gecen >= s * (q.tur.sure / sinir).min(1.0));
                    // Katılan cihaz kimin cevapladığını bilmez, yalnızca kimlere sorulduğunu gösterir
                    let mut l: Vec<_> = q.tur.uzaklar.iter().map(|&p| (p, d.kim(p).trim_matches([' ', '(', ')']), if d.misafir { None } else { Some(d.cevapladi[p as usize]) })).collect();
                    l.extend(q.tur.botlar.iter().map(|b| (b.rol, "bilgisayar", Some(bot(b)))));
                    izgara(ui, sutun_sayisi(ui, 130.0).min(l.len().max(1)), &l, |ui, &(p, kim, geldi)| izlenen(ui, c, p, d.grup_adi[p as usize].as_deref().unwrap_or(if kim.is_empty() { "grup" } else { kim }), geldi));
                }
                if let Some((s, t0)) = &q.sonuc {
                    let bas = ui.cursor().top();
                    devam = sonuc_karti(ui, c, s, &d, sinir, saat - t0, yanitlandi);
                    if !q.kaydirildi {
                        let r = Rect::from_x_y_ranges(ui.max_rect().x_range(), bas..=ui.cursor().top());
                        ui.scroll_to_rect(r, Some(Align::Max));
                        q.kaydirildi = saat - t0 > 0.1;
                    }
                    // İlk an: cevap için basılan tuş sonucu da geçmesin
                    if !durdu && !yanitlandi && !d.coklu && s.dugme.is_some() && saat - t0 > 0.3 && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)) {
                        devam = true;
                    }
                }
            });
        });
        if let Some(k) = cevap {
            q.secilen = k;
            self.yanitla(Cevap::Secenek(k.map(|k| (k, gecen))));
            return None;
        }
        Some(devam && !durdu)
    }

    // ---------- Kartlar ----------

    fn kartlar(&mut self, ui: &mut Ui, alan: Rect, c: &mut Cizim) {
        let ctx = &ui.ctx().clone();
        let coklu = self.coklu;
        if coklu && self.bekledigi() == Some(Bekledigi::Soru) && self.acik_adim().is_some_and(|(_, t0)| self.saat - t0 > 0.4) {
            let g = ui.painter().layout_no_wrap("Diğer odalar bekleniyor…".into(), el(20.0), MUREKKEP);
            let r = Rect::from_center_size(alan.center(), g.size() + vec2(36.0, 24.0));
            golgeli(ui.painter(), r, 16, KART, CIZGI, 3.0);
            ui.painter().galley(r.center() - g.size() / 2.0, g, MUREKKEP);
        }
        let mut kart_ac = |ad: &str, ic: &mut dyn FnMut(&mut Ui)| if coklu { ic_pencere(ui, alan, ic) } else { pencere(ctx, ad, ic) };
        let tamam_tusu = |ctx: &Context| !coklu && ctx.input(|i| i.key_pressed(Key::Enter));
        let mut cevap = None;
        let d = self.y.durum().clone();
        match &self.adim {
            Some((Adim::Duyuru { ust, baslik, metin, liste, tamam }, t0)) => kart_ac("duyuru", &mut |ui| {
                yazi_orta(ui, ust.as_str(), el(17.0), VURGU);
                yazi_orta(ui, d.doldur(baslik), el(34.0), MUREKKEP);
                yazi_orta(ui, d.doldur(metin), el(19.0), SOLUK);
                for (r, t) in liste {
                    ui.add_space(-4.0);
                    ui.horizontal(|ui| {
                        rol_koy(ui, c, *r, 34.0);
                        // "Virüs (sen): Beyin": grubun adı kalın
                        let t = d.doldur(t);
                        let (ad, yer) = t.split_at(t.find(':').unwrap_or(0));
                        yazi_kalinli(ui, &[(true, ad.into()), (false, yer.into())], 19.0, MUREKKEP);
                    });
                }
                if self.yanitlandi {
                    yazi_orta(ui, bekleme_yazisi(&d), el(19.0), SOLUK);
                } else if *tamam && (Self::gec_dugmesi(coklu, None, self.saat - t0, ui, c, "Tamam", 21.0, 48.0) || tamam_tusu(ui.ctx())) {
                    cevap = Some(Cevap::Tamam);
                } else if d.misafir && d.oda == OdaTuru::Ogretmen {
                    yazi_orta(ui, "Öğretmen ekranından devam edilecek…", el(17.0), SOLUK);
                }
            }),
            Some((Adim::MutasyonSor { rol, sure }, t0)) if !self.yanitlandi => {
                let m = rol.mutasyon();
                let kalan = sure.map(|s| (s as f64 - (self.saat - t0)).max(0.0).ceil());
                kart_ac("mutasyon-sor", &mut |ui| {
                    yazi_orta(ui, "Mutasyon", el(17.0), VURGU);
                    yazi_orta(ui, format!("{} kullanılsın mı?", m.ad), el(30.0), MUREKKEP);
                    yazi_orta(ui, m.kisa, el(19.0), SOLUK);
                    yazi_orta(ui, "Oyunda yalnızca 1 kez kullanabilirsin.", el(17.0), SOLUK);
                    if let Some(sn) = kalan {
                        yazi_orta(ui, format!("{sn} saniye"), el(18.0), SOLUK);
                    }
                    if Dugme::ana("Evet, kullan").goster(ui, c).clicked() {
                        cevap = Some(Cevap::Evet(true));
                    }
                    if Dugme::ikinci("Hayır").goster(ui, c).clicked() {
                        cevap = Some(Cevap::Evet(false));
                    }
                });
            }
            _ => {}
        }
        if let Some(c) = cevap {
            self.yanitla(c);
        }

        // Mutasyon devreye girince kısa bilgi kartı; dokununca kapanır
        if let Some((rol, ek, t0)) = self.mut_kart.as_ref().filter(|_| !coklu) {
            let m = rol.mutasyon();
            let ekran = ctx.content_rect();
            let en = (ekran.width() - 24.0).min(440.0);
            let gelis = yumusak((self.saat - t0) as f32 / 0.4);
            let r = Area::new(Id::unique("mutkart")).order(Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0., 16.0 - 30.0 * gelis)).show(ctx, |ui| {
                ui.set_opacity(gelis);
                let golge = Shadow { offset: [0, 8], blur: 24, spread: 0, color: MUREKKEP.gamma_multiply(0.27) };
                Frame::new().fill(BEYAZ).corner_radius(20).inner_margin(Margin::symmetric(14, 12)).stroke(Stroke::new(3.0, rol_renk(*rol))).shadow(golge).show(ui, |ui| {
                    ui.set_width(en - 34.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        rol_koy(ui, c, *rol, 48.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            yazi(ui, format!("Mutasyon · {}", rol.ad()), el(15.0), rol_renk(*rol));
                            yazi(ui, if ek.is_empty() { m.ad.to_string() } else { format!("{}: {}", m.ad, d.doldur(ek)) }, el(21.0), MUREKKEP);
                            yazi(ui, m.bio, duz(14.0), SOLUK);
                        });
                    });
                });
            });
            let kapat = r.response.interact(Sense::click()).clicked();
            if kapat || self.saat - t0 > 8.0 {
                self.mut_kart = None;
            }
        }
    }
}

fn bekleme_yazisi(d: &Durum) -> String {
    if d.bekleyen > 0 { format!("Diğerleri bekleniyor… ({})", d.bekleyen) } else { "Diğerleri bekleniyor…".into() }
}

fn yer_siniri(alan: Rect) -> Rangef {
    alan.x_range()
}

fn bezier(a: Nokta, c: Nokta, b: Nokta, t: f32) -> Nokta {
    let f = |a: f32, c: f32, b: f32| (1.0 - t).powi(2) * a + 2.0 * (1.0 - t) * t * c + t * t * b;
    (f(a.0, c.0, b.0), f(a.1, c.1, b.1))
}

/// Parçacık başına sabit "rastgele" sayı (0-1): kareler arasında titremez.
fn sapma(i: usize, tuz: usize) -> f32 {
    ((i * 37 + tuz * 101) as f32 * 12.9898).sin().abs().mul_add(43758.547, 0.0).fract()
}

/// Bölgenin dokusundan `r1`–`r2` yarıçapları arasındaki halkayı çizer.
#[allow(clippy::too_many_arguments)]
fn dalga(p: &Painter, c: &mut Cizim, d: &Donusum, id: Bolge, kat: Kat, merkez: Nokta, r1: f32, r2: f32, renk: Color32) {
    const DILIM: u32 = 48;
    let kutu = c.kutu(id);
    let doku = c.doku(p.ctx(), Resim::Bolge(id, kat), d.k * p.pixels_per_point());
    let mut m = Mesh::with_texture(doku);
    for i in 0..=DILIM {
        let a = i as f32 / DILIM as f32 * TAU;
        for r in [r1.max(0.0), r2] {
            let n = pos2(merkez.0 + r * a.cos(), merkez.1 + r * a.sin());
            m.vertices.push(epaint::Vertex { pos: d.p((n.x, n.y)), uv: ((n - kutu.min) / kutu.size()).to_pos2(), color: renk });
        }
        if i > 0 {
            let k = i * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(m);
}

/// Soru izlenirken cevaplayan grubun kutusu. `geldi`: cevapladı mı (bilinmiyorsa yazılmaz).
fn izlenen(ui: &mut Ui, c: &mut Cizim, p: Rol, kim: &str, geldi: Option<bool>) {
    let cevapladi = geldi == Some(true);
    let mut is = text::LayoutJob { wrap: text::TextWrapping::wrap_at_width(ui.available_width() - 74.0), ..Default::default() };
    let mut ekle = |t: &str, boy: f32, renk| is.append(t, 0.0, TextFormat { line_height: Some((boy * 1.15).round()), ..TextFormat::simple(el(boy), renk) });
    ekle(p.ad(), 18.0, MUREKKEP);
    ekle("\n", 14.0, SOLUK);
    ekle(kim, 14.0, SOLUK);
    if let Some(g) = geldi {
        ekle("\n", 15.0, SOLUK);
        ekle(if g { "Cevapladı" } else { "Düşünüyor…" }, 15.0, if g { renk(0x2f7d4a) } else { SOLUK });
    }
    let g = ui.painter().layout_job(is);
    let boy = g.size().y.max(40.0) + 22.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), boy + 3.0), Sense::hover());
    let k = r.with_max_y(r.bottom() - 3.0);
    let p2 = ui.painter();
    golgeli(p2, k, 16, if cevapladi { renk(0xeef9f0) } else { KART }, CIZGI, 3.0);
    if cevapladi {
        p2.rect_stroke(k, 16, Stroke::new(3.0, DOGRU), StrokeKind::Inside);
    }
    rol_ciz(p2, c, p, pos2(k.left() + 13.0 + 20.0, k.center().y), 40.0);
    p2.galley(pos2(k.left() + 61.0, k.center().y - g.size().y / 2.0), g, MUREKKEP);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Hal {
    Normal,
    /// Seçildi, doğrusu henüz belli değil.
    Secili,
    Dogru,
    Yanlis,
}

/// A, B, C, D harfli cevap düğmesi.
pub fn secenek(ui: &mut Ui, sira: usize, t: &str, hal: Hal, etkin: bool) -> Response {
    let en = ui.available_width();
    let g = ui.painter().layout(t.into(), duz(19.0), MUREKKEP, en - 14.0 - 34.0 - 12.0 - 14.0);
    let h = (g.size().y + 20.0).max(if alcak_mi(ui.ctx().content_rect().size()) { 46.0 } else { 54.0 });
    let (yer, r) = ui.allocate_exact_size(vec2(en, h + 3.0), if etkin { Sense::click() } else { Sense::hover() });
    r.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, etkin, t));
    let k = Rect::from_min_size(yer.min, vec2(en, h));
    let p = ui.painter();
    let (zemin, kenar) = match hal {
        Hal::Dogru => (renk(0xdff3e4), Some(DOGRU)),
        Hal::Yanlis => (renk(0xfbe2df), Some(YANLIS)),
        Hal::Secili => (BEYAZ, Some(VURGU)),
        Hal::Normal if etkin && r.hovered() => (renk(0xfff1e0), None),
        Hal::Normal => (BEYAZ, None),
    };
    golgeli(p, k, 16, zemin, CIZGI, 3.0);
    if let Some(s) = kenar.or(r.has_focus().then_some(VURGU)) {
        p.rect_stroke(k, 16, Stroke::new(3.0, s), StrokeKind::Inside);
    }
    let harf = Rect::from_center_size(pos2(k.left() + 14.0 + 17.0, k.center().y), Vec2::splat(34.0));
    p.rect_filled(harf, 10, kenar.unwrap_or(VURGU));
    p.text(harf.center(), Align2::CENTER_CENTER, ["A", "B", "C", "D"][sira], el(22.0), BEYAZ);
    p.galley(pos2(harf.right() + 12.0, k.center().y - g.size().y / 2.0), g, MUREKKEP);
    if etkin { r.on_hover_cursor(CursorIcon::PointingHand) } else { r }
}

fn sonuc_karti(ui: &mut Ui, c: &mut Cizim, s: &SoruSonucu, d: &Durum, sinir: f32, gecen: f64, yanitlandi: bool) -> bool {
    let t = gecen as f32;
    kart(ui, KART, |ui| {
        ui.horizontal(|ui| {
            if let Some(r) = s.ikon {
                rol_koy(ui, c, r, 52.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                yazi(ui, d.doldur(&s.baslik), el(23.0), MUREKKEP);
                yazi(ui, d.doldur(&s.alt), el(17.0), SOLUK);
            });
        });
        for (i, x) in s.cevaplar.iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
            let p = ui.painter();
            let y = r.top() + 15.0;
            if x.gecerli() {
                p.text(pos2(r.left() + 8.0, y), Align2::CENTER_CENTER, i + 1, el(18.0), SOLUK);
            }
            rol_ciz(p, c, x.rol, pos2(r.left() + 34.0, y), 28.0);
            // Uzun ad ("Savunma Hücreleri (oda kurucusu)") süreye değmesin diye küçülür
            let yer = r.width() - 54.0 - 130.0;
            let mut boy = 18.0;
            let mut ad = p.layout_no_wrap(d.adi(x.rol), el(boy), MUREKKEP);
            while ad.size().x > yer && boy > 11.0 {
                boy -= 1.0;
                ad = p.layout_no_wrap(d.adi(x.rol), el(boy), MUREKKEP);
            }
            p.galley(pos2(r.left() + 54.0, y - ad.size().y / 2.0), ad, MUREKKEP);
            let (hukum, zemin, yazi_r, hr) = match (x.sure, x.dogru) {
                (None, _) => ("Süre doldu", 0xeeeeee, 0x666666, renk(0xc9b8ac)),
                (_, true) => ("Doğru", 0xdff3e4, 0x1f6b3a, DOGRU),
                (_, false) => ("Yanlış", 0xfbe2df, 0x8f2a26, YANLIS),
            };
            let g = p.layout_no_wrap(hukum.into(), el(15.0), renk(yazi_r));
            let hap = Rect::from_min_max(pos2(r.right() - g.size().x - 16.0, y - 12.0), pos2(r.right(), y + 12.0));
            p.rect_filled(hap, 12, renk(zemin));
            p.galley(pos2(hap.left() + 8.0, y - g.size().y / 2.0), g, BEYAZ);
            if let Some(sn) = x.sure {
                p.text(pos2(hap.left() - 8.0, y), Align2::RIGHT_CENTER, format!("{sn:.1} sn"), el(18.0), MUREKKEP);
            }
            let cubuk = Rect::from_min_max(pos2(r.left() + 54.0, r.bottom() - 6.0), r.max);
            p.rect_filled(cubuk, 3, CIZGI);
            let oran = x.sure.map_or(1.0, |s| (s / sinir).min(1.0)) * yumusak((t - i as f32 * 0.12) / 0.6);
            p.rect_filled(Rect::from_min_size(cubuk.min, vec2(cubuk.width() * oran, 6.0)), 3, hr);
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
        ui.painter().extend(Shape::dashed_line(&[r.left_center(), r.right_center()], Stroke::new(2.0, CIZGI), 6.0, 4.0));
        let mut is = text::LayoutJob::default();
        let satir = |f| TextFormat { line_height: Some(23.0), ..TextFormat::simple(f, MUREKKEP) };
        is.append("Doğru cevap:", 0.0, satir(kalin(16.0)));
        is.append(&format!(" {}. {}", s.dogru_metin, s.aciklama), 0.0, satir(duz(16.0)));
        ui.add(Label::new(is).wrap());
        if !s.kaynak.is_empty() {
            yazi(ui, format!("Kaynak: {}", s.kaynak), duz(15.0), SOLUK);
        }
        match s.dugme {
            // Süre doldu; odayı kuran cihazın haritayı açması bekleniyor
            Some(_) if s.oto.is_some_and(|sn| gecen >= sn) => yazi_orta(ui, "Devam ediliyor…", el(18.0), SOLUK).clicked(),
            _ if yanitlandi => {
                let t = s.oto.map_or_else(|| bekleme_yazisi(d), |sn| format!("Diğerleri bekleniyor… ({} sn)", (sn - gecen).ceil()));
                yazi_orta(ui, t, el(18.0), SOLUK).clicked()
            }
            Some(t) => Masa::gec_dugmesi(d.coklu, s.oto, gecen, ui, c, t, 21.0, 48.0),
            None => yazi_orta(ui, "Öğretmen ekranında “Haritada gör” denince harita açılacak.", el(17.0), SOLUK).clicked(),
        }
    })
}
