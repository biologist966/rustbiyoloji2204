//! Kullanıcının kendi soruları: yazma, havuzdan çekme, Gemini'ye yazdırma, oda için seçme.

use crate::ag::Is;
use crate::arac::*;
use crate::cizim::Cizim;
use crate::gemini::{self, Denetim, Istek, KUMELER, Taslak};
use crate::kayit::KendiSorular;
use crate::oyun::Ayar;
use crate::sorular::*;
use crate::uygulama::{Ekran, SINIFLAR, Uygulama, baslik};
use eframe::egui::*;
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

/// Bir işin sonucu; hata kırmızı yazılır.
type Durum = Result<String, String>;

enum GeminiIsi {
    Dene(String, Is<Result<String, String>>),
    Yaz(Is<Result<(String, Vec<Taslak>), String>>),
    Denetle(Is<Vec<Taslak>>),
}

pub struct Sorularim {
    /// "Oyunu kur" ekranından gelindiyse oraya dönülür.
    pub kurulumdan: bool,

    // Soru ekle
    taslak: Soru,
    /// Düzenlenen sorunun kimliği; yeni soruda yoktur.
    duzenlenen: Option<String>,
    kume_acik: bool,
    silinecek: Option<String>,
    yazma: Option<Durum>,

    // Havuzdan çek
    hv_sinif: u8,
    hv_zorluk: Option<Zorluk>,
    hv_secim: HashSet<&'static str>,
    hv_acik: HashSet<&'static str>,
    hv_durum: Option<Durum>,

    // Yapay zekâ
    anahtar: Option<String>,
    model: Option<String>,
    istek: Istek,
    is: Option<GeminiIsi>,
    anahtar_durum: Option<Durum>,
    yaz_durum: Option<Durum>,
    onizleme: Vec<Taslak>,
    temizle_onay: bool,
}

impl Default for Sorularim {
    fn default() -> Self {
        Sorularim {
            kurulumdan: false,
            taslak: bos_soru(10, Zorluk::Orta),
            duzenlenen: None,
            kume_acik: false,
            silinecek: None,
            yazma: None,
            hv_sinif: 10,
            hv_zorluk: None,
            hv_secim: HashSet::new(),
            hv_acik: HashSet::new(),
            hv_durum: None,
            anahtar: None,
            model: None,
            istek: Istek { sinif: 10, zorluk: Zorluk::Orta, adet: 10, konu: String::new(), ek: String::new(), var_olan: vec![] },
            is: None,
            anahtar_durum: None,
            yaz_durum: None,
            onizleme: vec![],
            temizle_onay: false,
        }
    }
}

fn bos_soru(sinif: u8, zorluk: Zorluk) -> Soru {
    Soru { sinif, zorluk, bolge: "hucre".into(), kaynak: "Öğretmen ekledi".into(), koken: Koken::Kendi, ..Soru::default() }
}

/// Fazla boşlukları siler.
fn topla(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Yazılan soruyu denetler ve kaydedilecek hâle getirir. `butun`: aynısı var mı diye bakılacak sorular.
fn soruyu_hazirla(t: &Soru, duzenlenen: Option<&str>, butun: &[&'static Soru]) -> Result<Soru, String> {
    let mut q = Soru { soru: topla(&t.soru), konu: topla(&t.konu), aciklama: topla(&t.aciklama), secenekler: t.secenekler.clone().map(|s| topla(&s)), ..t.clone() };
    if q.soru.is_empty() || q.konu.is_empty() || q.secenekler.iter().any(|s| s.is_empty()) {
        return Err("Soru, konu ve dört şıkkın hepsi dolu olmalı.".into());
    }
    if q.secenekler.iter().map(|s| kucuk(s)).collect::<HashSet<_>>().len() < 4 {
        return Err("Şıklar birbirinden farklı olmalı.".into());
    }
    // Düzenlenen soru kendisiyle, havuzdan çekilen de havuzdaki aslıyla çakışmaz
    let kendisi = |id: &str| duzenlenen.is_some_and(|d| d == id || d.strip_prefix("hv-") == Some(id));
    if butun.iter().any(|x| kucuk(&x.soru) == kucuk(&q.soru) && !kendisi(&x.id)) {
        return Err("Bu soru zaten var.".into());
    }
    (q.tema, q.unite) = tema_unite_bul(q.sinif, &q.konu);
    q.id = duzenlenen.map_or_else(|| format!("os-{:x}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())), String::from);
    Ok(q)
}

pub fn durum_yaz(ui: &mut Ui, d: &Option<Durum>) {
    match d {
        Some(Ok(t)) => yazi(ui, t.as_str(), el(17.0), renk(0x2f7d4a)),
        Some(Err(t)) => yazi(ui, t.as_str(), el(17.0), renk(0xc2410c)),
        None => return,
    };
}

fn sinif_zorluk(ui: &mut Ui, c: &mut Cizim, sinif: &mut u8, zorluk: &mut Zorluk) {
    yazi(ui, "Sınıf", el(19.0), MUREKKEP);
    izgara(ui, 3, &SINIFLAR, |ui, &s| {
        if Dugme::secenek(&format!("{s}."), *sinif == s).goster(ui, c).clicked() {
            *sinif = s;
        }
    });
    yazi(ui, "Zorluk", el(19.0), MUREKKEP);
    izgara(ui, 3, &Zorluk::HEPSI, |ui, &z| {
        if Dugme::secenek(z.ad(), *zorluk == z).goster(ui, c).clicked() {
            *zorluk = z;
        }
    });
}

pub fn alan(ui: &mut Ui, etiket: &str, ipucu: &str, tur: YaziTuru, en_cok: usize, metin: &mut String) -> Response {
    yazi(ui, etiket, el(18.0), MUREKKEP);
    YaziKutusu { ad: etiket, ipucu, tur, en_cok, boy: 18.0 }.goster(ui, metin)
}

/// Sorunun şıkları ve açıklamasıyla görünüşü; `dugmeler` sağ üste konur.
fn soru_karti(ui: &mut Ui, q: &Soru, soluk: bool, dugmeler: impl FnOnce(&mut Ui), not: impl FnOnce(&mut Ui)) {
    let yer = ui.painter().add(Shape::Noop);
    let r = Frame::new().inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            dugmeler(ui);
        });
        if soluk {
            ui.set_opacity(0.45);
        }
        yazi(ui, format!("{} · {}. sınıf · {}", q.konu, q.sinif, kucuk(q.zorluk.ad())), duz(14.0), SOLUK);
        not(ui);
        yazi(ui, q.soru.as_str(), kalin(17.0), MUREKKEP);
        for (k, s) in q.secenekler.iter().enumerate() {
            if k == q.dogru {
                yazi(ui, format!("Doğru: {s}"), duz(16.0), renk(0x1f6b3a));
            } else {
                yazi(ui, s.as_str(), duz(16.0), MUREKKEP);
            }
        }
        if !q.aciklama.is_empty() {
            yazi(ui, q.aciklama.as_str(), duz(14.0), SOLUK);
        }
    });
    ui.painter().set(yer, epaint::RectShape::new(r.response.rect, 14, ZEMIN, Stroke::new(2.0, CIZGI), StrokeKind::Inside));
}

/// Onay kutulu soru satırı.
fn isaretli_soru(ui: &mut Ui, q: &Soru, isaretli: bool, etkin: bool, alt: String) -> bool {
    let en = ui.available_width() - 46.0 - 12.0;
    let g1 = ui.painter().layout(q.soru.clone(), kalin(16.0), MUREKKEP, en);
    let g2 = ui.painter().layout(alt, duz(14.0), SOLUK, en);
    let boy = g1.size().y + g2.size().y + 20.0;
    let (r, cevap) = ui.allocate_exact_size(vec2(ui.available_width(), boy + 2.0), if etkin { Sense::click() } else { Sense::hover() });
    cevap.widget_info(|| WidgetInfo::selected(accesskit::Role::CheckBox, etkin, isaretli, &q.soru));
    if ui.is_rect_visible(r) {
        let mut p = ui.painter().clone();
        if !etkin {
            p.multiply_opacity(0.55);
        }
        let k = r.with_max_y(r.bottom() - 2.0);
        golgeli(&p, k, 12, KART, CIZGI, 2.0);
        onay_kutusu(&p, pos2(k.left() + 22.0, k.top() + 21.0), isaretli);
        let sol = k.left() + 46.0;
        p.galley(pos2(sol, k.top() + 9.0), g1.clone(), MUREKKEP);
        p.galley(pos2(sol, k.top() + 11.0 + g1.size().y), g2, SOLUK);
    }
    cevap.clicked()
}

fn onay_kutusu(p: &Painter, orta: Pos2, isaretli: bool) {
    let k = Rect::from_center_size(orta, Vec2::splat(22.0));
    p.rect(k, 6, if isaretli { VURGU } else { BEYAZ }, Stroke::new(2.0, if isaretli { VURGU } else { SOLUK }), StrokeKind::Inside);
    if isaretli {
        p.line(vec![orta + vec2(-5., 0.), orta + vec2(-1., 4.5), orta + vec2(5.5, -4.5)], Stroke::new(2.8, BEYAZ));
    }
}

/// Dokununca açılan başlık satırı.
fn acilir(ui: &mut Ui, c: &mut Cizim, t: &str, alt: &str, acik: bool) -> bool {
    Dugme::kip(t, if acik { simge::YUKARI } else { simge::ASAGI }, 0xffe4c7, 0x4a2c1f).alt(alt).kutu(34.0).boy(20.0, 50.0).goster(ui, c).clicked()
}

impl KendiSorular {
    /// Öğretmen odasında sorulacaklar.
    pub fn secilenler(&self) -> Vec<&'static Soru> {
        ek_sorular().into_iter().filter(|q| self.secili.contains(&q.id)).collect()
    }

    /// Değişikliği oyuna bildirir.
    pub fn yenile(&mut self) {
        self.secili.retain(|id| self.sorular.iter().any(|q| q.id == *id));
        // 0.5.0 ve öncesinde kaydedilen sorularda ünite yok
        for q in self.sorular.iter_mut().filter(|q| q.unite.is_empty()) {
            q.unite = tema_unite_bul(q.sinif, &q.konu).1;
        }
        ek_sorulari_kur(&self.sorular, !self.yz_kapali);
    }
}

/// Öğretmen odası kurulurken: oyunda yalnızca burada işaretlenenler sorulur.
pub fn oda_sorulari(ui: &mut Ui, c: &mut Cizim, k: &mut KendiSorular, a: &Ayar) {
    baslik(ui, "Sorulacak sorular", "yalnızca senin seçtiğin sorular sorulur");
    if k.sorular.is_empty() {
        yazi(ui, "Henüz kendi sorun yok. “Havuzdan soru çek” ile hazır sorulardan seç, “Soru ekle” ile kendin yaz ya da “Yapay zekâ ile soru” ile Gemini'ye yazdır.", el(17.0), SOLUK);
        return;
    }
    let gorunen: Vec<&'static Soru> = ek_sorular().into_iter().filter(|q| a.uygun(q)).collect();
    yazi(ui, format!("Senin {} sorun var; yukarıdaki sınıf, konu ve zorluk seçimine uyan {} tanesi aşağıda. İşaretlediklerin bu cihazda hatırlanır.", k.sorular.len(), gorunen.len()), el(17.0), SOLUK);
    if gorunen.is_empty() {
        return;
    }
    ui.columns_const(|[s1, s2]| {
        if Dugme::arac("Görünenleri seç").boy(17.0, 48.0).goster(s1, c).clicked() {
            k.secili.extend(gorunen.iter().map(|q| q.id.clone()));
        }
        if Dugme::arac("Görünenleri bırak").boy(17.0, 48.0).goster(s2, c).clicked() {
            k.secili.retain(|id| gorunen.iter().all(|q| q.id != *id));
        }
    });
    ScrollArea::vertical().id_salt("oda-sorulari").max_height(420.0).min_scrolled_height(420.0).show(ui, |ui| {
        for g in unite_gruplari(&gorunen, &SINIFLAR) {
            yazi(ui, format!("{}. sınıf · {}", g.sinif, g.unite), el(19.0), VURGU);
            for q in g.konular.iter().flat_map(|k| &k.1) {
                let isaretli = k.secili.contains(&q.id);
                let nereden = match q.koken {
                    Koken::Havuzdan => "havuzdan",
                    Koken::YapayZeka => "Gemini",
                    _ => "senin yazdığın",
                };
                if isaretli_soru(ui, q, isaretli, true, format!("{} · {} · {nereden}", q.konu, kucuk(q.zorluk.ad()))) {
                    if isaretli { k.secili.remove(&q.id) } else { k.secili.insert(q.id.clone()) };
                }
            }
        }
    });
}

impl Uygulama {
    pub fn sorulara_git(&mut self, e: Ekran, kurulumdan: bool) {
        let s = &mut self.sor;
        s.kurulumdan = kurulumdan;
        match e {
            Ekran::SoruEkle => {
                s.taslak = bos_soru(s.taslak.sinif, s.taslak.zorluk);
                (s.duzenlenen, s.yazma, s.silinecek) = (None, None, None);
            }
            Ekran::Havuz => {
                s.hv_secim.clear();
                s.hv_durum = None;
                if let [tek] = self.kayit.ayar.sinif[..] {
                    s.hv_sinif = tek;
                }
            }
            _ => {
                let kayitli = &self.kayit.kendi.gemini;
                s.anahtar_durum = (!kayitli.is_empty()).then(|| Ok("Anahtar kayıtlı.".into()));
                s.anahtar = Some(kayitli.clone());
                s.temizle_onay = false;
            }
        }
        self.git(e);
    }

    // ---------- Soru ekle ----------

    pub fn soru_ekle_ekrani(&mut self, ui: &mut Ui) {
        let c = &mut self.cizim;
        let s = &mut self.sor;
        let k = &mut self.kayit.kendi;
        let mut kaydet = false;
        let mut degisti = false;
        sayfa(ui, "soru-ekle", |ui| {
            yazi(ui, "Soru ekle", el(36.0), VURGU);
            yazi(ui, "Kendi sorunu yaz. 1. şık doğru cevaptır; oyun şıkların yerini her soruşta karıştırır.", el(18.0), SOLUK);
            kart(ui, KART, |ui| {
                yazi(ui, if s.duzenlenen.is_some() { "Soruyu düzenle" } else { "Yeni soru" }, el(23.0), MUREKKEP);
                let t = &mut s.taslak;
                sinif_zorluk(ui, c, &mut t.sinif, &mut t.zorluk);
                alan(ui, "Konu", "Örneğin: Hücre zarı", YaziTuru::Satir, 60, &mut t.konu);
                yazi(ui, "Hangi organlarda sorulsun", el(18.0), MUREKKEP);
                let kume = |id: &str| KUMELER.iter().find(|x| x.0 == id).map_or("", |x| x.1);
                if acilir(ui, c, &ilk_buyuk(kume(&t.bolge)), "", s.kume_acik) {
                    s.kume_acik = !s.kume_acik;
                }
                if s.kume_acik {
                    for (id, ad) in KUMELER {
                        if Dugme::secenek(&ilk_buyuk(ad), t.bolge == id).boy(16.0, 38.0).goster(ui, c).clicked() {
                            t.bolge = id.into();
                            s.kume_acik = false;
                        }
                    }
                }
                alan(ui, "Soru", "Kısa, tek cümlelik bir soru", YaziTuru::Uzun, 200, &mut t.soru);
                for (i, sik) in t.secenekler.iter_mut().enumerate() {
                    alan(ui, ["1. şık (doğru cevap)", "2. şık (yanlış)", "3. şık (yanlış)", "4. şık (yanlış)"][i], "", YaziTuru::Satir, 60, sik);
                }
                alan(ui, "Açıklama (isteğe bağlı)", "Doğru cevabın kısa açıklaması; cevaptan sonra gösterilir", YaziTuru::Uzun, 300, &mut t.aciklama);
                durum_yaz(ui, &s.yazma);
                kaydet = Dugme::ana(if s.duzenlenen.is_some() { "Değişikliği kaydet" } else { "Soruyu kaydet" }).goster(ui, c).clicked();
                if s.duzenlenen.is_some() && Dugme::ikinci("Vazgeç").goster(ui, c).clicked() {
                    s.duzenlenen = None;
                    s.taslak = bos_soru(s.taslak.sinif, s.taslak.zorluk);
                    s.yazma = None;
                }
            });
            let benim: Vec<&Soru> = k.sorular.iter().filter(|q| q.koken != Koken::YapayZeka).collect();
            yazi(ui, format!("Eklediğim sorular ({})", benim.len()), el(23.0), MUREKKEP);
            if benim.is_empty() {
                yazi(ui, "Henüz soru eklemedin.", el(17.0), SOLUK);
            }
            let (mut duzenle, mut sil) = (None, None);
            for q in benim.into_iter().rev() {
                soru_karti(ui, q, false, |ui| {
                    if kucuk_dugme(ui, "Düzenle").clicked() {
                        duzenle = Some(q.clone());
                    }
                    let onay = s.silinecek.as_ref() == Some(&q.id);
                    if kucuk_dugme(ui, if onay { "Emin misin?" } else { "Sil" }).clicked() {
                        if onay {
                            sil = Some(q.id.clone());
                        } else {
                            s.silinecek = Some(q.id.clone());
                        }
                    }
                }, |_| {});
            }
            if let Some(q) = duzenle {
                s.duzenlenen = Some(q.id.clone());
                // Düzenlenen soru artık kullanıcınındır
                s.taslak = Soru { koken: Koken::Kendi, kaynak: "Öğretmen ekledi".into(), ..q };
                s.yazma = None;
                ui.scroll_to_rect(Rect::from_min_size(ui.min_rect().min, Vec2::ZERO), Some(Align::Min));
            }
            if let Some(id) = sil {
                k.sorular.retain(|q| q.id != id);
                if s.duzenlenen.as_ref() == Some(&id) {
                    s.duzenlenen = None;
                }
                degisti = true;
            }
        });
        if kaydet {
            s.yazma = Some(soruyu_hazirla(&s.taslak, s.duzenlenen.as_deref(), &butun()).map(|q| {
                s.taslak = bos_soru(q.sinif, q.zorluk);
                degisti = true;
                match k.sorular.iter_mut().find(|x| x.id == q.id) {
                    Some(x) => {
                        *x = q;
                        s.duzenlenen = None;
                        "Soru güncellendi.".into()
                    }
                    None => {
                        k.sorular.push(q);
                        "Soru kaydedildi. Yenisini yazabilirsin.".into()
                    }
                }
            }));
        }
        if degisti {
            k.yenile();
            self.kayit.yaz();
        }
    }

    // ---------- Havuzdan soru çek ----------

    pub fn havuz_ekrani(&mut self, ui: &mut Ui) {
        let c = &mut self.cizim;
        let s = &mut self.sor;
        let k = &mut self.kayit.kendi;
        // Seçilenler ve "ekle" düğmesi altta hep görünür
        let tum = ui.available_rect_before_wrap();
        let (liste_yeri, alt_yer) = tum.split_top_bottom_at_y(tum.bottom() - 74.0);
        let mut ekle = false;
        sayfa(&mut ui.new_child(UiBuilder::new().id_salt("havuz-liste").max_rect(liste_yeri)), "havuz", |ui| {
            yazi(ui, "Havuzdan soru çek", el(36.0), VURGU);
            yazi(ui, "Oyunun soru havuzundaki ders kitabı sorularından seç. Seçtiklerin senin sorularına eklenir ve oda kurarken sorulacak sorular arasında işaretli gelir.", el(18.0), SOLUK);
            baslik(ui, "Sınıf", "");
            izgara(ui, 3, &SINIFLAR, |ui, &x| {
                if Dugme::secenek(&format!("{x}. sınıf"), s.hv_sinif == x).goster(ui, c).clicked() {
                    s.hv_sinif = x;
                }
            });
            baslik(ui, "Zorluk", "");
            let zor: Vec<Option<Zorluk>> = [None].into_iter().chain(Zorluk::HEPSI.map(Some)).collect();
            izgara(ui, 4, &zor, |ui, &z| {
                if Dugme::secenek(z.map_or("Hepsi", Zorluk::ad), s.hv_zorluk == z).goster(ui, c).clicked() {
                    s.hv_zorluk = z;
                }
            });
            let var: HashSet<&str> = k.sorular.iter().map(|q| q.soru.as_str()).collect();
            let uygun: Vec<&'static Soru> = havuz().iter().filter(|q| q.sinif == s.hv_sinif && s.hv_zorluk.is_none_or(|z| z == q.zorluk)).collect();
            let secilebilir = |l: &[&'static Soru]| -> Vec<&'static str> { l.iter().filter(|q| !var.contains(q.soru.as_str())).map(|q| q.id.as_str()).collect() };
            ui.columns_const(|[a, b]| {
                if Dugme::arac("Hepsini seç").boy(17.0, 48.0).goster(a, c).clicked() {
                    s.hv_secim.extend(secilebilir(&uygun));
                }
                if Dugme::arac("Seçimi temizle").boy(17.0, 48.0).goster(b, c).clicked() {
                    s.hv_secim.clear();
                }
            });
            // Hepsi seçiliyse bırakır, değilse seçer
            let degistir = |secim: &mut HashSet<&'static str>, l: &[&'static str]| {
                if l.iter().all(|x| secim.contains(x)) {
                    secim.retain(|x| !l.contains(x));
                } else {
                    secim.extend(l);
                }
            };
            for g in unite_gruplari(&uygun, &[s.hv_sinif]) {
                let hepsi: Vec<&'static Soru> = g.konular.iter().flat_map(|k| k.1.iter().copied()).collect();
                let acik = s.hv_acik.contains(g.unite);
                if acilir(ui, c, g.unite, &format!("{} soru", hepsi.len()), acik) {
                    if acik { s.hv_acik.remove(g.unite) } else { s.hv_acik.insert(g.unite) };
                }
                if !acik {
                    continue;
                }
                let l = secilebilir(&hepsi);
                let secili = !l.is_empty() && l.iter().all(|x| s.hv_secim.contains(x));
                if Dugme::arac(if secili { "Bu ünitenin seçimini bırak" } else { "Bu ünitenin hepsini seç" }).boy(16.0, 38.0).goster(ui, c).clicked() {
                    degistir(&mut s.hv_secim, &l);
                }
                for (konu, sorular) in &g.konular {
                    let l = secilebilir(sorular);
                    let secili = !l.is_empty() && l.iter().all(|x| s.hv_secim.contains(x));
                    if konu_satiri(ui, konu, sorular.len(), secili, !l.is_empty()) {
                        degistir(&mut s.hv_secim, &l);
                    }
                    for q in sorular {
                        let eklendi = var.contains(q.soru.as_str());
                        let alt = format!("{} · {}{}", kucuk(q.zorluk.ad()), q.kaynak, if eklendi { " · sorularında var" } else { "" });
                        if isaretli_soru(ui, q, eklendi || s.hv_secim.contains(q.id.as_str()), !eklendi, alt) {
                            degistir(&mut s.hv_secim, &[q.id.as_str()]);
                        }
                    }
                }
            }
        });
        let g = (alt_yer.width() - 32.0).min(SUTUN);
        let alt = &mut ui.new_child(UiBuilder::new().id_salt("havuz-alt").max_rect(Rect::from_center_size(alt_yer.center(), vec2(g, 66.0))));
        let n = s.hv_secim.len();
        match &s.hv_durum {
            Some(_) if n == 0 => durum_yaz(alt, &s.hv_durum),
            _ => {
                let t = if n > 0 { format!("Seçilen {n} soruyu ekle") } else { "Seçilenleri ekle".into() };
                alt.add_enabled_ui(n > 0, |ui| ekle = Dugme::ana(&t).goster(ui, c).clicked());
            }
        }
        if ekle {
            let yeni: Vec<Soru> = havuz().iter().filter(|q| s.hv_secim.contains(q.id.as_str()))
                .map(|q| Soru { id: format!("hv-{}", q.id), koken: Koken::Havuzdan, ..q.clone() })
                .filter(|q| k.sorular.iter().all(|x| x.id != q.id))
                .collect();
            k.secili.extend(yeni.iter().map(|q| q.id.clone()));
            s.hv_durum = Some(Ok(format!("{} soru senin sorularına eklendi ve oda kurarken sorulacaklar arasında işaretlendi.", yeni.len())));
            k.sorular.extend(yeni);
            s.hv_secim.clear();
            k.yenile();
            self.kayit.yaz();
        }
    }

    // ---------- Yapay zekâ ile soru ----------

    pub fn gemini_ekrani(&mut self, ui: &mut Ui) {
        self.gemini_isle(ui.ctx());
        let mesgul = self.sor.is.is_some();
        let c = &mut self.cizim;
        let s = &mut self.sor;
        let k = &mut self.kayit.kendi;
        let (mut dene, mut yazdir, mut ekle, mut degisti) = (false, false, false, false);
        let anahtar = s.anahtar.get_or_insert_with(|| k.gemini.clone());
        sayfa(ui, "gemini", |ui| {
            yazi(ui, "Yapay zekâ ile soru", el(36.0), VURGU);
            yazi(ui, "Gemini, oyunun tarzında kısa, 4 seçenekli sorular yazar. Sorular oyuna eklenmeden önce burada kontrol edilir.", el(18.0), SOLUK);
            kart(ui, KART, |ui| {
                yazi(ui, "1. Gemini anahtarı", el(23.0), MUREKKEP);
                alan(ui, "API anahtarı", "AIza…", YaziTuru::Gizli, 200, anahtar);
                yazi(ui, "Anahtarı Google AI Studio'dan (aistudio.google.com) alırsın: Get API key, sonra Create API key. Anahtar yalnızca bu cihazda saklanır ve yalnızca Google'a gönderilir; öğrenci telefonlarına gitmez.", el(16.0), SOLUK);
                ui.add_enabled_ui(!mesgul, |ui| dene = Dugme::ana("Kaydet ve dene").goster(ui, c).clicked());
                if Dugme::arac("Anahtarı sil").goster(ui, c).clicked() {
                    anahtar.clear();
                    k.gemini.clear();
                    s.model = None;
                    s.anahtar_durum = Some(Ok("Anahtar bu cihazdan silindi.".into()));
                    degisti = true;
                }
                durum_yaz(ui, &s.anahtar_durum);
            });
            kart(ui, KART, |ui| {
                yazi(ui, "2. Soru yazdır", el(23.0), MUREKKEP);
                let i = &mut s.istek;
                sinif_zorluk(ui, c, &mut i.sinif, &mut i.zorluk);
                yazi(ui, "Kaç soru", el(19.0), MUREKKEP);
                izgara(ui, 4, &[5usize, 10, 15, 20], |ui, &n| {
                    if Dugme::secenek(&n.to_string(), i.adet == n).goster(ui, c).clicked() {
                        i.adet = n;
                    }
                });
                alan(ui, "Konu (isteğe bağlı)", "Örneğin: Hücre zarından madde geçişi", YaziTuru::Satir, 80, &mut i.konu);
                alan(ui, "Ek talimat (isteğe bağlı)", "Örneğin: Günlük hayattan örnekler kullan, enzim adlarını sor", YaziTuru::Uzun, 400, &mut i.ek);
                ui.add_enabled_ui(!mesgul, |ui| yazdir = Dugme::ana("Soruları yazdır").goster(ui, c).clicked());
                durum_yaz(ui, &s.yaz_durum);
                if !mesgul {
                    for t in &mut s.onizleme {
                        let mut degis = false;
                        soru_karti(ui, &t.soru, !t.secili, |ui| {
                            degis = kucuk_dugme(ui, if t.secili { "Çıkar" } else { "Geri al" }).clicked();
                        }, |ui| match &t.denetim {
                            Denetim::Gecti => drop(yazi(ui, "Gemini kontrol etti: cevabı tutuyor", duz(14.0), renk(0x2f7d4a))),
                            Denetim::Sorunlu(n) => drop(yazi(ui, format!("Dikkat: {n}"), duz(14.0), renk(0xc2410c))),
                            Denetim::Yok => {}
                        });
                        t.secili ^= degis;
                    }
                    let n = s.onizleme.iter().filter(|t| t.secili).count();
                    if !s.onizleme.is_empty() {
                        ui.add_enabled_ui(n > 0, |ui| ekle = Dugme::ana(&format!("Seçili {n} soruyu oyuna ekle")).goster(ui, c).clicked());
                    }
                }
            });
            kart(ui, KART, |ui| {
                yazi(ui, "3. Oyundaki yapay zekâ soruları", el(23.0), MUREKKEP);
                let l: Vec<u8> = k.sorular.iter().filter(|q| q.koken == Koken::YapayZeka).map(|q| q.sinif).collect();
                if l.is_empty() {
                    yazi(ui, "Henüz yapay zekâ sorusu yok.", el(17.0), SOLUK);
                    return;
                }
                let say = SINIFLAR.map(|x| format!("{x}. sınıf: {}", l.iter().filter(|&&y| y == x).count())).join(" · ");
                yazi(ui, format!("{} soru kayıtlı ({say}). {}", l.len(), if k.yz_kapali { "Şu an oyunda kullanılmıyor." } else { "Oyunda kullanılıyor." }), el(17.0), SOLUK);
                if Dugme::ikinci(if k.yz_kapali { "Oyunda kullan" } else { "Oyunda kullanma" }).goster(ui, c).clicked() {
                    k.yz_kapali = !k.yz_kapali;
                    degisti = true;
                }
                if Dugme::ikinci(if s.temizle_onay { "Emin misin? Tekrar bas" } else { "Hepsini sil" }).goster(ui, c).clicked() {
                    if s.temizle_onay {
                        k.sorular.retain(|q| q.koken != Koken::YapayZeka);
                        degisti = true;
                    }
                    s.temizle_onay = !s.temizle_onay;
                }
            });
        });
        if ekle {
            let yeni: Vec<Soru> = s.onizleme.drain(..).filter(|t| t.secili).map(|t| t.soru).collect();
            let n = yeni.len();
            k.sorular.extend(yeni);
            k.yz_kapali = false;
            let toplam = k.sorular.iter().filter(|q| q.koken == Koken::YapayZeka).count();
            s.yaz_durum = Some(Ok(format!("{n} soru oyuna eklendi. Toplam {toplam} yapay zekâ sorusu var.")));
            degisti = true;
        }
        if degisti {
            k.yenile();
            self.kayit.yaz();
        }
        if dene {
            self.anahtari_dene(ui.ctx());
        }
        if yazdir {
            self.soru_yazdir(ui.ctx());
        }
    }

    fn anahtari_dene(&mut self, ctx: &Context) {
        let s = &mut self.sor;
        let a = s.anahtar.as_deref().unwrap_or("").trim().to_string();
        if a.is_empty() {
            s.anahtar_durum = Some(Err("Önce anahtarı yapıştır.".into()));
            return;
        }
        s.anahtar_durum = Some(Ok("Deneniyor…".into()));
        let b = a.clone();
        s.is = Some(GeminiIsi::Dene(a, Is::baslat(Self::uyandir(ctx), move || gemini::model_bul(gemini::ADRES, &b))));
    }

    fn soru_yazdir(&mut self, ctx: &Context) {
        let s = &mut self.sor;
        let kayitli = self.kayit.kendi.gemini.trim();
        let a = if kayitli.is_empty() { s.anahtar.as_deref().unwrap_or("").trim() } else { kayitli }.to_string();
        if a.is_empty() {
            s.yaz_durum = Some(Err("Önce 1. adımda Gemini anahtarını kaydet.".into()));
            return;
        }
        s.onizleme.clear();
        s.yaz_durum = Some(Ok(format!("{} soru yazılıyor… (20-40 saniye sürebilir)", s.istek.adet)));
        s.istek.var_olan = butun().iter().filter(|q| q.sinif == s.istek.sinif).map(|q| q.soru.clone()).collect();
        let (istek, model) = (s.istek.clone(), s.model.clone());
        s.is = Some(GeminiIsi::Yaz(Is::baslat(Self::uyandir(ctx), move || {
            let model = model.map_or_else(|| gemini::model_bul(gemini::ADRES, &a), Ok)?;
            gemini::yazdir(gemini::ADRES, &a, &model, &istek).map(|l| (model, l))
        })));
    }

    fn gemini_isle(&mut self, ctx: &Context) {
        let s = &mut self.sor;
        let k = &mut self.kayit.kendi;
        match &s.is {
            None => {}
            Some(GeminiIsi::Dene(a, is)) => {
                if let Some(r) = is.bak() {
                    s.anahtar_durum = Some(r.map(|model| {
                        k.gemini = a.clone();
                        let t = format!("Anahtar çalışıyor ve kaydedildi. Kullanılacak model: {model}");
                        s.model = Some(model);
                        t
                    }));
                    s.is = None;
                    self.kayit.yaz();
                }
            }
            Some(GeminiIsi::Yaz(is)) => match is.bak() {
                None => {}
                Some(Err(h)) => {
                    s.yaz_durum = Some(Err(h));
                    s.is = None;
                }
                Some(Ok((model, l))) => {
                    s.yaz_durum = Some(Ok(format!("{} soru yazıldı. Gemini şimdi soruları cevabı bilmeden çözüp kontrol ediyor…", l.len())));
                    s.model = Some(model.clone());
                    let kayitli = k.gemini.trim();
                    let a = if kayitli.is_empty() { s.anahtar.as_deref().unwrap_or("").trim() } else { kayitli }.to_string();
                    s.is = Some(GeminiIsi::Denetle(Is::baslat(Self::uyandir(ctx), move || gemini::denetle(gemini::ADRES, &a, &model, l))));
                }
            },
            Some(GeminiIsi::Denetle(is)) => {
                if let Some(l) = is.bak() {
                    let n = l.len();
                    let sorunlu = l.iter().filter(|t| matches!(t.denetim, Denetim::Sorunlu(_))).count();
                    s.yaz_durum = Some(Ok(if l.iter().any(|t| t.denetim == Denetim::Yok) {
                        format!("{n} soru hazır ama hepsi kontrol edilemedi. Soruları dikkatle oku.")
                    } else {
                        let ek = if sorunlu > 0 { format!(", {sorunlu} tanesi sorunlu bulunduğu için çıkarıldı (istersen “Geri al” ile ekleyebilirsin)") } else { String::new() };
                        format!("{n} soru hazır: {} tanesi kontrolden geçti{ek}. Yine de her soruyu oku.", n - sorunlu)
                    }));
                    s.onizleme = l;
                    s.is = None;
                }
            }
        }
    }
}

fn konu_satiri(ui: &mut Ui, konu: &str, n: usize, isaretli: bool, etkin: bool) -> bool {
    let en = ui.available_width() - 38.0;
    let g = ui.painter().layout(format!("{konu} · {n} soru"), el(19.0), MUREKKEP, en);
    let (r, cevap) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y.max(30.0) + 4.0), if etkin { Sense::click() } else { Sense::hover() });
    cevap.widget_info(|| WidgetInfo::selected(accesskit::Role::CheckBox, etkin, isaretli, konu));
    let mut p = ui.painter().clone();
    if !etkin {
        p.multiply_opacity(0.5);
    }
    onay_kutusu(&p, pos2(r.left() + 13.0, r.center().y), isaretli);
    p.galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, MUREKKEP);
    cevap.clicked()
}

fn ilk_buyuk(t: &str) -> String {
    let mut h = t.chars();
    match h.next() {
        Some('i') => format!("İ{}", h.as_str()),
        Some(c) => c.to_uppercase().chain(h).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn soru_denetimi() {
        let mut t = bos_soru(9, Zorluk::Kolay);
        t.soru = "  Hücre   zarı ne yapar? ".into();
        t.secenekler = ["Seçici geçirir", "a", "b", ""].map(String::from);
        assert!(soruyu_hazirla(&t, None, &[]).unwrap_err().contains("dolu olmalı"));
        t.konu = "Hücre zarı".into();
        t.secenekler[3] = " A ".into();
        assert!(soruyu_hazirla(&t, None, &[]).unwrap_err().contains("farklı"));
        t.secenekler[3] = "c".into();
        let q = soruyu_hazirla(&t, None, &butun()).unwrap();
        assert_eq!((q.soru.as_str(), q.dogru), ("Hücre zarı ne yapar?", 0));
        assert!(q.id.starts_with("os-") && !q.unite.is_empty());
        let q = q.kalici();
        assert!(soruyu_hazirla(&t, None, &[q]).unwrap_err().contains("zaten var"));
        assert_eq!(soruyu_hazirla(&t, Some(&q.id), &[q]).unwrap().id, q.id, "düzenlenen soru kendisiyle çakışmaz");
    }

    #[test]
    fn turkce_buyuk_harf() {
        assert_eq!(ilk_buyuk("ince bağırsak, emilim"), "İnce bağırsak, emilim");
        assert_eq!(kucuk("IŞIK İçin"), "ışık için");
    }
}
