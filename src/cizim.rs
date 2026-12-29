//! Vektör çizimler: vücut haritası, roller ve simgeler.
//! SVG'ler gereken boyda bir kez resme çevrilir ve ekran kartında saklanır.

use crate::beden::*;
use crate::uc::Uc;
use eframe::egui::{self, ColorImage, Rect, TextureHandle, TextureId, TextureOptions, pos2, vec2};
use resvg::{tiny_skia, usvg};
use serde::Deserialize;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};

pub const HARITA_EN: f32 = 360.0;
pub const HARITA_BOY: f32 = 640.0;
const EN: usize = HARITA_EN as usize;
const BOY: usize = HARITA_BOY as usize;

#[derive(Deserialize)]
struct BedenDosyasi {
    #[serde(rename = "DEFS")]
    defs: String,
    #[serde(rename = "GOVDE_SVG")]
    govde_svg: String,
    #[serde(rename = "ORGAN")]
    organ: String,
    #[serde(rename = "GOVDE")]
    govde: String,
    #[serde(rename = "BAS")]
    bas: String,
    #[serde(rename = "D12")]
    d12: Duzen,
}

#[derive(Deserialize)]
struct Duzen {
    #[serde(rename = "ALAN")]
    alan: HashMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kat {
    /// Bölgenin, sahibinin rengi ve deseniyle boyanmış hâli.
    Desen(Rol),
    /// Düz beyaz; çizerken istenen renge boyanır.
    Beyaz,
    Kenar,
}

impl Kat {
    /// Organ katmanlarının en büyük çözünürlüğü: bellek dolmasın.
    const EN_COK: f32 = 2.5;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Resim {
    Rol(Rol),
    /// 24×24'lük çizgi simge: SVG içi ve renk.
    Simge(&'static str, u32),
    /// Ana ekrandaki vücut.
    Vitrin,
    Harita,
    /// 3D vücudun koyu zemini.
    KoyuZemin,
    /// Ana ekranda adın arkasındaki hücreler.
    VitrinZemin,
    /// Ana ekranın yan yana dizilen soluk hücreleri.
    AnaZemin,
    Bolge(Bolge, Kat),
}

const VITRIN_ZEMIN: &str = r##"<g fill="#f27a49"><path d="M-20 90c30-46 104-40 116 10s-26 84-74 78-70-46-42-88z"/><path d="M300 210c44-30 118-4 118 54s-62 90-112 66-50-88-6-120z"/><circle cx="330" cy="70" r="34"/><circle cx="60" cy="350" r="46"/></g><g fill="#d95322"><circle cx="38" cy="118" r="17"/><circle cx="352" cy="262" r="21"/><circle cx="334" cy="66" r="10"/><circle cx="66" cy="356" r="14"/></g>"##;
const ANA_ZEMIN: &str = r##"<g fill="#ffe9d2"><path d="M30 40c14-18 46-14 52 6s-10 38-32 36-32-26-20-42z"/><path d="M168 128c20-14 52-2 52 24s-28 40-50 30-22-40-2-54z"/><circle cx="190" cy="40" r="13"/><circle cx="70" cy="190" r="19"/></g>"##;
const KOYU_ZEMIN: &str = r##"<defs><radialGradient id="a" cx="50%" cy="42%" r="70%"><stop offset="0" stop-color="#2d4d6a"/><stop offset="1" stop-color="#0c1a27"/></radialGradient></defs>
<rect width="360" height="640" rx="22" fill="url(#a)"/><g fill="none" stroke="#6cc3e8"><ellipse cx="180" cy="606" rx="118" ry="17" stroke-width="2" opacity=".45"/><ellipse cx="180" cy="606" rx="84" ry="11" stroke-width="1.4" opacity=".35"/></g>"##;

struct Doku {
    olcek: f32,
    doku: TextureHandle,
}

/// Organların haritadaki yerleri; çizimlerden hesaplanır.
struct Yerler {
    /// Haritadaki her noktanın bölgesi (dokunma için).
    bolge: Vec<Option<u8>>,
    kutu: [Rect; BOLGE_SAYISI],
}

pub struct Cizim {
    /// 3D vücut çizicisi; ekran kartı desteklemiyorsa yok.
    pub uc: Option<Uc>,
    /// Eski cihazlar için daha az kare ve basit şekiller.
    pub hafif: bool,
    beden: Arc<BedenDosyasi>,
    /// Açılışı bekletmemek için arka planda hesaplanır; erken gerekirse beklenir.
    yerler: Arc<OnceLock<Yerler>>,
    dokular: HashMap<Resim, Doku>,
    /// Oyun için önceden hazırlanan organ resimleri ve hangi boy/roller için istendikleri.
    hazirlanan: Option<Receiver<(Resim, f32, ColorImage)>>,
    /// Arka planda çizilen büyük resimler.
    bekleyen: HashMap<Resim, (f32, Receiver<ColorImage>)>,
    istenen: (f32, Vec<Rol>),
}

fn hex(r: u32) -> String {
    format!("#{r:06x}")
}

fn ciz(svg: &str, en: u32, boy: u32) -> tiny_skia::Pixmap {
    let agac = usvg::Tree::from_str(svg, &usvg::Options::default()).expect("gömülü çizim bozuk");
    let mut p = tiny_skia::Pixmap::new(en.max(1), boy.max(1)).unwrap();
    let t = tiny_skia::Transform::from_scale(en as f32 / agac.size().width(), boy as f32 / agac.size().height());
    resvg::render(&agac, t, &mut p.as_mut());
    p
}

fn resme_cevir(kutu: Rect, ic: &str, olcek: f32, sinir: f32) -> ColorImage {
    let px = |x: f32| (x * olcek).round().clamp(1.0, sinir) as u32;
    let p = ciz(&svg(kutu, ic), px(kutu.width()), px(kutu.height()));
    ColorImage::from_rgba_premultiplied([p.width() as usize, p.height() as usize], p.data())
}

/// Boy ufak adımlarla yuvarlanır: pencere sürüklenirken her karede yeniden çizilmez.
fn yuvarla(olcek: f32) -> f32 {
    (olcek * 5.0).ceil() / 5.0
}

fn svg(kutu: Rect, ic: &str) -> String {
    let (x, y, w, h) = (kutu.min.x, kutu.min.y, kutu.width(), kutu.height());
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}">{ic}</svg>"#)
}

pub fn rol_svg(r: Rol) -> String {
    let mut s = String::new();
    match r {
        Rol::Virus => {
            for i in 0..12 {
                let (n, c) = (i as f32 * std::f32::consts::PI / 6.0).sin_cos();
                let p = |u: f32| (32.0 + u * c, 32.0 + u * n);
                let ((x1, y1), (x2, y2), (x3, y3)) = (p(15.), p(25.), p(26.));
                let _ = write!(s, r##"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="#a01a24" stroke-width="3.2" stroke-linecap="round"/><circle cx="{x3}" cy="{y3}" r="4.2" fill="#ff8a8c" stroke="#a01a24" stroke-width="2"/>"##);
            }
            s += r##"<circle cx="32" cy="32" r="17" fill="#e5383b" stroke="#a01a24" stroke-width="3"/><g fill="#ffb3b4"><circle cx="26" cy="27" r="3.2"/><circle cx="37" cy="36" r="2.6"/><circle cx="30" cy="39" r="2"/><circle cx="39" cy="25" r="2"/></g>"##;
        }
        Rol::Bakteri => {
            s += r##"<g stroke="#9a6b00" fill="none" stroke-linecap="round"><path d="M50 32 q4 -7 8 0 t6 2" stroke-width="2.6"/><path d="M49 26 q5 -9 11 -6 M49 38 q5 9 11 6" stroke-width="2.2"/><path d="M14 20 l-2 -5 M22 20 l-2 -5 M30 20 l-2 -5 M38 20 l-2 -5 M14 44 l-2 5 M22 44 l-2 5 M30 44 l-2 5 M38 44 l-2 5" stroke-width="1.6"/><rect x="4" y="19" width="48" height="26" rx="13" fill="#f2b705" stroke-width="3"/><path d="M14 32 q4 -6 8 0 t8 0 t8 0" stroke-width="2.2"/></g>"##;
        }
        Rol::Mantar => {
            s += r##"<g stroke="#1f6b2c" stroke-linejoin="round"><path d="M24 38 q-1 12 -3 18 h22 q-2 -6 -3 -18 z" fill="#f3ead8" stroke-width="2.6"/><path d="M6 38 C6 18 18 8 32 8 C46 8 58 18 58 38 Z" fill="#3fa34d" stroke-width="3"/></g><g fill="#c9f0cf"><circle cx="22" cy="22" r="4.5"/><circle cx="38" cy="17" r="3.4"/><circle cx="46" cy="29" r="4"/><circle cx="31" cy="31" r="3"/><circle cx="15" cy="33" r="2.6"/></g>"##;
        }
        Rol::Savunma => {
            s += r##"<g fill="none" stroke-linecap="round"><path d="M32 58 V36 M32 36 L13 13 M32 36 L51 13" stroke="#14509e" stroke-width="12"/><path d="M32 58 V36 M32 36 L13 13 M32 36 L51 13" stroke="#2f7de1" stroke-width="7"/><path d="M25 36 L8 18 M39 36 L56 18" stroke="#9cc4f5" stroke-width="3"/></g><g fill="#ffd23f" stroke="#14509e" stroke-width="2"><circle cx="13" cy="13" r="4.5"/><circle cx="51" cy="13" r="4.5"/></g>"##;
        }
    }
    s
}

/// Ele geçirilen bölgenin deseni: renk körü oyuncular rolleri şekilden de ayırt eder.
fn desen(r: Rol) -> String {
    let (ana, koyu) = (hex(r.renk().0), hex(r.renk().1));
    let motif = match r {
        Rol::Virus => {
            let mut s = format!(r#"<circle cx="12" cy="12" r="3.6" fill="{koyu}"/>"#);
            for i in 0..8 {
                let (n, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                let _ = write!(s, r#"<circle cx="{}" cy="{}" r="1.3" fill="{koyu}"/>"#, 12.0 + 6.0 * c, 12.0 + 6.0 * n);
            }
            s
        }
        Rol::Bakteri => format!(r#"<rect x="5" y="9.5" width="13" height="5" rx="2.5" fill="{koyu}"/><path d="M18 12 q2 -2.5 4 0" stroke="{koyu}" stroke-width="1.1" fill="none"/>"#),
        Rol::Mantar => format!(r#"<path d="M6 13 a6 5 0 0 1 12 0 z" fill="{koyu}"/><rect x="10.6" y="13" width="2.8" height="5" rx="1" fill="{koyu}"/>"#),
        Rol::Savunma => format!(r#"<path d="M12 19 V13 L7.5 7 M12 13 L16.5 7" stroke="{koyu}" stroke-width="2.2" fill="none" stroke-linecap="round"/>"#),
    };
    format!(r#"<pattern id="p" width="24" height="24" patternUnits="userSpaceOnUse" patternTransform="rotate(18)"><rect width="24" height="24" fill="{ana}" fill-opacity=".6"/>{motif}</pattern>"#)
}

impl BedenDosyasi {
    fn alan(&self, id: Bolge) -> &str {
        &self.d12.alan[BOLGELER[id].kimlik]
    }

    fn bolge_svg(&self, id: Bolge, kat: Kat) -> String {
        let (govde, bas, alan) = (&self.govde, &self.bas, self.alan(id));
        let ic = match kat {
            Kat::Kenar => format!(r##"<path d="{alan}" fill="none" stroke="#ff7a45" stroke-width="5"/>"##),
            Kat::Desen(_) => r#"<rect width="360" height="640" fill="url(#p)"/>"#.into(),
            Kat::Beyaz => r##"<rect width="360" height="640" fill="#fff"/>"##.into(),
        };
        let desen = if let Kat::Desen(r) = kat { desen(r) } else { String::new() };
        format!(r#"<defs><clipPath id="g"><path d="{govde}"/><path d="{bas}"/></clipPath><clipPath id="z"><path d="{alan}" clip-rule="evenodd"/></clipPath>{desen}</defs><g clip-path="url(#g)"><g clip-path="url(#z)">{ic}</g></g>"#)
    }

    /// Bulanık gölge çok yavaş çizilir ve bu boyda görünmez.
    fn golgesiz(&self) -> String {
        self.govde_svg.replace(r##" filter="url(#fGolge)""##, "")
    }

    fn yerler(&self) -> Yerler {
        let tam = Rect::from_min_size(pos2(0., 0.), vec2(HARITA_EN, HARITA_BOY));
        let mut y = Yerler { bolge: vec![None; EN * BOY], kutu: [tam; BOLGE_SAYISI] };
        // Bölgeler birbirinden bağımsız çizilir: çekirdeklere bölünür
        let idler: Vec<Bolge> = (0..BOLGE_SAYISI).collect();
        let resimler: Vec<_> = std::thread::scope(|s| {
            let isler: Vec<_> = idler
                .chunks(BOLGE_SAYISI.div_ceil(4))
                .map(|l| s.spawn(move || l.iter().map(|&id| (id, ciz(&svg(tam, &self.bolge_svg(id, Kat::Beyaz)), EN as u32, BOY as u32))).collect::<Vec<_>>()))
                .collect();
            isler.into_iter().flat_map(|i| i.join().expect("bölge çizilemedi")).collect()
        });
        for (id, p) in resimler {
            let mut kutu = Rect::NOTHING;
            for (i, px) in p.pixels().iter().enumerate() {
                if px.alpha() > 0 {
                    kutu.extend_with(pos2((i % EN) as f32, (i / EN) as f32));
                }
                if px.alpha() > 127 {
                    y.bolge[i] = Some(id as u8);
                }
            }
            // Kenarda saydam pay kalır: dalga çizilirken doku kenarı uzamaz
            y.kutu[id] = Rect::from_min_max(kutu.min - vec2(3., 3.), kutu.max + vec2(4., 4.));
        }
        y
    }
}

impl Cizim {
    pub fn yeni() -> Self {
        let beden: BedenDosyasi = serde_json::from_str(include_str!("../varlik/vucut.json")).expect("varlik/vucut.json okunamadı");
        let c = Cizim {
            uc: None,
            hafif: false,
            beden: Arc::new(beden),
            yerler: Arc::default(),
            dokular: HashMap::new(),
            hazirlanan: None,
            bekleyen: HashMap::new(),
            istenen: (0.0, vec![]),
        };
        let (beden, yerler) = (c.beden.clone(), c.yerler.clone());
        std::thread::spawn(move || {
            yerler.get_or_init(|| beden.yerler());
        });
        c
    }

    fn yerler(&self) -> &Yerler {
        self.yerler.get_or_init(|| self.beden.yerler())
    }

    /// Haritadaki noktanın (360×640) bölgesi.
    pub fn bolge_bul(&self, x: f32, y: f32) -> Option<Bolge> {
        if !(0.0..HARITA_EN).contains(&x) || !(0.0..HARITA_BOY).contains(&y) {
            return None;
        }
        self.yerler().bolge[y as usize * EN + x as usize].map(|b| b as usize)
    }

    pub fn kutu(&self, id: Bolge) -> Rect {
        self.yerler().kutu[id]
    }

    fn harita_svg(&self) -> String {
        let b = &self.beden;
        let (govde, bas) = (&b.govde, &b.bas);
        let kenarlar: String = (0..BOLGE_SAYISI).map(|i| format!(r#"<path d="{}"/>"#, b.alan(i))).collect();
        format!(
            r##"<defs>{}<clipPath id="cBody"><path d="{govde}"/><path d="{bas}"/></clipPath><clipPath id="cBoyun"><path d="M0 0H360V640H0Z{bas}" clip-rule="evenodd"/></clipPath></defs>
            <g transform="translate(0 5)" fill="#8a5a44" opacity=".1"><path d="{govde}"/><path d="{bas}"/></g>{}
            <g clip-path="url(#cBody)">{}<g fill="none" stroke="#b07a60" stroke-width="1" stroke-dasharray="1.5 3.5" stroke-linecap="round" opacity=".5">{kenarlar}</g></g>
            <g fill="none" stroke="#c98a6e" stroke-width="2.4"><path d="{govde}" clip-path="url(#cBoyun)"/><path d="{bas}"/></g>"##,
            b.defs,
            b.golgesiz(),
            b.organ
        )
    }

    fn icerik(&self, r: Resim) -> (Rect, String) {
        let kare = |n: f32| Rect::from_min_size(pos2(0., 0.), vec2(n, n));
        match r {
            // Virüsün dikenleri 64'lük karenin biraz dışına taşar
            Resim::Rol(r) => (kare(64.).expand(1.), rol_svg(r)),
            Resim::Simge(ic, renk) => (kare(24.), format!(r#"<g fill="none" stroke="{0}" color="{0}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">{ic}</g>"#, hex(renk))),
            Resim::Vitrin => (Rect::from_min_size(pos2(50., 8.), vec2(260., 330.)), format!("<defs>{}</defs>{}{}", self.beden.defs, self.beden.golgesiz(), self.beden.organ)),
            Resim::Harita => (Rect::from_min_size(pos2(0., 0.), vec2(HARITA_EN, HARITA_BOY)), self.harita_svg()),
            Resim::VitrinZemin => (Rect::from_min_size(pos2(0., 0.), vec2(400., 480.)), VITRIN_ZEMIN.into()),
            Resim::AnaZemin => (kare(260.), ANA_ZEMIN.into()),
            Resim::KoyuZemin => (Rect::from_min_size(pos2(0., 0.), vec2(HARITA_EN, HARITA_BOY)), KOYU_ZEMIN.into()),
            Resim::Bolge(id, kat) => (self.yerler().kutu[id], self.beden.bolge_svg(id, kat)),
        }
    }

    /// Oyunda gerekecek organ resimlerini arka planda çizer; organ el değiştirirken takılma olmaz.
    /// Her karede çağrılabilir. `roller`: bu oyundaki roller.
    pub fn hazirla(&mut self, ctx: &egui::Context, olcek: f32, roller: &[Rol]) {
        let olcek = yuvarla(olcek.min(Kat::EN_COK));
        if self.istenen.0 != olcek || self.istenen.1 != roller {
            self.istenen = (olcek, roller.to_vec());
            let katlar = roller.iter().map(|&r| Kat::Desen(r)).chain([Kat::Beyaz, Kat::Kenar]);
            let isler: Vec<_> = katlar
                .flat_map(|k| (0..BOLGE_SAYISI).map(move |id| Resim::Bolge(id, k)))
                .filter(|r| self.dokular.get(r).is_none_or(|d| d.olcek < olcek))
                .map(|r| (r, self.icerik(r)))
                .collect();
            let sinir = ctx.input(|i| i.max_texture_side) as f32;
            let (gonder, al) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                for (r, (kutu, ic)) in isler {
                    // Alıcı yoksa (boy yine değişti) bu iş boşunadır
                    if gonder.send((r, olcek, resme_cevir(kutu, &ic, olcek, sinir))).is_err() {
                        return;
                    }
                }
                ctx.request_repaint();
            });
            self.hazirlanan = Some(al);
        }
        // Ekran kartına karede en çok iki resim gönderilir
        for _ in 0..2 {
            let Some(Ok((r, olcek, resim))) = self.hazirlanan.as_ref().map(|h| h.try_recv()) else { break };
            if self.dokular.get(&r).is_none_or(|d| d.olcek < olcek) {
                self.yukle(ctx, r, olcek, resim);
            }
        }
    }

    fn yukle(&mut self, ctx: &egui::Context, r: Resim, olcek: f32, resim: ColorImage) -> TextureId {
        let doku = ctx.load_texture(format!("{r:?}"), resim, TextureOptions::LINEAR);
        let id = doku.id();
        self.dokular.insert(r, Doku { olcek, doku });
        id
    }

    /// Büyük resimler için: hazır değilse arka planda çizilir ve o sırada eski boyu ya da `None` döner.
    pub fn doku_arkada(&mut self, ctx: &egui::Context, r: Resim, olcek: f32) -> Option<TextureId> {
        let uygun = |o: f32| olcek <= o * 1.01 && olcek > o * 0.45;
        if let Some((o, al)) = self.bekleyen.get(&r) {
            let o = *o;
            if let Ok(resim) = al.try_recv() {
                self.bekleyen.remove(&r);
                self.yukle(ctx, r, o, resim);
            }
        } else if !self.dokular.get(&r).is_some_and(|d| uygun(d.olcek)) {
            let olcek = yuvarla(olcek);
            let (kutu, ic) = self.icerik(r);
            let sinir = ctx.input(|i| i.max_texture_side) as f32;
            let (gonder, al) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = gonder.send(resme_cevir(kutu, &ic, olcek, sinir));
                ctx.request_repaint();
            });
            self.bekleyen.insert(r, (olcek, al));
        }
        self.dokular.get(&r).map(|d| d.doku.id())
    }

    /// `olcek`: çizim birimi başına ekran pikseli. Pencere büyüyünce yeniden çizilir.
    pub fn doku(&mut self, ctx: &egui::Context, r: Resim, olcek: f32) -> TextureId {
        let olcek = if matches!(r, Resim::Bolge(..)) { olcek.min(Kat::EN_COK) } else { olcek };
        if let Some(d) = self.dokular.get(&r)
            && olcek <= d.olcek * 1.01
            && olcek > d.olcek * 0.45
        {
            return d.doku.id();
        }
        let olcek = yuvarla(olcek);
        let (kutu, ic) = self.icerik(r);
        let sinir = ctx.input(|i| i.max_texture_side) as f32;
        self.yukle(ctx, r, olcek, resme_cevir(kutu, &ic, olcek, sinir))
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn organ_merkezleri_kendi_bolgesinde() {
        let c = Cizim::yeni();
        for (id, b) in BOLGELER.iter().enumerate() {
            // Karaciğer gibi büyük organlarda işaret bölgenin içinde durmalı
            assert_eq!(c.bolge_bul(b.merkez.0, b.merkez.1), Some(id), "{}", b.ad);
        }
        assert_eq!(c.bolge_bul(5.0, 5.0), None);
        assert_eq!(c.bolge_bul(-1.0, 700.0), None);
    }
}
