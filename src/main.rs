// Yayın derlemesinde Windows'ta ayrıca siyah konsol penceresi açılmaz
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result {
    cebimdeki::masaustu()
}

/// Android'de uygulama `lib.rs` içindeki `android_main` ile başlar.
#[cfg(target_os = "android")]
fn main() {}
