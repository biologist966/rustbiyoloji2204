//! Ana ekran.

use crate::arac::*;
use crate::beden::Rol;
use crate::cizim::Resim;
use crate::guncel::{BILDIR, GIZLILIK, MAGAZA, SURUM};
use crate::lobi::Cevrimici;
use crate::uygulama::{Ekran, Kart, Uygulama};
use eframe::egui::*;

impl Uygulama {
    pub fn ana(&mut self, ui: &mut Ui) {
        let ekran = ui.ctx().content_rect().size();
        let genis = genis_mi(ekran);
        ScrollArea::vertical().id_salt("ana").auto_shrink(false).show(ui, |ui| {
            let tum = ui.available_rect_before_wrap();
            self.zemin(ui, tum);
            if !genis {
                let en = tum.width().min(480.0);
                let yer = Rect::from_min_size(pos2(tum.center().x - en / 2.0, tum.top()), vec2(en, tum.height()));
                ui.scope_builder(UiBuilder::new().max_rect(yer), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    self.vitrin(ui, false, 236.0);
                    ui.add_space(18.0);
                    let en = (en - 40.0).min(400.0);
                    let yer = ui.available_rect_before_wrap();
                    let yer = Rect::from_min_size(pos2(yer.center().x - en / 2.0, yer.top()), vec2(en, yer.height()));
                    ui.scope_builder(UiBuilder::new().max_rect(yer), |ui| self.ana_dugmeler(ui));
                });
            } else {
                const ARA: f32 = 36.0;
                let en = (tum.width() - 40.0).min(960.0);
                let sutun = (en - ARA) / 2.0;
                let sol = tum.center().x - en / 2.0;
                let ust = if alcak_mi(ekran) { 60.0 } else { 72.0 };
                // İki sütun da dikeyde ortalanır; boyları bir önceki kareden bilinir
                let kimlik = ui.scope_id().with("ana-boylar");
                let boylar: [f32; 2] = ui.data(|d| d.get_temp(kimlik)).unwrap_or([460.0, 460.0]);
                let alan = (tum.height() - ust - 24.0).max(boylar[0]).max(boylar[1]);
                let mut yeni = [0.0; 2];
                for (i, y) in yeni.iter_mut().enumerate() {
                    let bas = pos2(sol + i as f32 * (sutun + ARA), tum.top() + ust + if alcak_mi(ekran) { 0.0 } else { (alan - boylar[i]) / 2.0 });
                    *y = ui.scope_builder(UiBuilder::new().id_salt(i).max_rect(Rect::from_min_size(bas, vec2(sutun, boylar[i]))), |ui| {
                        if i == 0 { self.vitrin(ui, true, if alcak_mi(ekran) { (tum.height() - 190.0).max(130.0) } else { 300.0 }) } else { self.ana_dugmeler(ui) }
                        ui.min_rect().height()
                    }).inner;
                }
                if yeni != boylar {
                    ui.data_mut(|d| d.insert_temp(kimlik, yeni));
                    ui.ctx().request_repaint();
                }
            }
            ui.add_space(24.0);
        });
    }

    /// Arkadaki soluk hücreler; sayfayla birlikte kayar.
    fn zemin(&mut self, ui: &Ui, tum: Rect) {
        const BOY: f32 = 260.0;
        let ekran = ui.clip_rect();
        let (n, m) = ((ekran.width() / BOY).ceil() as i32, (ekran.height() / BOY).ceil() as i32 + 1);
        let ilk = ((ekran.top() - tum.top()) / BOY).floor() as i32;
        for y in ilk..=ilk + m {
            for x in 0..n {
                let r = Rect::from_min_size(tum.min + vec2(x as f32, y as f32) * BOY, Vec2::splat(BOY));
                resim(ui.painter(), &mut self.cizim, Resim::AnaZemin, r, BOY, BEYAZ);
            }
        }
    }

    /// Adın, açıklamanın ve vücudun durduğu turuncu bölüm. `sahne`: vücudun göründüğü yükseklik.
    fn vitrin(&mut self, ui: &mut Ui, genis: bool, sahne: f32) {
        let en = ui.available_width();
        let p = ui.painter().clone();
        let yaz = |t: &str, boy: f32, satir: f32, renk, sinir: f32| {
            let mut is = text::LayoutJob { halign: Align::Center, wrap: text::TextWrapping::wrap_at_width(sinir), ..Default::default() };
            is.append(t, 0.0, TextFormat { line_height: Some(boy * satir), ..TextFormat::simple(el(boy), renk) });
            p.layout_job(is)
        };
        const AD: &str = "Cebimdeki Biyoloji";
        // Yatay telefonda ad tek satıra sığsın, vücut da görünsün
        let alcak = alcak_mi(ui.ctx().content_rect().size());
        let punto = if alcak { 34.0 } else { 54.0 };
        let ad = yaz(AD, punto, 1.1, BEYAZ, en - 20.0);
        let ad_golge = yaz(AD, punto, 1.1, renk(0xa83c12), en - 20.0);
        let alt = yaz("Gruplar aynı vücutta yarışıyor. Soruya en hızlı doğru cevabı veren kazanır.", if alcak { 16.0 } else { 19.0 }, 1.3, BEYAZ, if alcak { en - 40.0 } else { 200.0 });
        let ust = if alcak { 14.0 } else if genis { 34.0 } else { 66.0 };
        let sahne_ust = ust + ad.size().y + 6.0 + alt.size().y + 10.0;
        let (r, _) = ui.allocate_exact_size(vec2(en, sahne_ust + sahne + 5.0), Sense::hover());
        let r = r.with_max_y(r.bottom() - 5.0);
        let kose = if genis { CornerRadius::same(34) } else { CornerRadius { nw: 0, ne: 0, sw: 34, se: 34 } };
        p.rect_filled(r.translate(vec2(0., 5.)), kose, renk(0xc04a1c));
        p.rect_filled(r, kose, renk(0xe85f2c));
        // Hücreler alanı kaplayacak kadar büyütülür, taşanı kesilir
        let olcek = (r.width() / 400.0).max(r.height() / 480.0);
        if let Some(doku) = self.cizim.doku_arkada(ui.ctx(), Resim::VitrinZemin, olcek * ui.pixels_per_point()) {
            let pay = (vec2(1.0, 1.0) - r.size() / (vec2(400.0, 480.0) * olcek)) / 2.0;
            p.add(epaint::RectShape::filled(r, kose, BEYAZ).with_texture(doku, Rect::from_min_max(pay.to_pos2(), pos2(1.0 - pay.x, 1.0 - pay.y))));
        }
        let x = r.center().x;
        p.galley(pos2(x, r.top() + ust + 3.0), ad_golge, BEYAZ);
        let alt_y = r.top() + ust + ad.size().y + 6.0;
        p.galley(pos2(x, r.top() + ust), ad, BEYAZ);
        p.galley(pos2(x, alt_y), alt, BEYAZ);

        let sahne_y = r.top() + sahne_ust;
        let govde_en = if genis { 310.0 } else { 250.0 };
        let govde_boy = govde_en * 330.0 / 260.0;
        let oran = (sahne / govde_boy).min(1.0);
        if let Some(doku) = self.cizim.doku_arkada(ui.ctx(), Resim::Vitrin, govde_en / 260.0 * ui.pixels_per_point()) {
            p.image(doku, Rect::from_min_size(pos2(x - govde_en / 2.0, sahne_y), vec2(govde_en, govde_boy * oran)), Rect::from_min_max(pos2(0., 0.), pos2(1., oran)), BEYAZ);
        }
        let g = (en - 32.0).min(360.0);
        let t = ui.input(|i| i.time) as f32;
        let yc = if sahne < 200.0 { 26.0 } else { 37.0 };
        let kesik = p.with_clip_rect(r.intersect(p.clip_rect()));
        for (i, (yan, y, gecikme)) in [(0.02 * g, 14.0f32, 0.0), (0.02 * g, 14.0, 0.6), (0.0, 138.0, 0.9), (0.0, 138.0, 0.3)].into_iter().enumerate() {
            let y = if y > 100.0 { y.min(sahne - 2.0 * yc - 8.0) } else { y };
            let mx = if i % 2 == 0 { x - g / 2.0 + yan + yc } else { x + g / 2.0 - yan - yc };
            let ziplama = if self.cizim.hafif { 0.0 } else { 4.0 * (1.0 - ((t - gecikme) * std::f32::consts::TAU / 2.4).cos()) };
            let m = pos2(mx, sahne_y + y + yc - ziplama);
            kesik.circle_filled(m + vec2(0., 4.), yc, renk(0xa83c12));
            kesik.circle_filled(m, yc, ZEMIN);
            rol_ciz(&kesik, &mut self.cizim, Rol::HEPSI[i], m, yc * 1.57);
        }
        if !self.cizim.hafif {
            ui.ctx().request_repaint_after_secs(1.0 / 30.0);
        }
    }

    fn ana_dugmeler(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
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
        if Dugme::kip("Odaya katıl", simge::TELEFON, 0xffffff, 0xc9471a).alt("Öğretmenin ya da arkadaşının verdiği kodla").renkler(0xc9471a, 0x8f2f0d).beyaz().boy(30.0, 88.0).kutu(58.0).goster(ui, c).clicked() {
            hedef = Some(Ekran::Katil);
        }
        if Dugme::kip("Arkadaşla oyna", simge::ARKADAS, 0x2f7de1, 0xffffff).alt("Oda kur, sen de oyna").renkler(0xdfecfd, 0xa1c5f3).goster(ui, c).clicked() {
            oda = Some(true);
        }
        // Dar ekranda birinin adı iki satıra bölünür; öbürü de onun boyunda olsun
        let dik = if ui.available_width() < 350.0 { 156.0 } else { 0.0 };
        ui.columns_const(|[a, b]| {
            if Dugme::kip("Tek cihazda oyna", simge::EKRAN, 0x2f8a3d, 0xffffff).alt("Bilgisayara karşı").renkler(0xdff2df, 0xa1cea6).boy(23.0, dik).dikey().goster(a, c).clicked() {
                hedef = Some(Ekran::Kurulum);
            }
            if Dugme::kip("Seri modu", simge::SIMSEK, 0xb07b00, 0xffffff).alt("Tek kişi, bota karşı").renkler(0xffeebb, 0xe3c57a).boy(23.0, dik).dikey().goster(b, c).clicked() {
                hedef = Some(Ekran::Seri);
            }
        });
        if Dugme::kip("Nasıl oynanır?", simge::SORU, 0xffe4c7, 0x4a2c1f).renkler(0xfffdf9, 0xf1d3b5).boy(20.0, 50.0).kutu(34.0).goster(ui, c).clicked() {
            self.kart = Some(Kart::Kurallar);
        }
        acilir_kutu(ui, "Ek Ayarlar", &mut self.ek_acik, 20.0, true, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            if Dugme::ikinci("Oda kur").alt("Tahta / öğretmen ekranı").goster(ui, c).clicked() {
                oda = Some(false);
            }
            for (t, alt, e) in [
                ("Soru ekle", "Kendi sorularını yaz", Ekran::SoruEkle),
                ("Havuzdan soru çek", "Ders kitabı sorularından seç", Ekran::Havuz),
                ("Yapay zekâ ile soru üret", "Gemini anahtarı gerekir", Ekran::YapayZeka),
            ] {
                if MAGAZA && e == Ekran::YapayZeka {
                    continue;
                }
                if Dugme::ikinci(t).alt(alt).goster(ui, c).clicked() {
                    arac = Some(e);
                }
            }
            if Dugme::ikinci("Günün soruları").alt("Her gün havuzdan 20 soru").goster(ui, c).clicked() {
                hedef = Some(Ekran::Gunluk);
            }
        });
        yazi_orta(ui, format!("9, 10 ve 11. sınıf biyoloji · sürüm {SURUM}"), el(16.0), SOLUK);
        if MAGAZA {
            ui.columns_const(|[a, b]| {
                for (ui, t, adres) in [(a, "Gizlilik ve kurallar", GIZLILIK), (b, "Sorun bildir", BILDIR)] {
                    if Dugme::arac(t).boy(17.0, 44.0).goster(ui, c).clicked() {
                        baglanti_ac(ui.ctx(), adres);
                    }
                }
            });
        }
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
}
