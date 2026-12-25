//! Müzik ve ses efektleri. Hepsi kodla üretilir; ses dosyası yoktur.

const SR: u32 = 22050;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tur {
    Dogru,
    Yanlis,
    Yerles,
    Vurus,
    Tik,
    Sira,
    Kazan,
}

impl Tur {
    #[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
    const HEPSI: [Tur; 7] = [Tur::Dogru, Tur::Yanlis, Tur::Yerles, Tur::Vurus, Tur::Tik, Tur::Sira, Tur::Kazan];
}

#[derive(Clone, Copy)]
enum Dalga {
    Sinus,
    Ucgen,
    Kare,
}

struct Kayit(Vec<f32>);

impl Kayit {
    fn yeni(sure: f32) -> Self {
        Kayit(vec![0.0; (sure * SR as f32).ceil() as usize])
    }

    /// `m`: MIDI nota numarası. Ses hızla açılır, üstel olarak söner.
    fn nota(&mut self, m: i32, t: f32, sure: f32, dalga: Dalga, guc: f32) -> &mut Self {
        let hz = 440.0 * 2f32.powf((m - 69) as f32 / 12.0);
        let bas = (t * SR as f32) as usize;
        for i in 0..(sure * SR as f32) as usize {
            let Some(o) = self.0.get_mut(bas + i) else { break };
            let s = i as f32 / SR as f32;
            let faz = (s * hz).fract();
            let y = match dalga {
                Dalga::Sinus => (faz * std::f32::consts::TAU).sin(),
                Dalga::Ucgen => 1.0 - 4.0 * ((faz + 0.25).fract() - 0.5).abs(),
                Dalga::Kare => if faz < 0.5 { 1.0 } else { -1.0 },
            };
            const ACILIS: f32 = 0.015;
            let zarf = if s < ACILIS { guc * s / ACILIS } else { guc * (1e-4 / guc).powf((s - ACILIS) / (sure - ACILIS)) };
            *o += y * zarf;
        }
        self
    }

    fn zil(&mut self, t: f32, guc: f32) {
        let (bas, n) = ((t * SR as f32) as usize, SR as usize / 20);
        let mut tohum = 0x9E37_79B9u32 ^ bas as u32;
        let mut onceki = 0.0;
        for i in 0..n {
            let Some(o) = self.0.get_mut(bas + i) else { break };
            tohum = tohum.wrapping_mul(1664525).wrapping_add(1013904223);
            let g = (tohum >> 16) as f32 / 32768.0 - 1.0;
            *o += (g - onceki) * 0.5 * guc * (1.0 - i as f32 / n as f32);
            onceki = g;
        }
    }

    fn bitir(mut self, ana: f32) -> Vec<f32> {
        self.0.iter_mut().for_each(|x| *x = (*x * ana).clamp(-1.0, 1.0));
        self.0
    }
}

/// 16 ölçü, dakikada 96 vuruş; Do majör, ikinci yarıda melodi. Döngü olarak çalınır.
fn muzik_uret() -> Vec<f32> {
    const SEKIZLIK: f32 = 60.0 / 96.0 / 2.0;
    const AKOR: [[i32; 3]; 4] = [[60, 64, 67], [57, 60, 64], [53, 57, 60], [55, 59, 62]];
    const DESEN: [usize; 8] = [0, 1, 2, 1, 2, 1, 0, 2];
    const MELODI: [i32; 32] = [
        76, 74, 72, 74, 76, 76, 76, 0, 74, 74, 74, 0, 76, 79, 79, 0, 76, 74, 72, 74, 76, 76, 76, 76, 74, 74, 76, 74, 72, 0, 0, 0,
    ];
    let mut k = Kayit::yeni(16.0 * 8.0 * SEKIZLIK);
    for i in 0..16 * 8 {
        let (t, olcu, ic) = (i as f32 * SEKIZLIK, i / 8, i % 8);
        let akor = AKOR[olcu % 4];
        k.nota(akor[DESEN[ic]] + 12, t, 0.34, Dalga::Ucgen, 0.14);
        if ic % 4 == 0 {
            k.nota(akor[0] - 12, t, 0.55, Dalga::Sinus, 0.26);
        }
        if ic % 2 == 1 {
            k.zil(t, 0.05);
        } else if olcu >= 8 {
            let m = MELODI[((olcu - 8) * 4 + ic / 2) % 32];
            if m > 0 {
                k.nota(m, t, SEKIZLIK * 1.9, Dalga::Sinus, 0.11);
            }
        }
    }
    k.bitir(0.55)
}

fn efekt_uret(t: Tur) -> Vec<f32> {
    use Dalga::*;
    let mut k = Kayit::yeni(match t {
        Tur::Tik => 0.12,
        Tur::Yanlis => 0.6,
        Tur::Yerles => 0.8,
        Tur::Kazan => 1.8,
        _ => 0.5,
    });
    match t {
        Tur::Dogru => { k.nota(72, 0.0, 0.2, Ucgen, 0.5).nota(79, 0.1, 0.35, Ucgen, 0.5); }
        Tur::Yanlis => { k.nota(50, 0.0, 0.35, Kare, 0.12).nota(46, 0.14, 0.4, Kare, 0.1); }
        Tur::Yerles => for (i, m) in [67, 71, 74, 79, 83].into_iter().enumerate() {
            k.nota(m, i as f32 * 0.06, 0.35, Ucgen, 0.32);
        },
        Tur::Vurus => { k.nota(40, 0.0, 0.3, Sinus, 0.6).nota(52, 0.0, 0.15, Kare, 0.08); }
        Tur::Tik => { k.nota(88, 0.0, 0.07, Sinus, 0.35); }
        Tur::Sira => { k.nota(79, 0.0, 0.15, Ucgen, 0.35).nota(84, 0.09, 0.3, Ucgen, 0.35); }
        Tur::Kazan => {
            for (i, m) in [60, 64, 67, 72].into_iter().enumerate() {
                k.nota(m, i as f32 * 0.12, 0.3, Ucgen, 0.4);
            }
            for m in [72, 76, 79, 84] {
                k.nota(m, 0.55, 1.1, Ucgen, 0.22);
            }
            k.nota(48, 0.55, 1.1, Sinus, 0.4);
        }
    }
    k.bitir(0.7)
}

pub use cikis::Ses;

/// Bilgisayar: ses kartına doğrudan yazar. Ses aygıtı yoksa oyun sessiz çalışır.
#[cfg(not(target_os = "android"))]
mod cikis {
    use super::*;
    use crate::kayit::SesAyari;
    use rodio::buffer::SamplesBuffer;
    use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, Source};
    use std::num::NonZero;
    use std::sync::mpsc::{Receiver, channel};

    fn kaynak(veri: Vec<f32>) -> SamplesBuffer {
        SamplesBuffer::new(NonZero::<u16>::MIN, NonZero::new(SR).unwrap(), veri)
    }

    pub struct Ses {
        akis: Option<MixerDeviceSink>,
        muzik: Option<Player>,
        uretilen: Receiver<Vec<f32>>,
        efekt_acik: bool,
    }

    impl Ses {
        pub fn yeni() -> Self {
            let akis = DeviceSinkBuilder::open_default_sink().ok().map(|mut a| {
                a.log_on_drop(false);
                a
            });
            // Müzik arka planda üretilir, açılış beklemez
            let (gonder, uretilen) = channel();
            if akis.is_some() {
                std::thread::spawn(move || gonder.send(muzik_uret()));
            }
            Ses { akis, muzik: None, uretilen, efekt_acik: true }
        }

        /// Her karede çağrılır: hazır olan müziği başlatır, ayarları uygular.
        pub fn guncelle(&mut self, a: &SesAyari) {
            self.efekt_acik = a.efekt;
            if let (Some(akis), Ok(veri)) = (&self.akis, self.uretilen.try_recv()) {
                let s = Player::connect_new(akis.mixer());
                s.append(kaynak(veri).repeat_infinite());
                self.muzik = Some(s);
            }
            if let Some(m) = &self.muzik {
                m.set_volume(a.seviye);
                if a.muzik { m.play() } else { m.pause() }
            }
        }

        pub fn cal(&self, t: Tur) {
            if let (true, Some(akis)) = (self.efekt_acik, &self.akis) {
                akis.mixer().add(kaynak(efekt_uret(t)).amplify(0.8));
            }
        }
    }
}

/// Android: sesler bir kez dosyaya yazılır, telefonun kendi oynatıcısı çalar (`AnaEtkinlik.java`).
/// Böylece eski telefonlarda da çalışır ve arama gelince susar.
#[cfg(target_os = "android")]
mod cikis {
    use super::*;
    use crate::kayit::SesAyari;
    use crate::telefon;
    use std::path::Path;

    /// Üretilen sesler değişirse artırılır; eski dosyalar yeniden yazılır.
    const SURUM: &str = "ses-1";

    fn dosyalari_yaz(klasor: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(klasor)?;
        let yaz = |ad: String, uret: &dyn Fn() -> Vec<f32>| -> std::io::Result<()> {
            let yol = klasor.join(ad);
            if !yol.exists() {
                // Yarım kalan dosya hazır sanılmasın: önce geçici ada yazılır
                let gecici = yol.with_extension("tmp");
                std::fs::write(&gecici, wav(&uret()))?;
                std::fs::rename(gecici, yol)?;
            }
            Ok(())
        };
        for (i, t) in Tur::HEPSI.into_iter().enumerate() {
            yaz(format!("{i}.wav"), &|| efekt_uret(t))?;
        }
        yaz("muzik.wav".into(), &muzik_uret)
    }

    pub struct Ses {
        ayar: Option<SesAyari>,
    }

    impl Ses {
        pub fn yeni() -> Self {
            std::thread::spawn(|| {
                let Some(k) = telefon::klasor().map(|k| k.join(SURUM)) else { return };
                match dosyalari_yaz(&k) {
                    Ok(()) => telefon::sesler_hazir(&k),
                    Err(e) => eprintln!("Sesler yazılamadı: {e}"),
                }
            });
            Ses { ayar: None }
        }

        pub fn guncelle(&mut self, a: &SesAyari) {
            if self.ayar.as_ref() != Some(a) {
                telefon::muzik(a.muzik, a.seviye);
                self.ayar = Some(a.clone());
            }
        }

        pub fn cal(&self, t: Tur) {
            let Some(a) = &self.ayar else { return };
            if a.efekt {
                telefon::efekt(t as i32);
            }
            if a.titresim {
                match t {
                    Tur::Dogru => telefon::titret(15),
                    Tur::Yanlis => telefon::titret(45),
                    Tur::Sira => telefon::titret(25),
                    _ => {}
                }
            }
        }
    }
}

/// Tek kanallı, 16 bitlik WAV dosyası.
#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
fn wav(veri: &[f32]) -> Vec<u8> {
    let n = veri.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + n as usize);
    w.extend(b"RIFF");
    w.extend((36 + n).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes()); // PCM
    w.extend(1u16.to_le_bytes()); // kanal
    w.extend(SR.to_le_bytes());
    w.extend((SR * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(n.to_le_bytes());
    w.extend(veri.iter().flat_map(|x| ((x * 32767.0) as i16).to_le_bytes()));
    w
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn sesler_duyulur_ve_kirpilmaz() {
        let mut hepsi = vec![muzik_uret()];
        hepsi.extend(Tur::HEPSI.map(efekt_uret));
        for s in hepsi {
            let tepe = s.iter().fold(0f32, |a, x| a.max(x.abs()));
            assert!(tepe > 0.02 && tepe < 1.0, "{tepe}");
        }
    }

    #[test]
    fn wav_dosyasi() {
        // Android'de dosya sırası ile `t as i32` aynı olmalı
        assert!(Tur::HEPSI.iter().enumerate().all(|(i, t)| i as i32 == *t as i32));
        let w = wav(&[0.0, 1.0, -1.0]);
        assert_eq!(w.len(), 50);
        assert_eq!((&w[..4], &w[8..16], &w[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
        assert_eq!(w[46..], [0xff, 0x7f, 0x01, 0x80]);
    }
}
