// Yayın derlemesinde Windows'ta ayrıca siyah konsol penceresi açılmaz
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result {
    let sonuc = cebimdeki::masaustu();
    #[cfg(windows)]
    if let Err(e) = &sonuc {
        uyar(&format!("Oyun bu bilgisayarda açılamadı.\n\nEkran kartının OpenGL 2.0 ya da yenisini desteklemesi gerekir. Ekran kartı sürücüsünü güncelleyip tekrar dene.\n\nAyrıntı: {e}"));
    }
    sonuc
}

/// Pencere açılamadıysa neden açılmadığı sessizce geçilmez.
#[cfg(windows)]
fn uyar(metin: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(pencere: *mut core::ffi::c_void, metin: *const u16, baslik: *const u16, tur: u32) -> i32;
    }
    let genis = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (metin, baslik) = (genis(metin), genis("Cebimdeki Biyoloji"));
    const MB_ICONERROR: u32 = 0x10;
    // İki yazı da sıfırla biter ve çağrı bitene kadar yaşar
    unsafe { MessageBoxW(core::ptr::null_mut(), metin.as_ptr(), baslik.as_ptr(), MB_ICONERROR) };
}

/// Android'de uygulama `lib.rs` içindeki `android_main` ile başlar.
#[cfg(target_os = "android")]
fn main() {}
