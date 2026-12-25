//! Renkler, yazı tipleri ve oyunun kendi düğme/kart biçimleri.

use crate::beden::Rol;
use crate::cizim::{Cizim, Resim};
use crate::telefon;
use eframe::egui::*;
use std::sync::Arc;

pub const ZEMIN: Color32 = Color32::from_rgb(0xff, 0xf4, 0xe6);
pub const ZEMIN2: Color32 = Color32::from_rgb(0xff, 0xe4, 0xc7);
pub const KART: Color32 = Color32::from_rgb(0xff, 0xfd, 0xf9);
pub const MUREKKEP: Color32 = Color32::from_rgb(0x4a, 0x2c, 0x1f);
pub const SOLUK: Color32 = Color32::from_rgb(0x8a, 0x5a, 0x44);
pub const VURGU: Color32 = Color32::from_rgb(0xff, 0x7a, 0x45);
pub const VURGU_GOLGE: Color32 = Color32::from_rgb(0xd9, 0x5a, 0x28);
pub const VURGU2: Color32 = Color32::from_rgb(0xff, 0xb3, 0x47);
pub const CIZGI: Color32 = Color32::from_rgb(0xf1, 0xd3, 0xb5);
pub const DOGRU: Color32 = Color32::from_rgb(0x3a, 0x9d, 0x5d);
pub const YANLIS: Color32 = Color32::from_rgb(0xd9, 0x53, 0x4f);
pub const BEYAZ: Color32 = Color32::WHITE;

/// Geniş yerleşim (yan yana iki sütun): bilgisayar, tablet, yatay tutulan telefon.
pub fn genis_mi(alan: Vec2) -> bool {
    alan.x >= 900.0 || alan.x >= 560.0 && alan.x > alan.y * 1.15
}
/// Yatay telefon gibi alçak ekran: boş yer bırakılmaz.
pub fn alcak_mi(alan: Vec2) -> bool {
    alan.y < 520.0
}

pub fn renk(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}
pub fn rol_renk(r: Rol) -> Color32 {
    renk(r.renk().0)
}

/// El yazısı görünümlü yazı tipi (başlıklar, düğmeler).
pub fn el(boy: f32) -> FontId {
    FontId::new(boy, FontFamily::Name("el".into()))
}
/// Düz yazı tipi (sorular, açıklamalar).
pub fn duz(boy: f32) -> FontId {
    FontId::proportional(boy)
}
pub fn kalin(boy: f32) -> FontId {
    FontId::new(boy, FontFamily::Name("kalin".into()))
}

pub fn bicim_kur(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let mut yedek = f.families[&FontFamily::Proportional].clone();
    yedek.extend(f.families[&FontFamily::Monospace].iter().cloned());
    for (ad, aile, veri) in [
        ("PatrickHand", FontFamily::Name("el".into()), &include_bytes!("../varlik/PatrickHand.ttf")[..]),
        ("LiberationSans", FontFamily::Proportional, &include_bytes!("../varlik/LiberationSans-Regular.ttf")[..]),
        ("LiberationSansBold", FontFamily::Name("kalin".into()), &include_bytes!("../varlik/LiberationSans-Bold.ttf")[..]),
    ] {
        f.font_data.insert(ad.into(), Arc::new(FontData::from_static(veri)));
        // Yazı tipinde olmayan işaretler (₂, ⁺) egui'nin hazır yazı tiplerinden gelir
        let mut l = vec![ad.to_string()];
        l.extend(yedek.iter().cloned());
        f.families.insert(aile, l);
    }
    ctx.set_fonts(f);
    ctx.set_theme(Theme::Light);
    ctx.all_styles_mut(|s| {
        s.visuals.override_text_color = Some(MUREKKEP);
        s.visuals.panel_fill = ZEMIN;
        s.visuals.selection.bg_fill = VURGU;
        s.visuals.slider_trailing_fill = true;
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.interaction.selectable_labels = false;
    });
}

pub fn yazi(ui: &mut Ui, t: impl Into<String>, f: FontId, renk: Color32) -> Response {
    ui.add(Label::new(RichText::new(t).font(f).color(renk)).wrap())
}
pub fn yazi_orta(ui: &mut Ui, t: impl Into<String>, f: FontId, renk: Color32) -> Response {
    ui.vertical_centered(|ui| yazi(ui, t, f, renk)).inner
}

/// Panoya kopyalar.
pub fn kopyala(ctx: &Context, t: String) {
    if cfg!(target_os = "android") { telefon::kopyala(&t) } else { ctx.copy_text(t) }
}

/// Ekranda `r` alanına bir çizim koyar; çözünürlük ekranın piksel yoğunluğuna göre seçilir.
pub fn baglanti_ac(ctx: &Context, adres: &str) {
    if cfg!(target_os = "android") { telefon::baglanti_ac(adres) } else { ctx.open_url(OpenUrl::new_tab(adres)) }
}

pub fn resim(p: &Painter, c: &mut Cizim, hangi: Resim, r: Rect, birim: f32, tint: Color32) {
    if p.clip_rect().intersects(r) {
        let olcek = r.width() / birim * p.pixels_per_point();
        let d = c.doku(p.ctx(), hangi, olcek);
        p.image(d, r, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), tint);
    }
}
pub fn rol_ciz(p: &Painter, c: &mut Cizim, rol: Rol, orta: Pos2, boy: f32) {
    resim(p, c, Resim::Rol(rol), Rect::from_center_size(orta, Vec2::splat(boy)), 66.0, BEYAZ);
}
pub fn rol_koy(ui: &mut Ui, c: &mut Cizim, rol: Rol, boy: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(boy), Sense::hover());
    rol_ciz(ui.painter(), c, rol, r.center(), boy);
}

pub fn golgeli(p: &Painter, r: Rect, yaricap: u8, zemin: Color32, golge: Color32, kalinlik: f32) {
    p.rect_filled(r.translate(vec2(0., kalinlik)), yaricap, golge);
    p.rect_filled(r, yaricap, zemin);
}

/// Tam genişlikte kart.
pub fn kart<R>(ui: &mut Ui, zemin: Color32, ic: impl FnOnce(&mut Ui) -> R) -> R {
    let yer = ui.painter().add(Shape::Noop);
    let r = Frame::new().inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ic(ui)
    });
    let k = r.response.rect;
    ui.painter().set(yer, Shape::Vec(vec![
        epaint::RectShape::filled(k.translate(vec2(0., 3.)), 18, CIZGI).into(),
        epaint::RectShape::filled(k, 18, zemin).into(),
    ]));
    ui.add_space(3.0);
    r.inner
}

/// Ekranı ortalanmış, kaydırılabilir bir sütun olarak çizer.
pub fn sutun<R>(ui: &mut Ui, ad: &str, en: f32, ic: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::vertical().id_salt(ad).auto_shrink(false).show(ui, |ui| {
        let tum = ui.available_rect_before_wrap();
        let g = (tum.width() - 32.0).min(en);
        let r = Rect::from_min_size(pos2(tum.center().x - g / 2.0, tum.top() + 14.0), vec2(g, tum.height()));
        let ic = ui.scope_builder(UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)), ic).inner;
        ui.add_space(20.0);
        ic
    }).inner
}

pub struct Dugme<'a> {
    yazi: &'a str,
    alt: &'a str,
    zemin: Color32,
    golge: Color32,
    renk: Color32,
    alt_renk: Color32,
    boy: f32,
    en_az: f32,
    simge: Option<(&'static str, Color32, u32)>,
    dikey: bool,
    sola: bool,
}

impl<'a> Dugme<'a> {
    pub fn ana(yazi: &'a str) -> Self {
        Dugme { yazi, alt: "", zemin: VURGU, golge: VURGU_GOLGE, renk: BEYAZ, alt_renk: BEYAZ, boy: 22.0, en_az: 54.0, simge: None, dikey: false, sola: false }
    }
    pub fn ikinci(yazi: &'a str) -> Self {
        Dugme { zemin: BEYAZ, golge: CIZGI, renk: MUREKKEP, alt_renk: SOLUK, boy: 20.0, en_az: 48.0, ..Self::ana(yazi) }
    }
    /// Seçenek düğmesi: seçiliyse vurgulu.
    pub fn secenek(yazi: &'a str, secili: bool) -> Self {
        let d = if secili { Self::ana(yazi) } else { Self::ikinci(yazi) };
        Dugme { boy: 19.0, en_az: 46.0, ..d }
    }
    pub fn alt(mut self, t: &'a str) -> Self {
        self.alt = t;
        self
    }
    pub fn renkler(mut self, zemin: u32, golge: u32) -> Self {
        (self.zemin, self.golge) = (renk(zemin), renk(golge));
        self
    }
    pub fn boy(mut self, boy: f32, en_az: f32) -> Self {
        (self.boy, self.en_az) = (boy, en_az);
        self
    }
    /// Solda (ya da `dikey` ise üstte) renkli kutuda simge.
    pub fn simge(mut self, svg: &'static str, kutu: u32, cizgi: u32) -> Self {
        self.simge = Some((svg, renk(kutu), cizgi));
        self.sola = true;
        self
    }
    pub fn dikey(mut self) -> Self {
        self.dikey = true;
        self
    }

    pub fn goster(self, ui: &mut Ui, c: &mut Cizim) -> Response {
        const PAY: f32 = 12.0;
        let en = ui.available_width();
        let kutu = if self.simge.is_some() { (self.boy * 2.0).clamp(34.0, 58.0) } else { 0.0 };
        let yan = if self.simge.is_some() && !self.dikey { kutu + 12.0 } else { 0.0 };
        let hiza = if self.sola { Align::Min } else { Align::Center };
        let mut is = text::LayoutJob { halign: hiza, wrap: text::TextWrapping::wrap_at_width((en - 2.0 * PAY - yan).max(20.0)), ..Default::default() };
        is.append(self.yazi, 0.0, TextFormat::simple(el(self.boy), self.renk));
        if !self.alt.is_empty() {
            is.append("\n", 0.0, TextFormat::simple(el(self.boy * 0.76), self.alt_renk));
            is.append(self.alt, 0.0, TextFormat::simple(el(self.boy * 0.76), self.alt_renk));
        }
        let g = ui.painter().layout_job(is);
        let ust = if self.dikey && kutu > 0.0 { kutu + 8.0 } else { 0.0 };
        let h = (g.size().y + ust).max(if self.dikey { 0.0 } else { kutu }) + 2.0 * 8.0;
        let h = h.max(self.en_az);
        let (yer, r) = ui.allocate_exact_size(vec2(en, h + 4.0), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, ui.is_enabled(), self.yazi));
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        let basili = r.is_pointer_button_down_on();
        let k = Rect::from_min_size(yer.min + vec2(0., if basili { 2. } else { 0. }), vec2(en, h));
        let p = ui.painter();
        let zemin = if r.hovered() { self.zemin.lerp_to_gamma(BEYAZ, 0.12) } else { self.zemin };
        golgeli(p, k, 16, zemin, self.golge, if basili { 2.0 } else { 4.0 });
        if r.has_focus() {
            p.rect_stroke(k.expand(2.0), 18, Stroke::new(2.5, MUREKKEP), StrokeKind::Outside);
        }
        if let Some((svg, kutu_renk, cizgi)) = self.simge {
            let y = if self.dikey { k.top() + 10.0 } else { k.center().y - kutu / 2.0 };
            let b = Rect::from_min_size(pos2(k.left() + PAY, y), Vec2::splat(kutu));
            p.rect_filled(b, 14, kutu_renk);
            resim(p, c, Resim::Simge(svg, cizgi), b.shrink(kutu * 0.2), 24.0, BEYAZ);
        }
        let y = if self.dikey { k.top() + ust + 6.0 } else { k.center().y - g.size().y / 2.0 };
        let x = if self.sola { k.left() + PAY + yan } else { k.center().x };
        p.galley(pos2(x, y), g, self.renk);
        r
    }
}

/// Eşit genişlikte seçenek satırları.
pub fn izgara<T>(ui: &mut Ui, sutun: usize, l: &[T], mut ciz: impl FnMut(&mut Ui, &T)) {
    for satir in l.chunks(sutun) {
        ui.columns(sutun, |s| {
            for (ui, x) in s.iter_mut().zip(satir) {
                ciz(ui, x);
            }
        });
    }
}

/// Ortada beyaz kart; arkası kararır.
pub fn pencere<R>(ctx: &Context, ad: &str, ic: impl FnOnce(&mut Ui) -> R) -> R {
    let ekran = ctx.content_rect();
    let alcak = alcak_mi(ekran.size());
    let en = (ekran.width() - 40.0).min(if alcak { 560.0 } else { 400.0 });
    let pay = if alcak { 14 } else { 20 };
    let perde = Color32::from_rgba_unmultiplied(0x4a, 0x2c, 0x1f, 90);
    Modal::new(Id::unique(ad))
        .backdrop_color(perde)
        .frame(Frame::new().fill(KART).corner_radius(22).inner_margin(pay).shadow(Shadow { offset: [0, 6], blur: 0, spread: 0, color: CIZGI }))
        .show(ctx, |ui| {
            // egui yalnızca örtülmeyen alanı karartır; çentik ve sistem çubuklarının altı ayrıca boyanır
            let tam = ctx.viewport_rect();
            let mut p = ui.painter().clone();
            p.set_clip_rect(tam);
            for r in [
                tam.with_max_y(ekran.top()),
                tam.with_min_y(ekran.bottom()),
                Rect::from_x_y_ranges(tam.left()..=ekran.left(), ekran.y_range()),
                Rect::from_x_y_ranges(ekran.right()..=tam.right(), ekran.y_range()),
            ] {
                if r.is_positive() {
                    p.rect_filled(r, 0, perde);
                }
            }
            ui.set_width(en - 2.0 * pay as f32);
            if alcak {
                ui.spacing_mut().item_spacing.y = 4.0;
            }
            // egui kartın bir önceki boyunu hatırlar; en az boy verilmezse uzayan içerik kesik kalır
            let boy = ekran.height() - 2.0 * pay as f32 - 20.0;
            ScrollArea::vertical().max_height(boy).min_scrolled_height(boy).show(ui, ic).inner
        })
        .inner
}

/// Ekranın yalnızca bir parçasında (çoklu odadaki küçük oyun) `pencere` yerine: `alan`ın ortasında kart.
pub fn ic_pencere<R>(ui: &mut Ui, alan: Rect, ic: impl FnOnce(&mut Ui) -> R) -> R {
    let kimlik = ui.scope_id().with("ic-pencere");
    let boy: f32 = ui.data(|d| d.get_temp(kimlik)).unwrap_or(300.0);
    ui.painter().rect_filled(alan, 0, Color32::from_rgba_unmultiplied(0x4a, 0x2c, 0x1f, 90));
    let r = Rect::from_center_size(alan.center(), vec2((alan.width() - 40.0).min(400.0), boy));
    let kart_ui = &mut ui.new_child(UiBuilder::new().id_salt("ic-pencere").max_rect(r));
    let c = Frame::new().fill(KART).corner_radius(22).inner_margin(20).shadow(Shadow { offset: [0, 6], blur: 0, spread: 0, color: CIZGI }).show(kart_ui, ic);
    ui.data_mut(|d| d.insert_temp(kimlik, c.response.rect.height()));
    c.inner
}

pub fn yumusak(p: f32) -> f32 {
    1.0 - (1.0 - p.clamp(0.0, 1.0)).powi(3)
}

pub mod simge {
    pub const KISI: &str = r#"<circle cx="12" cy="8" r="4"/><path d="M4 20c1-4.5 4-6.5 8-6.5s7 2 8 6.5"/>"#;
    pub const EKRAN: &str = r#"<rect x="3" y="4" width="18" height="12.5" rx="2.5"/><path d="M8.5 20.5h7M12 16.5v4"/>"#;
    pub const SIMSEK: &str = r#"<path d="M13 2.5L5 13.5h6l-1 8 8-11h-6z"/>"#;
    pub const SORU: &str = r#"<path d="M8.5 9a3.5 3.5 0 1 1 5.2 3c-1.2.7-1.7 1.3-1.7 2.7M12 18.6v.1"/>"#;
    pub const EV: &str = r#"<path d="M4 11l8-7 8 7M6 9.5V20h4.5v-5.5h3V20H18V9.5"/>"#;
    pub const SES: &str = r#"<path d="M4 9h4l5-4v14l-5-4H4z" fill="currentColor"/><path d="M16 9a4 4 0 0 1 0 6M18.5 6.5a7.5 7.5 0 0 1 0 11"/>"#;
    pub const SESSIZ: &str = r#"<path d="M4 9h4l5-4v14l-5-4H4z" fill="currentColor"/><path d="M17 9l5 6M22 9l-5 6"/>"#;
    pub const DNA: &str = r#"<path d="M7 3c0 6 10 6 10 12 0 3-2 5-2 6M17 3c0 6-10 6-10 12 0 3 2 5 2 6M8 7h8M8 17h8M9.5 12h5" stroke-width="1.8"/>"#;
    pub const GERI: &str = r#"<path d="M15 5l-7 7 7 7"/>"#;
    pub const TELEFON: &str = r#"<rect x="6" y="2.5" width="12" height="19" rx="3"/><path d="M9.5 8h5M9.5 12h5M11 18h2"/>"#;
    pub const ARKADAS: &str = r#"<circle cx="8.5" cy="8.5" r="3.5"/><path d="M2 20c.6-4 3-6 6.5-6s5.9 2 6.5 6M15.5 5.3a3.5 3.5 0 0 1 0 6.4M18 14.6c2.2.8 3.6 2.6 4 5.4"/>"#;
    pub const DURAK: &str = r#"<path d="M8 5v14M16 5v14"/>"#;
    pub const KEMIK: &str = r##"<path d="M7.5 4.5a2.2 2.2 0 0 0-3 3 2.2 2.2 0 0 0 2 3.2l6.8 6.8a2.2 2.2 0 0 0 3.2 2 2.2 2.2 0 0 0 3-3 2.2 2.2 0 0 0-2-3.2l-6.8-6.8a2.2 2.2 0 0 0-3.2-2z" fill="#f3ead6" stroke-width="1.4"/>"##;
    pub const DAMAR: &str = r##"<path d="M8 3c0 6-3 8-3 13M12 3v18M16 3c0 6 3 8 3 13" stroke="#dd3333"/>"##;
    pub const SOLA_CEVIR: &str = r#"<path d="M4 11.5a8 8 0 1 1 2.3 6.1M3.5 5.5v6h6"/>"#;
    pub const YENILE: &str = r#"<path d="M20 11.5a8 8 0 1 0-2.3 6.1M20.5 5.5v6h-6"/>"#;
    pub const ASAGI: &str = r#"<path d="M5 9l7 7 7-7"/>"#;
    pub const YUKARI: &str = r#"<path d="M5 16l7-7 7 7"/>"#;
}

/// Küçük, hap biçimli düğme (üst çubuk, geri).
pub fn hap(ui: &mut Ui, c: &mut Cizim, svg: &'static str, t: &str) -> Response {
    let g = ui.painter().layout_no_wrap(t.into(), el(18.0), MUREKKEP);
    let bosluk = if t.is_empty() { 0.0 } else { 6.0 };
    let (yer, r) = ui.allocate_exact_size(vec2(g.size().x + 20.0 + bosluk + 26.0, 42.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, ui.is_enabled(), t));
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    let k = yer.shrink2(vec2(0., 2.));
    golgeli(p, k, 19, if r.hovered() { ZEMIN } else { BEYAZ }, CIZGI, 2.0);
    if r.has_focus() {
        p.rect_stroke(k.expand(1.0), 20, Stroke::new(2.0, VURGU), StrokeKind::Outside);
    }
    let i = Rect::from_center_size(pos2(k.left() + 23.0, k.center().y), Vec2::splat(22.0));
    resim(p, c, Resim::Simge(svg, 0x4a2c1f), i, 24.0, BEYAZ);
    p.galley(pos2(i.right() + bosluk, k.center().y - g.size().y / 2.0), g, MUREKKEP);
    r
}

/// Satır içindeki küçük düğme (sil, düzenle).
pub fn kucuk_dugme(ui: &mut Ui, t: &str) -> Response {
    let g = ui.painter().layout_no_wrap(t.into(), el(17.0), MUREKKEP);
    let (yer, r) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 40.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, ui.is_enabled(), t));
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    let k = yer.with_max_y(yer.bottom() - 3.0);
    golgeli(ui.painter(), k, 12, if r.hovered() { ZEMIN } else { BEYAZ }, CIZGI, 3.0);
    if r.has_focus() {
        ui.painter().rect_stroke(k.expand(1.0), 13, Stroke::new(2.0, VURGU), StrokeKind::Outside);
    }
    ui.painter().galley(k.center() - g.size() / 2.0, g, MUREKKEP);
    r
}

/// Açma/kapama satırı.
pub fn anahtar(ui: &mut Ui, t: &str, acik: &mut bool) -> bool {
    let (yer, r) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(accesskit::Role::Switch, true, *acik, t));
    if r.clicked() {
        *acik = !*acik;
    }
    let p = ui.painter();
    p.text(yer.left_center(), Align2::LEFT_CENTER, t, el(20.0), MUREKKEP);
    let k = Rect::from_center_size(yer.right_center() - vec2(24.0, 0.0), vec2(46.0, 26.0));
    p.rect_filled(k, 13, if *acik { renk(0x3fa34d) } else { renk(0xd9cfc4) });
    let x = if *acik { k.right() - 13.0 } else { k.left() + 13.0 };
    p.circle_filled(pos2(x, k.center().y), 10.0, BEYAZ);
    if r.has_focus() {
        p.rect_stroke(k.expand(2.0), 15, Stroke::new(2.0, VURGU), StrokeKind::Outside);
    }
    r.clicked()
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn sorulardaki_her_isaret_yazilabilir() {
        let ctx = Context::default();
        bicim_kur(&ctx);
        ctx.begin_pass(RawInput::default());
        let metin: String = crate::sorular::havuz()
            .iter()
            .flat_map(|q| [&q.soru, &q.aciklama, &q.konu, &q.kaynak].into_iter().chain(&q.secenekler))
            .fold("₂⁺·".to_string(), |a, x| a + x);
        let harfler: std::collections::BTreeSet<char> = metin.chars().filter(|c| !c.is_control()).collect();
        for yazi in [el(16.0), duz(16.0), kalin(16.0)] {
            let eksik: Vec<char> = harfler.iter().copied().filter(|&c| !ctx.fonts_mut(|f| f.has_glyph(&yazi, c))).collect();
            assert!(eksik.is_empty(), "{yazi:?}: {eksik:?}");
        }
        ctx.end_pass().drop_without_applying_deltas();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum YaziTuru {
    Satir,
    /// Yalnızca rakam.
    Sayi,
    Adres,
    /// Birkaç satır.
    Uzun,
    /// Yazılanı göstermez.
    Gizli,
}

/// Yazı girme kutusu. Telefonda dokununca Android'in kendi yazma penceresi açılır:
/// NativeActivity'de ekran klavyesi Türkçe harfleri oyuna ulaştıramaz.
pub struct YaziKutusu<'a> {
    pub ad: &'a str,
    pub ipucu: &'a str,
    pub tur: YaziTuru,
    pub en_cok: usize,
    pub boy: f32,
}

impl YaziKutusu<'_> {
    pub fn goster(self, ui: &mut Ui, metin: &mut String) -> Response {
        let kimlik = ui.scope_id().with(self.ad);
        if let Some(t) = telefon::yazi_al(kimlik.value() as i32) {
            *metin = t;
        }
        let hiza = if self.tur == YaziTuru::Sayi { Align::Center } else { Align::Min };
        let yer = ui.painter().add(Shape::Noop);
        let r = if cfg!(target_os = "android") {
            let ic = ui.available_width() - 24.0;
            let (t, renk) = if metin.is_empty() { (self.ipucu, SOLUK.gamma_multiply(0.6)) } else { (metin.as_str(), MUREKKEP) };
            let t = if self.tur == YaziTuru::Gizli && !metin.is_empty() { "•".repeat(t.chars().count().min(24)) } else { t.into() };
            let mut is = text::LayoutJob::simple(t, el(self.boy), renk, ic);
            is.halign = hiza;
            let g = ui.painter().layout_job(is);
            let (r, cevap) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 20.0), Sense::click());
            let x = if hiza == Align::Center { r.center().x } else { r.left() + 12.0 };
            ui.painter().galley(pos2(x, r.top() + 10.0), g, renk);
            if cevap.clicked() {
                telefon::yazi_iste(kimlik.value() as i32, self.ad, metin, self.tur, self.en_cok);
            }
            cevap
        } else {
            let kutu = if self.tur == YaziTuru::Uzun { TextEdit::multiline(metin).desired_rows(2) } else { TextEdit::singleline(metin) };
            kutu.password(self.tur == YaziTuru::Gizli)
                .id(kimlik)
                .font(el(self.boy))
                .hint_text(RichText::new(self.ipucu).font(el(self.boy)).color(SOLUK.gamma_multiply(0.6)))
                .char_limit(self.en_cok)
                .align(Align2([hiza, Align::Center]))
                .desired_width(f32::INFINITY)
                .frame(Frame::new().inner_margin(Margin::symmetric(12, 10)))
                .show(ui)
                .response
                .response
        };
        if self.tur == YaziTuru::Sayi {
            metin.retain(|c| c.is_ascii_digit());
        }
        r.widget_info(|| WidgetInfo::labeled(accesskit::Role::TextInput, true, self.ad));
        let kenar = Stroke::new(3.0, if r.has_focus() { VURGU } else { CIZGI });
        ui.painter().set(yer, epaint::RectShape::new(r.rect, 16, BEYAZ, kenar, StrokeKind::Inside));
        r
    }
}
