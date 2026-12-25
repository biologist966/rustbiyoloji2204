//! Cebimdeki Biyoloji: Rust sürümü.

// Yayın derlemesinde Windows'ta ayrıca siyah konsol penceresi açılmaz
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod arac;
mod beden;
mod cizim;
mod kayit;
mod masa;
mod oyun;
mod ses;
mod sorular;
mod uygulama;

use eframe::egui;

fn main() -> eframe::Result {
    let simge = eframe::icon_data::from_png_bytes(include_bytes!("../varlik/simge.png")).expect("gömülü simge bozuk");
    let secenekler = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Cebimdeki Biyoloji")
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([360.0, 560.0])
            .with_icon(simge),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("cebimdeki-biyoloji-rust", secenekler, Box::new(|cc| Ok(Box::new(uygulama::Uygulama::yeni(cc)))))
}
