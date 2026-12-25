//! Windows .exe dosyasına simge ve sürüm bilgisi ekler.
fn main() {
    println!("cargo:rerun-if-changed=varlik/simge.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("varlik/simge.ico").set("ProductName", "Cebimdeki Biyoloji").set("FileDescription", "Cebimdeki Biyoloji");
        r.compile().expect("Windows kaynakları derlenemedi");
    }
}
