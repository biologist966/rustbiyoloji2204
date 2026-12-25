//! Telefona özgü işler: çentik payı, geri hareketi, arka plan, titreşim.
//! Android dışında hepsi boştur.

use crate::arac::YaziTuru;
use eframe::egui::{Context, RawInput};
use eframe::egui::epaint::MarginF32;

/// Ekranın çentik ve sistem çubuklarıyla örtülen kenarları ile çizilecek koyu şeritler.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Kenar {
    /// Ekran pikseli: sol, üst, sağ, alt.
    pub px: [i32; 4],
    /// Eski Android'de sistem simgeleri hep beyazdır; altları koyu boyanır (üst, alt).
    pub koyu: (bool, bool),
}

impl Kenar {
    pub fn pay(&self, piksel_orani: f32) -> MarginF32 {
        let [left, top, right, bottom] = self.px.map(|x| x as f32 / piksel_orani);
        MarginF32 { left, right, top, bottom }
    }
}

/// Arayüzün büyütme oranı. Dar ekran en az 340 birim genişliğe sığdırılır; tablette ve
/// telefon ayarlarında büyük yazı seçenlerde her şey büyür. `en`, `boy`: Android birimi (dp).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn buyutme(en: f32, boy: f32, yazi: f32) -> f32 {
    let tablet = if en.min(boy) >= 600.0 { 1.2 } else { 1.0 };
    (yazi.clamp(1.0, 1.3) * tablet).min(en / 340.0).max(0.6)
}

#[cfg(not(target_os = "android"))]
mod cihaz {
    use super::*;
    pub fn hazirla(_: &Context) {}
    pub fn kenar() -> Kenar {
        Kenar::default()
    }
    pub fn geri_basildi() -> bool {
        false
    }
    pub fn duraklatildi() -> bool {
        false
    }
    pub fn olcek_ayarla(_: &Context, _: &RawInput) {}
    pub fn ekran_acik(_: bool) {}
    pub fn arkaya_al() {}
    pub fn kopyala(_: &str) {}
    /// 3D vücut modeli.
    pub fn model3d() -> Option<std::borrow::Cow<'static, [u8]>> {
        Some(include_bytes!("../android/app/src/main/assets/model3d.bin").into())
    }
    pub fn baglanti_ac(_: &str) {}
    pub fn yazi_iste(_: i32, _: &str, _: &str, _: YaziTuru, _: usize) {}
    pub fn yazi_al(_: i32) -> Option<String> {
        None
    }
}

#[cfg(target_os = "android")]
mod cihaz {
    use super::*;
    use winit::platform::android::activity::AndroidApp;
    use jni::objects::{JObject, JString, JValue};
    use jni::strings::JNIStr;
    use jni::{JavaVM, jni_sig, jni_str};
    use std::ffi::c_void;
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};

    static UYGULAMA: OnceLock<AndroidApp> = OnceLock::new();
    static EKRAN: OnceLock<Context> = OnceLock::new();
    static KENAR: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];
    static YAZI: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0
    static GERI: AtomicBool = AtomicBool::new(false);
    static DURAKLADI: AtomicBool = AtomicBool::new(false);
    static ACIK: AtomicBool = AtomicBool::new(false);
    /// Yazma penceresinden gelen: kutunun kimliği ve yazı.
    static YAZILAN: Mutex<Option<(i32, String)>> = Mutex::new(None);

    pub fn basla(app: &AndroidApp) {
        let _ = UYGULAMA.set(app.clone());
    }

    /// Uygulamanın yalnızca kendisinin okuyabildiği klasörü.
    pub fn klasor() -> Option<PathBuf> {
        UYGULAMA.get()?.internal_data_path()
    }

    /// 3D vücut modeli: APK'da bir kez durur, dört işlemcinin dosyalarına ayrı ayrı gömülmez.
    pub fn model3d() -> Option<std::borrow::Cow<'static, [u8]>> {
        let mut b = vec![];
        UYGULAMA.get()?.asset_manager().open(c"model3d.bin")?.read_to_end(&mut b).ok()?;
        Some(b.into())
    }

    pub fn hazirla(ctx: &Context) {
        let _ = EKRAN.set(ctx.clone());
        // Parmak fareden kaba: biraz kaysa da dokunuş sayılır
        ctx.options_mut(|o| o.input_options.max_click_dist = 10.0);
    }

    pub fn kenar() -> Kenar {
        let surum = AndroidApp::sdk_version();
        Kenar { px: [0, 1, 2, 3].map(|i| KENAR[i].load(Relaxed)), koyu: (surum < 23, surum < 27) }
    }

    pub fn geri_basildi() -> bool {
        GERI.swap(false, Relaxed)
    }

    pub fn duraklatildi() -> bool {
        DURAKLADI.swap(false, Relaxed)
    }

    pub fn olcek_ayarla(ctx: &Context, girdi: &RawInput) {
        let Some(ekran) = girdi.screen_rect else { return };
        // Büyütme değişince ekranın kendi boyu değişmez; hesap ona göre yapılır, kendini beslemez
        let boy = ekran.size() * ctx.zoom_factor();
        let yeni = buyutme(boy.x, boy.y, f32::from_bits(YAZI.load(Relaxed)));
        if boy.x > 0.0 && (yeni - ctx.zoom_factor()).abs() > 0.005 {
            ctx.set_zoom_factor(yeni);
        }
    }

    /// `AnaEtkinlik` içindeki bir yöntemi çağırır. Java tarafı ekran işini kendi iş parçacığına aktarır.
    fn cagir<'a>(ad: &JNIStr, imza: jni::signature::MethodSignature<'a, 'a>, deger: &[JValue]) {
        let Some(app) = UYGULAMA.get() else { return };
        // SAFETY: işaretçiler android-activity'den gelir; etkinlik, süreç bitene kadar geçerlidir
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let sonuc = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let ham = app.activity_as_ptr().cast();
            let etkinlik = unsafe { env.as_cast_raw::<JObject>(&ham)? };
            let r = env.call_method(&*etkinlik, ad, imza, deger).map(|_| ());
            if r.is_err() {
                env.exception_clear();
            }
            r
        });
        if let Err(e) = sonuc {
            eprintln!("{ad:?} çağrılamadı: {e}");
        }
    }

    pub fn ekran_acik(acik: bool) {
        if ACIK.swap(acik, Relaxed) != acik {
            cagir(jni_str!("ekranAcik"), jni_sig!("(Z)V"), &[JValue::Bool(acik)]);
        }
    }
    pub fn arkaya_al() {
        cagir(jni_str!("arkayaAl"), jni_sig!("()V"), &[]);
    }
    pub fn acilamadi() {
        cagir(jni_str!("acilamadi"), jni_sig!("()V"), &[]);
    }
    /// Yazma penceresini açar; sonuç [`yazi_al`] ile alınır.
    pub fn yazi_iste(kimlik: i32, ad: &str, metin: &str, tur: YaziTuru, en_cok: usize) {
        metinli(&[ad, metin], |l| {
            cagir(jni_str!("yaziIste"), jni_sig!("(ILjava/lang/String;Ljava/lang/String;II)V"),
                &[JValue::Int(kimlik), JValue::Object(&l[0]), JValue::Object(&l[1]), JValue::Int(tur as i32), JValue::Int(en_cok as i32)]);
        });
    }
    pub fn kopyala(metin: &str) {
        metinli(&[metin], |l| cagir(jni_str!("kopyala"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&l[0])]));
    }
    /// Adresi tarayıcıda açar.
    pub fn baglanti_ac(adres: &str) {
        metinli(&[adres], |l| cagir(jni_str!("baglantiAc"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&l[0])]));
    }
    pub fn yazi_al(kimlik: i32) -> Option<String> {
        YAZILAN.lock().unwrap().take_if(|x| x.0 == kimlik).map(|x| x.1)
    }
    pub fn titret(ms: i32) {
        cagir(jni_str!("titret"), jni_sig!("(I)V"), &[JValue::Int(ms)]);
    }
    pub fn muzik(acik: bool, seviye: f32) {
        cagir(jni_str!("muzik"), jni_sig!("(ZF)V"), &[JValue::Bool(acik), JValue::Float(seviye)]);
    }
    pub fn efekt(sira: i32) {
        cagir(jni_str!("efekt"), jni_sig!("(I)V"), &[JValue::Int(sira)]);
    }
    pub fn sesler_hazir(klasor: &Path) {
        metinli(&[&klasor.to_string_lossy()], |l| cagir(jni_str!("seslerHazir"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&l[0])]));
    }

    /// Metinleri Java'nın metinlerine çevirip `f`ye verir.
    fn metinli(l: &[&str], f: impl FnOnce(&[JObject])) {
        let Some(app) = UYGULAMA.get() else { return };
        // SAFETY: `cagir` ile aynı
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let l = l.iter().map(|t| env.new_string(t).map(JObject::from)).collect::<Result<Vec<_>, _>>()?;
            f(&l);
            Ok(())
        });
    }

    fn uyandir() {
        if let Some(c) = EKRAN.get() {
            c.request_repaint();
        }
    }

    // ---------- Java'nın çağırdıkları (AnaEtkinlik.java) ----------

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_biologist966_cebimdekibiyolojirust_AnaEtkinlik_ekranBilgisi(
        _: *mut c_void, _: *mut c_void, sol: i32, ust: i32, sag: i32, alt: i32, yazi: f32,
    ) {
        for (yer, x) in KENAR.iter().zip([sol, ust, sag, alt]) {
            yer.store(x.max(0), Relaxed);
        }
        YAZI.store(yazi.to_bits(), Relaxed);
        uyandir();
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_biologist966_cebimdekibiyolojirust_AnaEtkinlik_geri(_: *mut c_void, _: *mut c_void) {
        GERI.store(true, Relaxed);
        uyandir();
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_biologist966_cebimdekibiyolojirust_AnaEtkinlik_yaziGeldi<'a>(
        mut env: jni::EnvUnowned<'a>, _: *mut c_void, kimlik: i32, metin: JString<'a>,
    ) {
        env.with_env(|env| -> jni::errors::Result<()> {
            *YAZILAN.lock().unwrap() = Some((kimlik, metin.try_to_string(env)?));
            Ok(())
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
        uyandir();
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_biologist966_cebimdekibiyolojirust_AnaEtkinlik_durum(_: *mut c_void, _: *mut c_void, onde: bool) {
        if !onde {
            DURAKLADI.store(true, Relaxed);
        }
        uyandir();
    }
}

pub use cihaz::*;

#[cfg(test)]
mod testler {
    use super::buyutme;

    #[test]
    fn her_ekrana_sigar() {
        assert_eq!(buyutme(360.0, 800.0, 1.0), 1.0);
        assert!(buyutme(320.0, 480.0, 1.0) < 0.95, "küçük ekranda küçülür");
        assert!(buyutme(360.0, 740.0, 1.3) < 1.07, "büyük yazı da taşırmaz");
        assert_eq!(buyutme(800.0, 1280.0, 1.0), 1.2);
        for en in [240.0, 320.0, 360.0, 411.0, 600.0, 1280.0] {
            for yazi in [0.85, 1.0, 2.0] {
                assert!(en / buyutme(en, 700.0, yazi) >= 339.0, "{en} {yazi}");
            }
        }
    }
}
