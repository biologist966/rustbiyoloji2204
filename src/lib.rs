//! Cebimdeki Biyoloji: Rust sürümü. Bilgisayar ve Android aynı kodu kullanır.

mod ag;
mod ana;
mod arac;
mod beden;
mod cizim;
mod coklu;
mod gemini;
mod guncel;
mod hesap;
mod kayit;
mod lobi;
mod masa;
mod oda;
mod ogrenme;
mod oyun;
mod rapor;
mod sekil;
mod ses;
mod sorular;
mod sorularim;
mod telefon;
mod uc;
mod uygulama;

use eframe::NativeOptions;

fn calistir(secenekler: NativeOptions) -> eframe::Result {
    eframe::run_native("cebimdeki-biyoloji-rust", secenekler, Box::new(|cc| Ok(Box::new(uygulama::Uygulama::yeni(cc)))))
}

#[cfg(not(target_os = "android"))]
pub fn masaustu() -> eframe::Result {
    let simge = eframe::icon_data::from_png_bytes(include_bytes!("../varlik/simge.png")).expect("gömülü simge bozuk");
    calistir(NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Cebimdeki Biyoloji")
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([360.0, 560.0])
            .with_icon(simge),
        centered: true,
        ..Default::default()
    })
}

/// Android'de başlangıç noktası; `AnaEtkinlik` açılınca ayrı bir iş parçacığında çağrılır.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    telefon::basla(&app);
    if let Err(e) = calistir(NativeOptions { android_app: Some(app), ..Default::default() }) {
        eprintln!("Ekran açılamadı: {e}");
        telefon::acilamadi();
        return;
    }
    // Olay döngüsü aynı süreçte ikinci kez kurulamaz: uygulama yeniden açılınca temiz süreç gerekir
    std::process::exit(0);
}
