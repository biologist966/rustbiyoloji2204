//! Öğretmen raporu: biten oyunun konu, grup ve soru sonuçları.

use crate::arac::*;
use crate::beden::Rol;
use crate::cizim::Cizim;
use crate::kayit::{bugun, tarih_uzun};
use crate::ogrenme::{Oneri, oneriler};
use crate::oyun::Durum;
use crate::sorular::Soru;
use eframe::egui::*;

struct Grup {
    rol: Rol,
    ad: String,
    toplam: usize,
    dogru: usize,
    /// Doğru cevapların ortalama süresi (sn).
    sure: Option<f32>,
}

struct Konu {
    ad: &'static str,
    toplam: usize,
    dogru: usize,
}

struct Zor {
    soru: &'static Soru,
    toplam: usize,
    yanlis: usize,
}

pub struct Rapor {
    soru_sayisi: usize,
    gruplar: Vec<Grup>,
    /// En az bilinenden başlayarak.
    konular: Vec<Konu>,
    /// En çok yanlış yapılan altı soru.
    zorlar: Vec<Zor>,
    /// Yanlış yapılan konular ve kitaptaki sayfaları.
    oneriler: Vec<Oneri>,
}

fn oran(dogru: usize, toplam: usize) -> f32 {
    dogru as f32 / toplam as f32
}
fn yuzde(dogru: usize, toplam: usize) -> String {
    format!("%{:.0}", oran(dogru, toplam) * 100.0)
}
fn oran_rengi(o: f32) -> Color32 {
    if o >= 0.75 { DOGRU } else if o >= 0.5 { renk(0xe8a317) } else { YANLIS }
}

impl Rapor {
    /// Gerçek bir grup hiç oynamadıysa rapor yoktur.
    pub fn yeni(d: &Durum) -> Option<Self> {
        if !d.kayit.iter().any(|k| k.cevaplar.iter().any(|c| c.1)) {
            return None;
        }
        let gruplar = d.oyuncular.iter().map(|&rol| {
            let l: Vec<_> = d.kayit.iter().flat_map(|k| &k.cevaplar).filter(|c| c.0.rol == rol).collect();
            let sureler: Vec<f32> = l.iter().filter(|c| c.0.gecerli()).filter_map(|c| c.0.sure).collect();
            let kim = match &d.grup_adi[rol as usize] {
                _ if d.ben == Some(rol) => "bu cihaz",
                Some(ad) if ad.is_empty() => "telefon",
                Some(ad) => ad,
                None => "bilgisayar",
            };
            Grup {
                rol,
                ad: format!("{} ({kim})", rol.ad()),
                toplam: l.len(),
                dogru: sureler.len(),
                sure: (!sureler.is_empty()).then(|| sureler.iter().sum::<f32>() / sureler.len() as f32),
            }
        }).filter(|g| g.toplam > 0).collect();

        // Konu ve sorularda bilgisayarın cevapları sayılmaz
        let mut konular: Vec<Konu> = vec![];
        let mut zorlar = vec![];
        let mut cevaplar = vec![];
        for k in &d.kayit {
            let l: Vec<_> = k.cevaplar.iter().filter(|c| c.1).collect();
            if l.is_empty() {
                continue;
            }
            let dogru = l.iter().filter(|c| c.0.gecerli()).count();
            cevaplar.extend(l.iter().map(|c| (k.soru, c.0.gecerli())));
            match konular.iter_mut().find(|x| x.ad == k.soru.konu) {
                Some(x) => (x.toplam, x.dogru) = (x.toplam + l.len(), x.dogru + dogru),
                None => konular.push(Konu { ad: &k.soru.konu, toplam: l.len(), dogru }),
            }
            if dogru < l.len() {
                zorlar.push(Zor { soru: k.soru, toplam: l.len(), yanlis: l.len() - dogru });
            }
        }
        konular.sort_by(|a, b| oran(a.dogru, a.toplam).total_cmp(&oran(b.dogru, b.toplam)));
        zorlar.sort_by(|a, b| oran(b.yanlis, b.toplam).total_cmp(&oran(a.yanlis, a.toplam)));
        zorlar.truncate(6);
        Some(Rapor { soru_sayisi: d.kayit.len(), gruplar, konular, zorlar, oneriler: oneriler(&cevaplar) })
    }

    fn metin(&self) -> String {
        let mut l = vec![
            format!("Cebimdeki Biyoloji · Öğretmen raporu · {}", tarih_uzun(&bugun())),
            format!("{} soru soruldu.", self.soru_sayisi),
            String::new(),
            "GRUPLAR".into(),
        ];
        l.extend(self.gruplar.iter().map(|g| {
            let sure = g.sure.map_or(String::new(), |s| format!(", ortalama {s:.1} sn"));
            format!("- {}: {}/{} doğru ({}){sure}", g.ad, g.dogru, g.toplam, yuzde(g.dogru, g.toplam))
        }));
        l.extend([String::new(), "KONULAR (doğru oranı)".into()]);
        l.extend(self.konular.iter().map(|k| format!("- {}: {}/{} ({})", k.ad, k.dogru, k.toplam, yuzde(k.dogru, k.toplam))));
        l.extend([String::new(), "EN ÇOK YANLIŞ YAPILAN SORULAR".into()]);
        l.extend(self.zorlar.iter().map(|z| format!("- {} → Doğru: {} ({}/{} yanlış)", z.soru.soru, z.soru.secenekler[z.soru.dogru], z.yanlis, z.toplam)));
        if !self.oneriler.is_empty() {
            l.extend([String::new(), "ŞU SAYFALARA BAKMALISIN".into()]);
            l.extend(self.oneriler.iter().map(|o| format!("- {}: {}", o.konu, o.kaynak)));
        }
        l.join("\n")
    }

    /// `kopyalandi`: "Raporu kopyala"ya basıldığı an.
    pub fn goster(&self, ui: &mut Ui, c: &mut Cizim, kopyalandi: &mut Option<f64>) {
        sayfa(ui, "rapor", |ui| {
            yazi(ui, "Öğretmen raporu", el(36.0), VURGU);
            yazi(ui, format!("{} soru soruldu. Konu ve soru istatistiklerinde yalnızca öğrenci gruplarının cevapları sayıldı.", self.soru_sayisi), el(18.0), SOLUK);
            kart(ui, KART, |ui| {
                yazi(ui, "Tekrar edilmesi önerilen konular", el(23.0), MUREKKEP);
                let zayif: Vec<_> = self.konular.iter().filter(|k| oran(k.dogru, k.toplam) < 0.6).map(|k| format!("{} ({})", k.ad, yuzde(k.dogru, k.toplam))).collect();
                yazi(ui, if zayif.is_empty() { "Doğru oranı %60'ın altında kalan konu yok.".into() } else { zayif.join(", ") }, el(18.0), MUREKKEP);
            });
            yazi(ui, "Gruplar", el(24.0), MUREKKEP);
            for g in &self.gruplar {
                let sure = g.sure.map_or(String::new(), |s| format!(" · ort. {s:.1} sn"));
                cubuk(ui, Some((c, g.rol)), &format!("{} · {}/{}{sure}", g.ad, g.dogru, g.toplam), g.dogru, g.toplam);
            }
            yazi(ui, "Konular", el(24.0), MUREKKEP);
            for k in &self.konular {
                cubuk(ui, None, &format!("{} · {}/{}", k.ad, k.dogru, k.toplam), k.dogru, k.toplam);
            }
            yazi(ui, "En çok yanlış yapılan sorular", el(24.0), MUREKKEP);
            if self.zorlar.is_empty() {
                yazi(ui, "Yanlış yapılan soru yok.", el(18.0), MUREKKEP);
            }
            for z in &self.zorlar {
                kart(ui, KART, |ui| {
                    yazi(ui, format!("{} · {}/{} yanlış", z.soru.konu, z.yanlis, z.toplam), duz(14.0), SOLUK);
                    yazi(ui, z.soru.soru.as_str(), kalin(17.0), MUREKKEP);
                    yazi(ui, format!("Doğru cevap: {}", z.soru.secenekler[z.soru.dogru]), duz(16.0), renk(0x2f7d4a));
                });
            }
            if !self.oneriler.is_empty() {
                kart(ui, ZEMIN2, |ui| {
                    yazi(ui, "Şu sayfalara bakmalısın", el(23.0), MUREKKEP);
                    for o in &self.oneriler {
                        yazi(ui, o.konu.as_str(), kalin(17.0), MUREKKEP);
                        yazi(ui, o.kaynak.as_str(), duz(15.0), MUREKKEP);
                    }
                });
            }
            let t = ui.input(|i| i.time);
            let yeni = kopyalandi.is_some_and(|k| t - k < 2.0);
            if Dugme::ana(if yeni { "Kopyalandı" } else { "Raporu kopyala" }).goster(ui, c).clicked() {
                kopyala(ui.ctx(), self.metin());
                *kopyalandi = Some(t);
                ui.ctx().request_repaint_after_secs(2.1);
            }
        });
    }
}

fn cubuk(ui: &mut Ui, simge: Option<(&mut Cizim, Rol)>, t: &str, dogru: usize, toplam: usize) {
    let sol = if simge.is_some() { 36.0 } else { 0.0 };
    let en = ui.available_width();
    let g = ui.painter().layout(t.into(), el(18.0), MUREKKEP, en - sol - 60.0);
    let satir = g.size().y.max(if simge.is_some() { 30.0 } else { 0.0 });
    let (r, _) = ui.allocate_exact_size(vec2(en, satir + 16.0), Sense::hover());
    let p = ui.painter();
    if let Some((c, rol)) = simge {
        rol_ciz(p, c, rol, r.min + vec2(14.0, satir / 2.0), 28.0);
    }
    p.galley(pos2(r.left() + sol, r.top() + (satir - g.size().y) / 2.0), g, MUREKKEP);
    p.text(pos2(r.right(), r.top() + satir / 2.0), Align2::RIGHT_CENTER, yuzde(dogru, toplam), kalin(17.0), MUREKKEP);
    let b = Rect::from_min_size(pos2(r.left(), r.top() + satir + 4.0), vec2(en, 10.0));
    let o = oran(dogru, toplam);
    p.rect_filled(b, 5, CIZGI);
    p.rect_filled(b.with_max_x(b.left() + en * o), 5, oran_rengi(o));
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::oyun::{Ayar, Faz, GrupCevabi, SoruKaydi};
    use crate::sorular::havuz;

    #[test]
    fn rapor_yalnizca_ogrencileri_sayar() {
        let mut d = Durum::yeni(Ayar::default(), None, vec![Rol::Virus, Rol::Bakteri], Faz::Yayilma);
        d.grup_adi[Rol::Virus as usize] = Some("10-A".into());
        let k = |rol, dogru, sure| (GrupCevabi { rol, dogru, sure }, rol == Rol::Virus);
        let kayit = |soru, v: bool| SoruKaydi { soru, cevaplar: vec![k(Rol::Virus, v, Some(4.0)), k(Rol::Bakteri, true, Some(2.0))] };
        assert!(Rapor::yeni(&d).is_none());
        let (q1, q2) = (&havuz()[0], havuz().iter().find(|q| q.konu != havuz()[0].konu).unwrap());
        d.kayit = vec![kayit(q1, true), kayit(q1, false), kayit(q2, false)];
        let r = Rapor::yeni(&d).unwrap();
        assert_eq!(r.konular.iter().map(|k| (k.ad, k.dogru, k.toplam)).collect::<Vec<_>>(), [(q2.konu.as_str(), 0, 1), (q1.konu.as_str(), 1, 2)]);
        assert_eq!(r.zorlar.len(), 2);
        let m = r.metin();
        assert!(m.ends_with(&format!("ŞU SAYFALARA BAKMALISIN\n- {}: {}\n- {}: {}", q2.konu, q2.kaynak, q1.konu, q1.kaynak)), "{m}");
        assert!(m.contains("- Virüs (10-A): 1/3 doğru (%33), ortalama 4.0 sn") && m.contains("- Bakteri (bilgisayar): 3/3 doğru (%100)"), "{m}");
    }
}
