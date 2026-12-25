//! Birlikte oyunun mesajları. HTML sürümüyle aynı dili konuşur: iki sürüm aynı odada oynayabilir.
//!
//! Oyunu odayı kuran cihaz yürütür ([`Oda`]); öbür cihazlar gelen mesajları gösterir
//! (`oyun::uzak_akisi`). HTML sürümü bazı alanlarda hazır HTML bekler; onlar burada üretilir ve okunur.

use crate::ag::Giden;
use crate::beden::*;
use crate::cizim::rol_svg;
use crate::oyun::*;
use crate::sorular::Zorluk;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Herkesin "Tamam" demesi en çok bu kadar beklenir (sn).
pub const GEC_SINIRI: f64 = 30.0;
/// Arkadaşla oyunda soru sonucundan sonra harita bu sürede (sn) kendiliğinden açılır.
pub const OTO_SONUC: f64 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Telefon {
    pub kim: String,
    pub ad: String,
}

/// Oyunu kuranın bilmesi gereken olaylar.
#[derive(Clone, Debug, PartialEq)]
pub enum OdaOlayi {
    Dondu(Rol),
    Koptu(Rol),
}

/// Odayı kuran cihazdaki oda.
#[derive(Default)]
pub struct Oda {
    /// Arkadaşla oyun: kuran da oynar, herkes "Tamam" der. Değilse öğretmen odası.
    pub arkadas: bool,
    pub ben: Option<Rol>,
    pub telefon: [Option<Telefon>; 4],
    /// Bağlantısı kopanlar: geri dönerse rolünü geri alır.
    eski: HashMap<String, (Rol, String)>,
    pub giden: Vec<Giden>,
    pub olaylar: Vec<OdaOlayi>,
    pub cevap: [Option<(usize, f32)>; 4],
    /// Şu an cevabı beklenen roller.
    pub sorulan: Vec<Rol>,
    pub secim: Option<(Rol, Bolge, bool)>,
    pub mut_cevap: Option<(Rol, bool)>,
    gec: Option<(String, HashSet<String>)>,
}

impl Oda {
    pub fn yeni(arkadas: bool) -> Self {
        Oda { arkadas, ..Default::default() }
    }

    pub fn yay(&mut self, m: Value) {
        self.giden.push((None, m));
    }
    pub fn yolla(&mut self, p: Rol, m: Value) {
        if let Some(t) = &self.telefon[p as usize] {
            self.giden.push((Some(t.kim.clone()), m));
        }
    }

    pub fn uzak_mi(&self, p: Rol) -> bool {
        self.telefon[p as usize].is_some()
    }
    pub fn dolu(&self) -> Vec<Rol> {
        Rol::HEPSI.into_iter().filter(|&r| self.uzak_mi(r) || self.ben == Some(r)).collect()
    }
    pub fn sinir(&self, ayar: &Ayar) -> usize {
        if self.arkadas { 4 } else { ayar.grup }
    }
    fn rolu(&self, kim: &str) -> Option<Rol> {
        Rol::HEPSI.into_iter().find(|&r| self.telefon[r as usize].as_ref().is_some_and(|t| t.kim == kim))
    }

    pub fn lobi_mesaji(&self, ayar: &Ayar) -> Value {
        json!({ "tip": "lobi", "dolu": self.dolu(), "grup": self.sinir(ayar), "mut": ayar.mutasyon, "arkadas": self.arkadas })
    }
    pub fn lobi_yay(&mut self, ayar: &Ayar) {
        let m = self.lobi_mesaji(ayar);
        self.yay(m);
    }

    pub fn basla_mesaji(&self, d: &Durum, ben: Option<Rol>) -> Value {
        let uzak: HashMap<Rol, &str> = Rol::HEPSI.into_iter().filter_map(|r| Some((r, self.telefon[r as usize].as_ref()?.kim.as_str()))).collect();
        let mut m = json!({ "tip": "basla", "S": harita_yaz(d), "A": ayar_yaz(d), "uzak": uzak });
        if let Some(b) = ben {
            m["ben"] = json!(b);
        }
        m
    }

    /// "Tamam" beklemeye başlar. Öğretmen odasında telefonlar beklenmez.
    pub fn gec_baslat(&mut self, k: &str) {
        let kalan = if self.arkadas { self.telefon.iter().flatten().map(|t| t.kim.clone()).collect() } else { HashSet::new() };
        self.gec = Some((k.into(), kalan));
    }
    pub fn gec_kalan(&self) -> usize {
        self.gec.as_ref().map_or(0, |(_, k)| k.len())
    }
    pub fn gec_bitir(&mut self) {
        self.gec = None;
    }

    /// Oda sunucuda kapandı: telefonlar bir daha dönemez.
    pub fn telefonlar_koptu(&mut self) {
        for r in Rol::HEPSI {
            if self.telefon[r as usize].take().is_some() {
                self.olaylar.push(OdaOlayi::Koptu(r));
            }
        }
        if let Some((_, kalan)) = &mut self.gec {
            kalan.clear();
        }
    }

    /// Telefondan ya da sunucudan gelen mesaj. `durum`: oyun başladıysa o anki hâli.
    pub fn isle(&mut self, m: &Value, ayar: &Ayar, durum: Option<&Durum>) {
        let Some(kim) = m["kim"].as_str() else { return };
        let kisi = |s: &str| Some(s.to_string());
        match m["tip"].as_str().unwrap_or("") {
            "katildi" => {
                if let Some((rol, ad)) = self.eski.remove(kim)
                    && !self.dolu().contains(&rol)
                {
                    self.telefon[rol as usize] = Some(Telefon { kim: kim.into(), ad });
                    self.giden.push((kisi(kim), json!({ "tip": "kabul", "rol": rol })));
                    match durum {
                        Some(d) => {
                            let b = self.basla_mesaji(d, Some(rol));
                            self.giden.push((kisi(kim), b));
                            self.olaylar.push(OdaOlayi::Dondu(rol));
                        }
                        None => self.lobi_yay(ayar),
                    }
                    return;
                }
                let l = self.lobi_mesaji(ayar);
                self.giden.push((kisi(kim), l));
            }
            "ayrildi" => {
                if let Some((_, kalan)) = &mut self.gec {
                    kalan.remove(kim);
                }
                let Some(rol) = self.rolu(kim) else { return };
                let t = self.telefon[rol as usize].take().unwrap();
                self.eski.insert(t.kim, (rol, t.ad));
                if durum.is_some() {
                    self.olaylar.push(OdaOlayi::Koptu(rol));
                } else {
                    self.lobi_yay(ayar);
                }
            }
            "lobiiste" if durum.is_none() => {
                let l = self.lobi_mesaji(ayar);
                self.giden.push((kisi(kim), l));
            }
            "rolsec" => {
                let onceki = self.rolu(kim);
                let dolu: Vec<Rol> = self.dolu().into_iter().filter(|&r| Some(r) != onceki).collect();
                let rol = rol_oku(&m["rol"]);
                let ret = if durum.is_some() {
                    Some("Oyun başladı.")
                } else if rol.is_none_or(|r| dolu.contains(&r)) {
                    Some("Bu rolü başka bir grup aldı.")
                } else if onceki.is_none() && dolu.len() >= self.sinir(ayar) {
                    Some("Oda dolu.")
                } else {
                    None
                };
                if let Some(neden) = ret {
                    self.giden.push((kisi(kim), json!({ "tip": "red", "neden": neden })));
                    return;
                }
                let rol = rol.unwrap();
                if let Some(o) = onceki {
                    self.telefon[o as usize] = None;
                }
                let ad: String = m["ad"].as_str().unwrap_or("").trim().chars().take(20).collect();
                self.telefon[rol as usize] = Some(Telefon { kim: kim.into(), ad });
                self.giden.push((kisi(kim), json!({ "tip": "kabul", "rol": rol })));
                self.lobi_yay(ayar);
            }
            "gec" => {
                if let Some((k, kalan)) = &mut self.gec
                    && m["k"] == k.as_str()
                {
                    kalan.remove(kim);
                }
            }
            "cevap" => {
                let (Some(rol), Some(k)) = (self.rolu(kim), m["k"].as_u64()) else { return };
                let sure = m["sure"].as_f64().unwrap_or(0.0).max(0.0) as f32;
                if k < 4 && self.sorulan.contains(&rol) && self.cevap[rol as usize].is_none() {
                    self.cevap[rol as usize] = Some((k as usize, sure));
                }
            }
            "secim" => {
                if let (Some(rol), Some(id)) = (self.rolu(kim), bolge_oku(&m["id"])) {
                    self.secim = Some((rol, id, m["spor"] == true));
                }
            }
            "mutcevap" => {
                if let Some(rol) = self.rolu(kim) {
                    self.mut_cevap = Some((rol, m["evet"] == true));
                }
            }
            _ => {}
        }
    }
}

// ---------- Oyunun hâli ----------

pub fn rol_oku(v: &Value) -> Option<Rol> {
    serde_json::from_value(v.clone()).ok()
}
pub fn bolge_oku(v: &Value) -> Option<Bolge> {
    BOLGELER.iter().position(|b| Some(b.kimlik) == v.as_str())
}
pub fn bolgeler_oku(v: &Value) -> Vec<Bolge> {
    v.as_array().into_iter().flatten().filter_map(bolge_oku).collect()
}
pub fn bolgeler_yaz(l: &[Bolge]) -> Vec<&'static str> {
    l.iter().map(|&i| BOLGELER[i].kimlik).collect()
}
pub fn nokta_oku(v: &Value) -> Option<Nokta> {
    Some((v[0].as_f64()? as f32, v[1].as_f64()? as f32))
}

pub fn harita_yaz(d: &Durum) -> Value {
    let (mut sahip, mut deger, mut odak, mut elendi) = (json!({}), json!({}), json!({}), json!({}));
    for (i, b) in BOLGELER.iter().enumerate() {
        if let Some(p) = d.sahip[i] {
            sahip[b.kimlik] = json!(p);
            deger[b.kimlik] = json!(d.deger[i]);
        }
    }
    for r in Rol::HEPSI {
        if let Some(o) = d.odak[r as usize] {
            odak[r.kimlik()] = json!({ "bolge": BOLGELER[o.bolge].kimlik, "can": o.can });
        }
        if d.elendi[r as usize] {
            elendi[r.kimlik()] = json!(true);
        }
    }
    let faz = if d.faz == Faz::Yayilma { "yayilma" } else { "yerlesme" };
    json!({ "sahip": sahip, "deger": deger, "odak": odak, "elendi": elendi, "faz": faz, "hamle": d.hamle, "oyuncular": d.oyuncular, "tur": d.tur })
}

/// Kurucudan gelen harita. Bozuk alanlar atlanır.
pub fn harita_oku(v: &Value, d: &mut Durum) {
    for (i, b) in BOLGELER.iter().enumerate() {
        d.sahip[i] = rol_oku(&v["sahip"][b.kimlik]);
        d.deger[i] = v["deger"][b.kimlik].as_i64().unwrap_or(0) as i32;
    }
    for r in Rol::HEPSI {
        let o = &v["odak"][r.kimlik()];
        d.odak[r as usize] = bolge_oku(&o["bolge"]).map(|bolge| Odak { bolge, can: o["can"].as_i64().unwrap_or(0) as i32 });
        d.elendi[r as usize] = v["elendi"][r.kimlik()] == true;
    }
    d.faz = if v["faz"] == "yayilma" || v["faz"] == "son" { Faz::Yayilma } else { Faz::Yerlesme };
    d.hamle = v["hamle"].as_u64().unwrap_or(0) as u32;
    d.tur = v["tur"].as_u64().unwrap_or(0) as u32;
    let l: Vec<Rol> = v["oyuncular"].as_array().into_iter().flatten().filter_map(rol_oku).collect();
    if !l.is_empty() {
        d.oyuncular = l;
    }
}

fn ayar_yaz(d: &Durum) -> Value {
    let a = &d.ayar;
    json!({
        "sinif": a.sinif, "zorluk": a.zorluk.map_or(json!("karisik"), |z| json!(z)), "konu": a.konu, "grup": a.grup, "sure": a.sure,
        "savunma": a.savunma, "mutasyon": a.mutasyon, "vucut": if a.uc_boyut { json!("3d") } else { json!(12) }, "oda": 1, "hedef": 4, "kule": KULE, "saldiri": SALDIRI_SINIRI,
        "arkadas": d.oda == OdaTuru::Arkadas, "kurucu": d.kurucu,
    })
}

pub fn ayar_oku(v: &Value) -> Ayar {
    Ayar {
        sinif: v["sinif"].as_array().into_iter().flatten().filter_map(|x| x.as_u64().map(|x| x as u8)).collect(),
        zorluk: serde_json::from_value::<Zorluk>(v["zorluk"].clone()).ok(),
        konu: vec![],
        grup: v["grup"].as_u64().unwrap_or(3) as usize,
        sure: v["sure"].as_f64().unwrap_or(15.0).clamp(3.0, 120.0) as f32,
        savunma: v["savunma"] == true,
        oda: 1,
        mutasyon: v["mutasyon"] == true,
        uc_boyut: v["vucut"] == "3d",
    }
}

// ---------- HTML ----------

/// Metni HTML'e çevirir; rol imi ([`Rol::im`]) HTML sürümünün "(sen)" yer tutucusu olur.
pub fn html(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '&' => s += "&amp;",
            '<' => s += "&lt;",
            '>' => s += "&gt;",
            '"' => s += "&quot;",
            '\'' => s += "&#39;",
            c => match Rol::imden(c) {
                Some(r) => s += &format!(r#"<span data-kim="{}"></span>"#, r.kimlik()),
                None => s.push(c),
            },
        }
    }
    s
}

/// HTML'den düz metin: etiketler atılır, "(sen)" yer tutucusu rol imine döner.
pub fn duz_metin(h: &str) -> String {
    let mut s = String::with_capacity(h.len());
    let mut kalan = h;
    while let Some(c) = kalan.chars().next() {
        if c == '<' {
            let Some(son) = kalan.find('>') else { break };
            let etiket = &kalan[..son];
            if let Some(r) = Rol::HEPSI.into_iter().find(|r| etiket.contains(&format!(r#"data-kim="{}""#, r.kimlik()))) {
                // HTML sürümü içini kendi ekranına göre doldurmuş olabilir ("bu cihaz"); atlanır
                s.push(r.im());
                kalan = kalan.find("</span>").map_or("", |i| &kalan[i + 7..]);
                continue;
            }
            kalan = &kalan[son + 1..];
        } else if c == '&' {
            const KACIS: [(&str, char); 6] = [("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>'), ("&quot;", '"'), ("&#39;", '\''), ("&nbsp;", ' ')];
            match KACIS.iter().find(|(k, _)| kalan.starts_with(k)) {
                Some((k, d)) => {
                    s.push(*d);
                    kalan = &kalan[k.len()..];
                }
                None => {
                    s.push('&');
                    kalan = &kalan[1..];
                }
            }
        } else {
            s.push(c);
            kalan = &kalan[c.len_utf8()..];
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn metin(v: &Value) -> String {
    duz_metin(v.as_str().unwrap_or(""))
}

/// `bas` ile `son` arasındaki ilk parça.
fn arasi<'a>(h: &'a str, bas: &str, son: &str) -> Option<&'a str> {
    let h = &h[h.find(bas)? + bas.len()..];
    Some(&h[..h.find(son)?])
}

fn simge(r: Rol) -> String {
    format!(r#"<svg viewBox="0 0 64 64" aria-hidden="true">{}</svg>"#, rol_svg(r))
}

pub fn karsilasma_html(k: Option<(Rol, Rol)>) -> String {
    k.map_or(String::new(), |(a, b)| format!(r#"<div class="vs">{}<i>ile</i>{}</div>"#, simge(a), simge(b)))
}

pub fn liste_html(l: &[(Rol, String)]) -> String {
    if l.is_empty() {
        return String::new();
    }
    format!("<ul>{}</ul>", l.iter().map(|(r, t)| format!("<li>{}<span>{}</span></li>", simge(*r), html(t))).collect::<String>())
}

/// Duyurunun rol listesi: `<li>simge<span>…</span></li>`.
pub fn liste_oku(h: &str) -> Vec<(Rol, String)> {
    h.split("<li").skip(1).filter_map(|x| {
        let t = duz_metin(&format!("<li{}", x.split("</li>").next()?));
        let rol = t.chars().find_map(Rol::imden).or_else(|| Rol::HEPSI.into_iter().find(|r| t.starts_with(r.ad())))?;
        Some((rol, t))
    }).collect()
}

pub fn sonuc_html(s: &SoruSonucu, sinir: f32) -> String {
    let satirlar: String = s.cevaplar.iter().enumerate().map(|(i, x)| {
        let (sinif, hukum, renk) = match (x.sure, x.dogru) {
            (None, _) => ("x", "Süre doldu", "#c9b8ac"),
            (_, true) => ("y", "Doğru", "#3a9d5d"),
            _ => ("n", "Yanlış", "#d9534f"),
        };
        format!(
            r#"<div class="row"><span class="p">{}</span>{}<span>{}<span data-kim="{}"></span></span><span class="t">{}</span><span class="v {sinif}">{hukum}</span><span class="hiz" aria-hidden="true"><i style="width:{}%;background:{renk};animation-delay:{:.2}s"></i></span></div>"#,
            if x.gecerli() { (i + 1).to_string() } else { String::new() },
            simge(x.rol),
            x.rol.ad(),
            x.rol.kimlik(),
            x.sure.map_or("–".into(), |s| format!("{s:.1} sn")),
            x.sure.map_or(100.0, |s| (s / sinir * 100.0).min(100.0)),
            i as f32 * 0.12,
        )
    }).collect();
    format!(
        r#"<div class="win">{}<div><b>{}</b><span>{}</span></div></div><div class="rows">{satirlar}</div><div class="why"><b>Doğru cevap:</b> {}. {}<small>Kaynak: {}</small></div>"#,
        s.ikon.map_or(String::new(), simge),
        html(&s.baslik),
        html(&s.alt),
        html(&s.dogru_metin),
        html(&s.aciklama),
        html(&s.kaynak),
    )
}

pub fn sonuc_mesaji(s: &SoruSonucu, sinir: f32) -> Value {
    json!({ "tip": "sonuc", "html": sonuc_html(s, sinir), "dogru": s.dogru, "aciklama": s.aciklama, "ikon": s.ikon })
}

/// Kurucunun gönderdiği sonuç kartını yeniden kurar. `secenekler`: sorunun seçenekleri.
pub fn sonuc_oku(m: &Value, secenekler: &[String; 4], arkadas: bool) -> Option<SoruSonucu> {
    let h = m["html"].as_str()?;
    let dogru = m["dogru"].as_u64().filter(|&k| k < 4)? as usize;
    let win = arasi(h, r#"class="win""#, r#"class="rows""#).unwrap_or("");
    let cevaplar: Vec<GrupCevabi> = h.split(r#"class="row""#).skip(1).filter_map(|x| {
        let t = duz_metin(&format!("<div{x}"));
        let rol = t.chars().find_map(Rol::imden).or_else(|| Rol::HEPSI.into_iter().find(|r| t.contains(r.ad())))?;
        let sure = arasi(x, r#"class="t">"#, "<").and_then(|s| s.trim_end_matches(" sn").replace(',', ".").parse().ok());
        Some(GrupCevabi { rol, dogru: x.contains(r#"class="v y""#), sure })
    }).collect();
    let ikon = rol_oku(&m["ikon"]).or_else(|| {
        let b = duz_metin(arasi(win, "<b>", "</b>")?);
        // HTML sürümü simgeyi yalnızca çizim olarak yollar: başlıkta ilk geçen rol alınır
        Rol::HEPSI.into_iter().filter_map(|r| Some((b.find(r.ad())?, r))).min_by_key(|x| x.0).map(|x| x.1)
    });
    Some(SoruSonucu {
        ikon,
        baslik: duz_metin(arasi(win, "<b>", "</b>").unwrap_or("")),
        alt: duz_metin(arasi(win, "<span>", "</div>").unwrap_or("")),
        cevaplar,
        dugme: if arkadas { Some("Devam") } else { None },
        oto: arkadas.then_some(OTO_SONUC),
        dogru,
        dogru_metin: secenekler[dogru].clone(),
        aciklama: metin(&m["aciklama"]),
        kaynak: arasi(h, "<small>Kaynak: ", "</small>").map(duz_metin).unwrap_or_default(),
    })
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn metin_ve_html() {
        let t = format!("Virüs{} & <b>'x'</b>", Rol::Virus.im());
        assert_eq!(duz_metin(&html(&t)), t);
        assert_eq!(duz_metin("Karşılaşma · 1. soru <small style=\"color:red\">0–1</small>"), "Karşılaşma · 1. soru 0–1");
        assert_eq!(duz_metin("a < b"), "a", "kapanmayan etiket takılmaz");
    }

    #[test]
    fn sonuc_gidip_gelir() {
        let s = SoruSonucu {
            ikon: Some(Rol::Mantar),
            baslik: "1. Mantar, 2. Virüs".into(),
            alt: "Bu sırayla <yerleşecekler>.".into(),
            cevaplar: vec![
                GrupCevabi { rol: Rol::Mantar, dogru: true, sure: Some(3.2) },
                GrupCevabi { rol: Rol::Savunma, dogru: false, sure: Some(7.0) },
                GrupCevabi { rol: Rol::Virus, dogru: false, sure: None },
            ],
            dugme: Some("Devam"),
            oto: Some(OTO_SONUC),
            dogru: 2,
            dogru_metin: "c".into(),
            aciklama: "Çünkü \"öyle\".".into(),
            kaynak: "s. 12".into(),
        };
        let secenekler = ["a", "b", "c", "d"].map(String::from);
        assert_eq!(sonuc_oku(&sonuc_mesaji(&s, 15.0), &secenekler, true).unwrap(), s);
    }

    /// HTML sürümünün ürettiği karttan kısaltılmış örnek.
    #[test]
    fn html_surumunun_sonucu_okunur() {
        let h = r#"
    <div class="win"><svg viewBox="0 0 64 64"><path d="M1 1"/></svg><div><b>Virüs 1 – 0 Savunma Hücreleri</b><span>Virüs<span data-kim="virus"> (bu cihaz)</span> doğru bildi; organ el değiştiriyor.</span></div></div>
    <div class="rows"><div class="row"><span class="p">1</span><svg></svg><span>Virüs<span data-kim="virus"></span></span><span class="t">4.1 sn</span><span class="v y">Doğru</span></div><div class="row"><span class="p"></span><svg></svg><span>Savunma Hücreleri<span data-kim="savunma"></span></span><span class="t">–</span><span class="v x">Süre doldu</span></div></div>
    <div class="why"><b>Doğru cevap:</b> a. x<small>Kaynak: Kitap s. 5</small></div>"#;
        let s = sonuc_oku(&json!({"html": h, "dogru": 0, "aciklama": "x"}), &["a", "b", "c", "d"].map(String::from), false).unwrap();
        assert_eq!(s.ikon, Some(Rol::Virus));
        assert_eq!(s.baslik, "Virüs 1 – 0 Savunma Hücreleri");
        assert!(s.alt.contains("doğru bildi") && s.alt.contains(Rol::Virus.im()));
        assert_eq!(s.cevaplar.iter().map(|c| (c.rol, c.dogru, c.sure)).collect::<Vec<_>>(), [(Rol::Virus, true, Some(4.1)), (Rol::Savunma, false, None)]);
        assert_eq!((s.dugme, s.kaynak.as_str()), (None, "Kitap s. 5"));
    }
}
