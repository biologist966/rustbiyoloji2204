//! Hesabım ekranı: kullanıcı adı ve şifreyle hesap (e-posta yok) ve bu cihazdaki rekorlar.
//!
//! Hesaplar oyun sunucusunda açılır; uygunsuz ad denetimi oradadır. Kullanıcı adı yalnızca
//! hesabın sahibine gösterilir, oyunda başkalarına gönderilmez.

use crate::ag::{self, AgHatasi, Is};
use crate::arac::*;
use crate::beden::Rol;
use crate::cizim::{Cizim, Resim};
use crate::kayit::{Rekor, Rekorlar, simdi};
use crate::sorularim::{alan, durum_yaz};
use crate::uygulama::{Ekran, Uygulama};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

const KURAL: &str = "3-20 karakter: harf, rakam ve alt çizgi (_). Gerçek adını ve soyadını kullanma.";

/// Açık oturum; yalnızca bu cihazda saklanır.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hesap {
    pub kullanici: String,
    access_token: String,
    refresh_token: String,
    /// Oturumun süresinin dolduğu an, 1970'ten beri milisaniye.
    bitis: f64,
}

enum Sonuc {
    Girdi(Result<Hesap, String>),
    /// Yenilenmiş oturum (yenilendiyse) ve silmenin sonucu.
    Silindi(Option<Hesap>, Result<(), String>),
}

#[derive(Default)]
pub struct HesapEkrani {
    kayit: bool,
    ad: String,
    sifre: String,
    sifre2: String,
    durum: Option<Result<String, String>>,
    sil_onay: bool,
    is: Option<Is<Sonuc>>,
}

/// Küçük harf, Türkçe harflerin İngilizce karşılığı, boşluk yerine alt çizgi (sunucudaki kuralla aynı).
fn ad_bicimle(ad: &str) -> String {
    let duz: String = ad
        .chars()
        .flat_map(|h| match h {
            'I' | 'İ' => 'i'.to_lowercase(),
            h => h.to_lowercase(),
        })
        .map(|h| match h {
            'ç' => 'c',
            'ğ' => 'g',
            'ı' | 'î' => 'i',
            'ö' => 'o',
            'ş' => 's',
            'ü' | 'û' => 'u',
            'â' => 'a',
            h => h,
        })
        .collect();
    duz.split_whitespace().collect::<Vec<_>>().join("_")
}

fn form_hatasi(ad: &str, sifre: &str, tekrar: Option<&str>) -> Option<&'static str> {
    let harf = |h: char| h.is_ascii_lowercase() || h.is_ascii_digit() || h == '_';
    if !(3..=20).contains(&ad.chars().count()) || !ad.chars().all(harf) {
        Some("Kullanıcı adı 3-20 karakter olmalı; yalnızca harf, rakam ve alt çizgi (_).")
    } else if sifre.chars().count() < 6 {
        Some("Şifre en az 6 karakter olmalı.")
    } else if tekrar.is_some_and(|t| t != sifre) {
        Some("İki şifre aynı değil.")
    } else {
        None
    }
}

fn istek(sunucu: &str, yol: &str, veri: Value) -> Result<Value, String> {
    match ag::gonder(&format!("{sunucu}/api/hesap/{yol}"), &veri, Duration::from_secs(90)) {
        Ok((200..=299, v)) => Ok(v),
        Ok((_, v)) => Err(v["hata"].as_str().unwrap_or("Bir sorun oldu. Tekrar dene.").into()),
        Err(AgHatasi::BozukCevap) => Err("Bir sorun oldu. Tekrar dene.".into()),
        Err(AgHatasi::Internet) => Err("İnternet bağlantısı yok.".into()),
        Err(AgHatasi::Ulasilamadi) => Err("Sunucuya ulaşılamadı. Biraz sonra tekrar dene.".into()),
    }
}

fn gir(sunucu: &str, yol: &str, veri: Value) -> Result<Hesap, String> {
    serde_json::from_value(istek(sunucu, yol, veri)?).map_err(|_| "Bir sorun oldu. Tekrar dene.".into())
}

/// Süresi dolan oturumu yeniler; yenilenemezse eldekiyle denenir.
fn yenile(sunucu: &str, h: &Hesap) -> Option<Hesap> {
    if h.refresh_token.is_empty() || (simdi() as f64) * 1000.0 < h.bitis - 60_000.0 {
        return None;
    }
    let y = gir(sunucu, "yenile", json!({"refresh_token": h.refresh_token})).ok()?;
    let kullanici = if y.kullanici.is_empty() { h.kullanici.clone() } else { y.kullanici.clone() };
    (!y.access_token.is_empty()).then_some(Hesap { kullanici, ..y })
}

impl Uygulama {
    pub fn hesaba_git(&mut self) {
        // Yazılan şifre ekranda bekletilmez; süren bir istek varsa sonucu burada görülür
        if self.hesap.is.is_none() {
            self.hesap = HesapEkrani::default();
        }
        self.git(Ekran::Hesap);
    }

    fn hesap_isle(&mut self) {
        let Some(s) = self.hesap.is.as_ref().and_then(Is::bak) else { return };
        self.hesap.is = None;
        match s {
            Sonuc::Girdi(Ok(h)) if h.access_token.is_empty() => {
                self.hesap = HesapEkrani { durum: Some(Ok("Hesabın açıldı. Şimdi giriş yapabilirsin.".into())), ..Default::default() };
            }
            Sonuc::Girdi(Ok(h)) => {
                self.hesap = HesapEkrani::default();
                self.kayit.hesap = Some(h);
            }
            Sonuc::Girdi(Err(h)) => self.hesap.durum = Some(Err(h)),
            Sonuc::Silindi(_, Ok(())) => {
                self.kayit.hesap = None;
                self.hesap = HesapEkrani { durum: Some(Ok("Hesabın silindi.".into())), ..Default::default() };
            }
            Sonuc::Silindi(yeni, Err(h)) => {
                if yeni.is_some() {
                    self.kayit.hesap = yeni;
                }
                self.hesap.sil_onay = false;
                self.hesap.durum = Some(Err(h));
            }
        }
        self.kayit.yaz();
    }

    pub fn hesap_ekrani(&mut self, ui: &mut Ui) {
        self.hesap_isle();
        let ctx = ui.ctx().clone();
        let sunucu = self.kayit.sunucu_adresi();
        let (mut cik, mut sil, mut gonder, mut sifirla) = (false, false, false, false);
        let c = &mut self.cizim;
        let e = &mut self.hesap;
        let mesgul = e.is.is_some();
        let ad = self.kayit.hesap.as_ref().map(|h| h.kullanici.as_str());
        sayfa(ui, "hesap", |ui| {
            yazi(ui, "Hesabım", el(36.0), VURGU);
            match ad {
                Some(ad) => profil(ui, c, ad),
                None => ui.add_enabled_ui(!mesgul, |ui| gonder = form(ui, c, e)).inner,
            }
            ui.add_space(8.0);
            yazi(ui, "Rekorlar", el(27.0), MUREKKEP);
            yazi(ui, "Bu cihazda oynanan oyunların en iyileri.", el(18.0), SOLUK);
            rekor_listesi(ui, c, &self.kayit.rekor);
            let t = if self.sifirla_onay { "Emin misin? Silmek için tekrar bas" } else { "Rekorları sıfırla" };
            let en = ui.painter().layout_no_wrap(t.into(), el(19.0), MUREKKEP).size().x + 32.0;
            ui.vertical_centered(|ui| {
                ui.set_max_width(en.min(ui.available_width()));
                sifirla = Dugme::arac(t).goster(ui, c).clicked();
            });
            if ad.is_some() {
                ui.add_space(6.0);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                ui.painter().extend(Shape::dashed_line(&[r.left_center(), r.right_center()], Stroke::new(2.0, CIZGI), 6.0, 5.0));
                yazi(ui, "Oturum", el(27.0), MUREKKEP);
                ui.add_enabled_ui(!mesgul, |ui| {
                    cik = Dugme::ikinci("Çıkış yap").goster(ui, c).clicked();
                    let t = if e.sil_onay { "Emin misin? Kalıcı olarak silmek için tekrar bas" } else { "Hesabı sil" };
                    sil = Dugme::ikinci(t).renkler(0xfbe2df, 0xeebcb6).goster(ui, c).clicked();
                });
                yazi(ui, "Hesabını silersen kullanıcı adın ve şifren kalıcı olarak silinir. Bu cihazdaki rekorlar kalır.", el(16.0), SOLUK);
                durum_yaz(ui, &e.durum);
            }
        });
        if gonder {
            let ad = ad_bicimle(&e.ad);
            e.durum = Some(match form_hatasi(&ad, &e.sifre, e.kayit.then_some(e.sifre2.as_str())) {
                Some(h) => Err(h.into()),
                None => {
                    let (yol, veri) = (if e.kayit { "ac" } else { "giris" }, json!({"kullanici": ad, "sifre": e.sifre}));
                    let s = sunucu.clone();
                    e.is = Some(Is::baslat(Self::uyandir(&ctx), move || Sonuc::Girdi(gir(&s, yol, veri))));
                    Ok("Sunucuya bağlanılıyor… (sunucu uykudaysa bir dakika kadar sürebilir)".into())
                }
            });
        }
        if sil {
            match self.kayit.hesap.clone().filter(|_| e.sil_onay) {
                None => e.sil_onay = true,
                Some(h) => {
                    e.durum = Some(Ok("Siliniyor…".into()));
                    e.is = Some(Is::baslat(Self::uyandir(&ctx), move || {
                        let yeni = yenile(&sunucu, &h);
                        let anahtar = &yeni.as_ref().unwrap_or(&h).access_token;
                        let r = istek(&sunucu, "sil", json!({"access_token": anahtar})).map(drop);
                        Sonuc::Silindi(yeni, r)
                    }));
                }
            }
        }
        if cik {
            self.kayit.hesap = None;
            self.hesap = HesapEkrani::default();
            self.kayit.yaz();
        }
        if sifirla {
            if self.sifirla_onay {
                self.kayit.rekor = Rekorlar::default();
                self.kayit.ogrenme = Default::default();
                self.kayit.yaz();
            }
            self.sifirla_onay = !self.sifirla_onay;
        }
    }
}

fn profil(ui: &mut Ui, c: &mut Cizim, ad: &str) {
    kart(ui, renk(0xdfecfd), |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 32.0, renk(0x2f7de1));
            resim(ui.painter(), c, Resim::Simge(simge::KISI, 0xffffff), r.shrink(12.0), 24.0, BEYAZ);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(6.0);
                yazi(ui, "Kullanıcı adın", el(16.0), SOLUK);
                yazi(ui, ad, el(28.0), MUREKKEP);
            });
        });
    });
    yazi(ui, "Kullanıcı adını yalnızca sen görürsün; oyunda ve odalarda başkalarına gösterilmez.", el(16.0), SOLUK);
}

/// Giriş ya da hesap açma formu; gönderilecekse `true`.
fn form(ui: &mut Ui, c: &mut Cizim, e: &mut HesapEkrani) -> bool {
    let mut gonder = false;
    let mut sec = None;
    ui.columns_const(|[a, b]| {
        for (ui, t, k) in [(a, "Giriş yap", false), (b, "Hesap aç", true)] {
            let d = if e.kayit == k { Dugme::secenek(t, true) } else { Dugme::arac(t) };
            if d.goster(ui, c).clicked() {
                sec = Some(k);
            }
        }
    });
    if let Some(kayit) = sec {
        *e = HesapEkrani { kayit, ..Default::default() };
    }
    kart(ui, KART, |ui| {
        alan(ui, "Kullanıcı adı", "", YaziTuru::Satir, 20, &mut e.ad);
        if e.kayit {
            let ad = ad_bicimle(&e.ad);
            yazi(ui, if ad.is_empty() { KURAL.into() } else { format!("Kullanıcı adın şöyle olacak: {ad}") }, el(16.0), SOLUK);
        }
        let mut son = alan(ui, "Şifre", "", YaziTuru::Gizli, 72, &mut e.sifre);
        if e.kayit {
            son = alan(ui, "Şifre (tekrar)", "", YaziTuru::Gizli, 72, &mut e.sifre2);
        }
        gonder = Dugme::ana(if e.kayit { "Hesap aç" } else { "Giriş yap" }).goster(ui, c).clicked()
            || son.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        durum_yaz(ui, &e.durum);
    });
    yazi(ui, if e.kayit {
        "E-posta gerekmez. Kullanıcı adın yalnızca sana görünür; oyunda başkalarına gösterilmez. Şifre en az 6 karakter olmalı. Şifreni unutursan hesabını geri alamazsın; bir yere not et."
    } else {
        "Hesabın yoksa “Hesap aç” sekmesinden kullanıcı adı ve şifreyle hemen açabilirsin."
    }, el(16.0), SOLUK);
    gonder
}

fn rekor_listesi(ui: &mut Ui, c: &mut Cizim, r: &Rekorlar) {
    let mut satir = |rol: Rol, ad: &str, alt: String, deger: Option<i32>| {
        kart(ui, KART, |ui| {
            ui.horizontal(|ui| {
                rol_koy(ui, c, rol, 44.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    yazi(ui, ad, el(20.0), MUREKKEP);
                    yazi(ui, alt, el(16.0), SOLUK);
                });
                let k = ui.max_rect();
                let (t, boy, r) = deger.map_or(("henüz yok".into(), 16.0, SOLUK), |d| (d.to_string(), 28.0, VURGU));
                ui.painter().text(pos2(k.right(), k.center().y), Align2::RIGHT_CENTER, t, el(boy), r);
            });
        });
    };
    let seri = |x: &Option<Rekor>, bos: &str| x.as_ref().map_or(bos.into(), |x| format!("Seri modu · {}", x.tarih));
    let deger = |x: &Option<Rekor>| x.as_ref().map(|x| x.deger);
    let rol = |x: &Option<Rekor>, yedek| x.as_ref().map_or(yedek, |x| x.rol);
    let alt = r.en_iyi.as_ref().map_or("Tek cihazda oyun".into(), |x| format!("Tek cihazda oyun · {} · {}", x.rol.ad(), x.tarih));
    satir(rol(&r.en_iyi, Rol::Virus), "En yüksek puan", alt, deger(&r.en_iyi));
    satir(Rol::Savunma, "Kazanılan oyunlar", format!("Tek cihazda oynanan {} oyundan", r.oyun), Some(r.kazanma as i32));
    satir(rol(&r.saldiri, Rol::Bakteri), "En uzun saldırı serisi", seri(&r.saldiri, "Seri modu, saldıran"), deger(&r.saldiri));
    satir(Rol::Savunma, "En uzun savunma serisi", seri(&r.savunma, "Seri modu, savunan"), deger(&r.savunma));
    satir(Rol::Mantar, "Bir seride en çok doğru", seri(&r.dogru, "Seri modu"), deger(&r.dogru));
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn ad_sunucudaki_gibi_bicimlenir() {
        for (a, b) in [("  Işık ÇĞÖŞÜ ", "isik_cgosu"), ("İRİS", "iris"), ("Mavi   Balina_7", "mavi_balina_7"), ("", ""), ("âîû", "aiu")] {
            assert_eq!(ad_bicimle(a), b);
        }
    }

    #[test]
    fn form_denetimi() {
        assert_eq!(form_hatasi("mavi_7", "123456", Some("123456")), None);
        assert!(form_hatasi("ab", "123456", None).unwrap().starts_with("Kullanıcı adı"));
        assert!(form_hatasi("a-b-c", "123456", None).unwrap().starts_with("Kullanıcı adı"));
        assert!(form_hatasi("mavi", "12345", None).unwrap().starts_with("Şifre"));
        assert!(form_hatasi("mavi", "123456", Some("1234567")).unwrap().starts_with("İki"));
    }
}
