//! 3D vücut: sürükleyerek çevrilir, organa dokunarak seçilir. Kendi küçük OpenGL çizicisi.
//!
//! Vücut ayrı bir dokuya çizilir; ekran değişmedikçe yeniden çizilmez. Organların o anki yerleri
//! [`Bakis::yer`] ile 360×640'lık haritaya izdüşürülür: işaretler ve efektler vücutla birlikte döner.

use crate::beden::{BOLGE_SAYISI, Bolge, Nokta, Rol};
use crate::cizim::{HARITA_BOY, HARITA_EN};
use crate::sekil::{self, ATAR, DERI, KEMIK, PARCA, Sekil, TOPLAR, V3};
use eframe::egui::{Context, TextureId, Vec2};
use eframe::egui_glow::ShaderVersion;
use eframe::glow::{self, HasContext};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// Sütun öncelikli 4×4 matris.
type M4 = [f32; 16];

const FOV: f32 = 30.0 * std::f32::consts::PI / 180.0;
const KAMERA: f32 = 12.0;
const ORAN: f32 = HARITA_EN / HARITA_BOY;

/// Kemikler görünsün diye yarı saydam çizilen bölgeler: kollar ve bacaklar.
const fn saydam(id: Bolge) -> bool {
    matches!(id, 2 | 3 | 10 | 11)
}

const DOGAL: [u32; BOLGE_SAYISI] = [0xeaa9b5, 0xe88f86, 0xb9524a, 0xb9524a, 0xe7a0a8, 0xc3283a, 0x8f3a2c, 0xe5967f, 0x9c3d45, 0xe9a291, 0xb9524a, 0xb9524a];

/// Seçim sırasında vücut parçalarına ayrılır; önden bakınca parçalar birbirinin üstüne binmez.
/// Kalp yerinde durur, akciğer arkaya kayıp onu açar; böbrekler öne, bağırsak arkaya gider.
const DAGIL: [V3; BOLGE_SAYISI] = [
    [0., 0.88, 0.], [0., 0.58, 0.55], [-0.85, 0.14, 0.], [0.85, 0.14, 0.], [0., 0.74, -0.35], [0.; 3],
    [-0.82, 0.08, 0.45], [0.86, -0.06, 0.45], [0., 0., 1.], [0., 0., -0.7], [-0.42, -1., 0.], [0.42, -1., 0.],
];

/// Hangi katmanlar görünsün; cihazda hatırlanır.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Katman {
    pub kemik: bool,
    pub damar: bool,
}

impl Default for Katman {
    fn default() -> Self {
        Katman { kemik: true, damar: true }
    }
}

/// Bir haritanın görünüşü. Çoklu odada her odanınki ayrıdır.
pub struct Bakis {
    /// Çizimin gideceği doku; aynı anda görünen haritaların sayıları farklı olmalı.
    yuva: usize,
    aci: f32,
    egim: f32,
    /// Dağılma: başladığı yer, gideceği yer ve başladığı an.
    dag: (f32, f32, f64),
    dag_e: f32,
    /// ⟲ ⟳ düğmeleri: başladığı açı, varacağı açı ve başladığı an.
    don: Option<(f32, f32, f64)>,
    kayma: [V3; BOLGE_SAYISI],
    yer: [Nokta; BOLGE_SAYISI],
    son: Option<(Boya, f32, f32, (i32, i32), bool, Katman)>,
    son_cizim: f64,
    pub surukleniyor: bool,
    /// Bir kez çevrildi: ipucu gerekmez.
    pub cevrildi: bool,
}

/// Organların o anki renkleri.
#[derive(Clone, Default, PartialEq)]
pub struct Boya {
    pub sahip: [Option<Rol>; BOLGE_SAYISI],
    pub sec: Vec<Bolge>,
    /// Kısa parıltı (0-1).
    pub parla: Option<(Bolge, f32)>,
    /// El değiştiren bölge, yeni sahibi ve ne kadarının boyandığı (0-1).
    pub gecis: Option<(Bolge, Rol, f32)>,
}

struct Parca {
    nokta: glow::Buffer,
    sira: Option<glow::Buffer>,
    adet: i32,
}

/// Bir görünüşün çizildiği doku.
struct Hedef {
    doku: glow::Texture,
    kimlik: Option<TextureId>,
    cerceve: glow::Framebuffer,
    derinlik: glow::Renderbuffer,
    /// Kenar yumuşatma için çok örnekli ara yüzey.
    ornekli: Option<(glow::Framebuffer, glow::Renderbuffer)>,
    boy: (i32, i32),
}

struct Yer {
    p: u32,
    n: u32,
    mvp: Option<glow::UniformLocation>,
    mv: Option<glow::UniformLocation>,
    kay: Option<glow::UniformLocation>,
    renk: Option<glow::UniformLocation>,
    saydam: Option<glow::UniformLocation>,
    parla: Option<glow::UniformLocation>,
    kenar: Option<glow::UniformLocation>,
}

#[derive(Default)]
enum Yukleme {
    #[default]
    Yok,
    Suruyor(Receiver<Option<Sekil>>),
    Hazir(Box<Sekil>, Box<[Vec<Parca>; PARCA]>),
    Olmadi,
}

/// Cihaz yavaş kalırsa çözünürlük basamak basamak düşer, yetmezse basit şekillere geçilir.
struct Kalite {
    /// Ekran birimi başına en çok kaç piksel.
    en_cok: f32,
    sade: bool,
    yavas: u32,
    son: f64,
}

pub struct Uc {
    gl: Arc<glow::Context>,
    program: glow::Program,
    yer: Yer,
    vao: Option<glow::VertexArray>,
    /// Bütün çerçeveyi örten üçgen.
    ortu: Parca,
    /// Kenar yumuşatma örneği; desteklenmiyorsa 0.
    ornek: i32,
    model: Yukleme,
    basit: Yukleme,
    hedef: Vec<Option<Hedef>>,
    kalite: Kalite,
    hafif: bool,
    pub katman: Katman,
}

fn carp(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|n| (0..4).map(|x| a[x * 4 + n % 4] * b[n / 4 * 4 + x]).sum())
}
fn uygula(m: &M4, p: V3) -> [f32; 4] {
    std::array::from_fn(|i| m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i])
}
fn perspektif(yakin: f32, uzak: f32) -> M4 {
    let t = 1.0 / (FOV / 2.0).tan();
    let d = yakin - uzak;
    [t / ORAN, 0., 0., 0., 0., t, 0., 0., 0., 0., (uzak + yakin) / d, -1., 0., 0., 2. * uzak * yakin / d, 0.]
}
fn don_y(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    [c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.]
}
fn don_x(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    [1., 0., 0., 0., 0., c, s, 0., 0., -s, c, 0., 0., 0., 0., 1.]
}
fn tasi(x: f32, y: f32, z: f32) -> M4 {
    [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., x, y, z, 1.]
}
fn renk(h: u32) -> V3 {
    [16, 8, 0].map(|k| (h >> k & 0xff) as f32 / 255.0)
}
fn karis(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

impl Bakis {
    pub fn yeni(yuva: usize) -> Self {
        Bakis {
            yuva,
            aci: 0.45,
            egim: 0.06,
            dag: (0., 0., 0.),
            dag_e: 0.0,
            don: None,
            kayma: [[0.; 3]; BOLGE_SAYISI],
            yer: std::array::from_fn(|i| crate::beden::BOLGELER[i].merkez),
            son: None,
            son_cizim: f64::NEG_INFINITY,
            surukleniyor: false,
            cevrildi: false,
        }
    }

    /// Bölge merkezinin haritadaki (360×640) o anki yeri.
    pub fn yer(&self, id: Bolge) -> Nokta {
        self.yer[id]
    }

    pub fn cevir(&mut self, d: Vec2) {
        self.don = None;
        self.aci += d.x * 0.011;
        self.egim = (self.egim + d.y * 0.006).clamp(-0.45, 0.45);
        self.cevrildi = true;
    }

    /// Yumuşakça döndürür (radyan).
    pub fn dondur(&mut self, fark: f32, t: f64) {
        self.don = Some((self.aci, self.don.map_or(self.aci, |d| d.1) + fark, t));
    }

    fn kamera(&self) -> f32 {
        // Dağılınca kamera geri çekilir, parçalar ekrana sığar
        KAMERA * (1.0 + 0.32 * self.dag_e.clamp(0.0, 1.0))
    }

    /// Zamanla değişenleri ilerletir; hareket sürüyorsa `true`.
    fn ilerlet(&mut self, t: f64, dagit: bool) -> bool {
        let hedef = if dagit { 1.0 } else { 0.0 };
        if self.dag.1 != hedef {
            self.dag = (self.dag_e, hedef, t);
        }
        let k = ((t - self.dag.2) / if dagit { 0.75 } else { 0.6 }).clamp(0.0, 1.0) as f32;
        // Açılırken hafif taşıp geri gelir, kapanırken yumuşakça toplanır
        let e = if dagit {
            1.0 + 2.2 * (k - 1.0).powi(3) + 1.2 * (k - 1.0).powi(2)
        } else if k < 0.5 {
            4.0 * k.powi(3)
        } else {
            1.0 - (2.0 - 2.0 * k).powi(3) / 2.0
        };
        self.dag_e = self.dag.0 + (hedef - self.dag.0) * e;
        if let Some((bas, son, t0)) = self.don {
            let p = ((t - t0) / 0.45).clamp(0.0, 1.0) as f32;
            self.aci = bas + (son - bas) * (1.0 - (1.0 - p).powi(3));
            if p == 1.0 {
                self.don = None;
            }
        }
        for (i, (k, v)) in self.kayma.iter_mut().zip(DAGIL).enumerate() {
            *k = v.map(|x| x * self.dag_e);
            if v != [0.0; 3] && self.dag_e > 0.0 {
                // Dağılmışken her parça hafifçe süzülür
                k[1] += (t / 0.7 + i as f64 * 1.7).sin() as f32 * 0.035 * self.dag_e.min(1.0);
            }
        }
        k < 1.0 || self.don.is_some()
    }

    fn matrisler(&self) -> (M4, M4) {
        let mv = carp(&tasi(0., -0.02, -self.kamera()), &carp(&don_x(self.egim), &don_y(self.aci)));
        (mv, carp(&perspektif(1., 40.), &mv))
    }

    /// Haritadaki noktadan (360×640) geçen ışın: başlangıcı ve yönü, vücudun koordinatlarında.
    fn isin(&self, x: f32, y: f32) -> (V3, V3) {
        let t = (FOV / 2.0).tan();
        let ters = |v: V3| {
            let m = carp(&don_y(-self.aci), &don_x(-self.egim));
            let [a, b, c, _] = uygula(&m, v);
            [a, b, c]
        };
        let yon = [(x / (HARITA_EN / 2.0) - 1.0) * t * ORAN, (1.0 - y / (HARITA_BOY / 2.0)) * t, -1.0];
        (ters([0., 0.02, self.kamera()]), sekil::birim(ters(yon)))
    }

    fn izdusur(&mut self, mvp: &M4, merkez: &[V3; BOLGE_SAYISI]) {
        self.yer = std::array::from_fn(|i| {
            let (m, k) = (merkez[i], self.kayma[i]);
            let c = uygula(mvp, [m[0] + k[0], m[1] + k[1], m[2] + k[2]]);
            ((c[0] / c[3] + 1.0) * HARITA_EN / 2.0, (1.0 - c[1] / c[3]) * HARITA_BOY / 2.0)
        });
    }
}

impl Boya {
    fn renk(&self, id: Bolge) -> V3 {
        let dogal = renk(DOGAL[id]);
        let rolun = |r: Rol| karis(dogal, renk(r.renk().0), 0.9);
        let mut c = self.sahip[id].map_or(dogal, rolun);
        if let Some((i, r, p)) = self.gecis
            && i == id
        {
            c = karis(c, rolun(r), p.clamp(0.0, 1.0));
        }
        // Seçilemeyen bölgeler yalnızca biraz kararır; grup rengi seçerken de tanınır
        if !self.sec.is_empty() && !self.sec.contains(&id) {
            c = c.map(|v| v * 0.72 + 0.06);
        }
        c
    }

    fn parlaklik(&self, id: Bolge, t: f64) -> f32 {
        let sec = if self.sec.contains(&id) { 0.18 + 0.18 * (t / 0.16).sin() as f32 } else { 0.0 };
        let parla = self.parla.filter(|p| p.0 == id).map_or(0.0, |p| 0.55 * (p.1 * std::f32::consts::PI).sin());
        sec.max(parla)
    }
}

impl Yukleme {
    fn baslat(&mut self, ctx: &Context, f: impl FnOnce() -> Option<Sekil> + Send + 'static) {
        if let Yukleme::Yok = self {
            let (g, al) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = g.send(f());
                ctx.request_repaint();
            });
            *self = Yukleme::Suruyor(al);
        }
    }
}

const VS: &str = "IN vec3 p; IN vec3 n; uniform mat4 mvp; uniform mat4 mv; uniform vec3 kay; OUT vec3 vn; OUT vec3 vp;
void main() { vec3 w = p + kay; vp = (mv * vec4(w, 1.)).xyz; vn = normalize((mv * vec4(n, 0.)).xyz); gl_Position = mvp * vec4(w, 1.); }";

const FS: &str = "VAR vec3 vn; VAR vec3 vp; uniform vec3 renk; uniform float saydam; uniform float parla; uniform float kenar;
void main() {
  vec3 N = normalize(vn), V = normalize(-vp); if (dot(N, V) < 0.) N = -N;
  vec3 L = normalize(vec3(-.45, .6, .75)), h = normalize(L + V);
  float d = max(dot(N, L), 0.), rim = pow(1. - max(dot(N, V), 0.), 2.), sp = pow(max(dot(N, h), 0.), 30.) * .3;
  vec3 c = mix(renk * (.5 + .6 * d) + sp + rim * vec3(.05, .07, .1), vec3(1.), parla);
  SONUC = vec4(c, saydam < 1. ? min(1., saydam + rim * kenar) : 1.);
}";

/// SAFETY notu: bu dosyadaki `unsafe` bloklar OpenGL çağrılarıdır. Çizim yalnızca arayüzün iş
/// parçacığında, eframe'in bağlamı etkinken yapılır; verilen boylar dizilerin gerçek boylarıdır.
fn baytlar<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: yalnızca f32 ve u16 dizileriyle çağrılır; bunların her baytı geçerlidir
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), size_of_val(v)) }
}

impl Uc {
    /// Ekran kartı 3D çizemiyorsa `None`: oyun 2D vücutla sürer.
    pub fn yeni(gl: Arc<glow::Context>, hafif: bool, katman: Katman) -> Option<Self> {
        let surum = ShaderVersion::get(&gl);
        let yeni = surum.is_new_shader_interface();
        let bas = format!("{}\n{}", surum.version_declaration(), if surum.is_embedded() { "precision mediump float;\n" } else { "" });
        let vs = format!("{bas}{}", VS.replace("IN ", if yeni { "in " } else { "attribute " }).replace("OUT ", if yeni { "out " } else { "varying " }));
        let fs = format!("{bas}{}{}", if yeni { "out vec4 renk_cikis;\n" } else { "" }, FS.replace("VAR ", if yeni { "in " } else { "varying " }).replace("SONUC", if yeni { "renk_cikis" } else { "gl_FragColor" }));
        unsafe {
            let program = gl.create_program().ok()?;
            for (tur, kaynak) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
                let s = gl.create_shader(tur).ok()?;
                gl.shader_source(s, &kaynak);
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    eprintln!("3D çizici derlenemedi: {}", gl.get_shader_info_log(s));
                    return None;
                }
                gl.attach_shader(program, s);
                gl.delete_shader(s);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                eprintln!("3D çizici bağlanamadı: {}", gl.get_program_info_log(program));
                return None;
            }
            let u = |ad| gl.get_uniform_location(program, ad);
            let yer = Yer {
                p: gl.get_attrib_location(program, "p")?,
                n: gl.get_attrib_location(program, "n")?,
                mvp: u("mvp"), mv: u("mv"), kay: u("kay"), renk: u("renk"), saydam: u("saydam"), parla: u("parla"), kenar: u("kenar"),
            };
            let v = gl.version();
            let ornek = if v.major >= 3 { gl.get_parameter_i32(glow::MAX_SAMPLES).min(4) } else { 0 };
            let vao = if v.major >= 3 { gl.create_vertex_array().ok() } else { None };
            let ortu = Parca::yeni(&gl, &sekil::Ag::yeni(vec![[-1., -1., 0., 0., 0., 1.], [3., -1., 0., 0., 0., 1.], [-1., 3., 0., 0., 0., 1.]], vec![]));
            Some(Uc { ortu, program, yer, vao, ornek, model: Yukleme::Yok, basit: Yukleme::Yok, hedef: vec![], kalite: Kalite::yeni(hafif), hafif, katman, gl })
        }
    }

    /// Her karenin başında çağrılır: yeni dokular arayüze tanıtılır.
    pub fn dokulari_tanit(&mut self, kare: &mut eframe::Frame) {
        for h in self.hedef.iter_mut().flatten().filter(|h| h.kimlik.is_none()) {
            h.kimlik = Some(kare.register_native_glow_texture(h.doku));
        }
    }

    pub fn hafif_yap(&mut self, hafif: bool) {
        if self.hafif != hafif {
            self.hafif = hafif;
            self.kalite = Kalite::yeni(hafif);
            // Kenar yumuşatma değişir: ara yüzeyler yeniden kurulsun
            self.hedef.iter_mut().flatten().for_each(|h| h.boy = (0, 0));
        }
    }

    /// Ayrıntılı model görünüyor mu? (Kaynağı yazılır.)
    pub fn ayrintili(&self) -> bool {
        !self.kalite.sade && matches!(self.model, Yukleme::Hazir(..))
    }

    fn sade(&self) -> bool {
        self.kalite.sade || matches!(self.model, Yukleme::Olmadi)
    }

    /// Kullanılacak şekli hazırlar; daha yükleniyorsa `false`.
    fn yukle(&mut self, ctx: &Context) -> bool {
        if !self.sade() {
            self.model.baslat(ctx, || sekil::model(&crate::telefon::model3d()?));
        }
        let sade = self.sade();
        if sade {
            self.basit.baslat(ctx, || Some(sekil::basit()));
        }
        let y = if sade { &mut self.basit } else { &mut self.model };
        if let Yukleme::Suruyor(al) = y {
            let Ok(s) = al.try_recv() else { return false };
            *y = match s {
                Some(s) => {
                    let p = s.ag.each_ref().map(|l| l.iter().map(|a| Parca::yeni(&self.gl, a)).collect());
                    Yukleme::Hazir(Box::new(s), Box::new(p))
                }
                None => Yukleme::Olmadi,
            };
        }
        matches!(y, Yukleme::Hazir(..))
    }

    fn sekil(&self) -> Option<(&Sekil, &[Vec<Parca>; PARCA])> {
        match if self.sade() { &self.basit } else { &self.model } {
            Yukleme::Hazir(s, p) => Some((s, p)),
            _ => None,
        }
    }

    /// Haritadaki noktada (360×640) görünen organ.
    pub fn dokunulan(&self, b: &Bakis, x: f32, y: f32) -> Option<Bolge> {
        let (o, d) = b.isin(x, y);
        self.sekil()?.0.dokunulan(o, d, &b.kayma)
    }

    /// Gerekiyorsa vücudu yeniden çizer; gösterilecek dokuyu verir. `boy`: haritanın ekran birimiyle boyu.
    pub fn ciz(&mut self, ctx: &Context, b: &mut Bakis, boya: Boya, boy: Vec2) -> Option<TextureId> {
        let t = ctx.input(|i| i.time);
        let hareket = b.ilerlet(t, !boya.sec.is_empty());
        if !self.yukle(ctx) {
            b.son = None;
            return None;
        }
        let olcek = ctx.pixels_per_point().min(self.kalite.en_cok);
        let sinir = ctx.input(|i| i.max_texture_side) as f32;
        let px = |x: f32| (x * olcek).round().clamp(1.0, sinir) as i32;
        let boy = (px(boy.x), px(boy.y));
        let simdiki = (boya, b.aci, b.egim, boy, self.sade(), self.katman);
        let degisti = hareket || b.son.as_ref() != Some(&simdiki);
        // Yalnızca parıltı ve süzülme varken saniyede ~20 kare (hafif görünümde ~8): telefonun pilini korur
        let ara = if self.hafif { 0.12 } else { 0.045 };
        let suzuluyor = !simdiki.0.sec.is_empty() && t - b.son_cizim >= ara;
        if degisti || suzuluyor {
            if hareket || b.surukleniyor {
                if self.kalite.olc(t) {
                    ctx.request_repaint();
                }
            } else {
                self.kalite.son = 0.0;
            }
            let (mv, mvp) = b.matrisler();
            let merkez = self.sekil()?.0.merkez;
            b.izdusur(&mvp, &merkez);
            self.hedef_hazirla(b.yuva, boy)?;
            self.cizdir(b, &simdiki.0, t, &mv, &mvp);
            b.son = Some(simdiki);
            b.son_cizim = t;
        }
        if hareket {
            ctx.request_repaint();
        }
        self.hedef.get(b.yuva)?.as_ref()?.kimlik.or_else(|| {
            // Doku bir sonraki karede tanıtılır
            ctx.request_repaint();
            None
        })
    }

    fn hedef_hazirla(&mut self, yuva: usize, boy: (i32, i32)) -> Option<()> {
        if self.hedef.len() <= yuva {
            self.hedef.resize_with(yuva + 1, || None);
        }
        let gl = &self.gl;
        let yer = &mut self.hedef[yuva];
        unsafe {
            if yer.is_none() {
                let h = Hedef { doku: gl.create_texture().ok()?, kimlik: None, cerceve: gl.create_framebuffer().ok()?, derinlik: gl.create_renderbuffer().ok()?, ornekli: None, boy: (0, 0) };
                *yer = Some(h);
            }
            let h = yer.as_mut()?;
            if h.boy == boy {
                return Some(());
            }
            h.boy = boy;
            gl.bind_texture(glow::TEXTURE_2D, Some(h.doku));
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            let ic = if self.vao.is_some() { glow::RGBA8 } else { glow::RGBA };
            gl.tex_image_2d(glow::TEXTURE_2D, 0, ic as i32, boy.0, boy.1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            gl.bind_texture(glow::TEXTURE_2D, None);

            let ornek = if self.hafif { 0 } else { self.ornek };
            if let Some((c, r)) = h.ornekli.take() {
                gl.delete_framebuffer(c);
                gl.delete_renderbuffer(r);
            }
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(h.derinlik));
            if ornek > 1 {
                gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, ornek, glow::DEPTH_COMPONENT16, boy.0, boy.1);
                let (c, r) = (gl.create_framebuffer().ok()?, gl.create_renderbuffer().ok()?);
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(r));
                gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, ornek, glow::RGBA8, boy.0, boy.1);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(c));
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(r));
                h.ornekli = Some((c, r));
            } else {
                gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT16, boy.0, boy.1);
            }
            // Derinlik, çizimin yapıldığı çerçeveye bağlanır
            for (c, derinlik) in [(Some(h.cerceve), h.ornekli.is_none()), (h.ornekli.map(|o| o.0), true)] {
                let Some(c) = c else { continue };
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(c));
                if c == h.cerceve {
                    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(h.doku), 0);
                }
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, derinlik.then_some(h.derinlik));
            }
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        Some(())
    }

    fn cizdir(&self, b: &Bakis, boya: &Boya, t: f64, mv: &M4, mvp: &M4) {
        let (Some(h), Some((_, parca))) = (self.hedef[b.yuva].as_ref(), self.sekil()) else { return };
        let (gl, yer, katman) = (&self.gl, &self.yer, self.katman);
        unsafe {
            if let Some(v) = self.vao {
                gl.bind_vertex_array(Some(v));
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(h.ornekli.map_or(h.cerceve, |o| o.0)));
            gl.disable(glow::SCISSOR_TEST);
            gl.viewport(0, 0, h.boy.0, h.boy.1);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.clear_color(0., 0., 0., 0.);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.use_program(Some(self.program));
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.enable_vertex_attrib_array(yer.p);
            gl.enable_vertex_attrib_array(yer.n);
            gl.uniform_matrix_4_f32_slice(yer.mvp.as_ref(), false, mvp);
            gl.uniform_matrix_4_f32_slice(yer.mv.as_ref(), false, mv);

            let ciz = |p: usize, renk: V3, saydam: f32, parla: f32, kenar: f32| {
                let kay = b.kayma.get(p).copied().unwrap_or_default();
                gl.uniform_3_f32_slice(yer.kay.as_ref(), &kay);
                gl.uniform_3_f32_slice(yer.renk.as_ref(), &renk);
                gl.uniform_1_f32(yer.saydam.as_ref(), saydam);
                gl.uniform_1_f32(yer.parla.as_ref(), parla);
                gl.uniform_1_f32(yer.kenar.as_ref(), kenar);
                parca[p].iter().for_each(|x| x.ciz(gl, yer));
            };
            let bolge = |id: Bolge, saydam: f32, kenar: f32| ciz(id, boya.renk(id), saydam, boya.parlaklik(id, t), kenar);
            let damarlar = |saydam: f32| {
                ciz(ATAR, renk(0xc9283a), saydam, 0., 0.);
                ciz(TOPLAR, renk(0x2f5fb8), saydam, 0., 0.);
            };
            // Kemik, damar ve deri dağılırken solar
            let sol = (1.0 - b.dag_e.min(1.0) * 1.6).max(0.0);

            // 1) Saydam olmayanlar
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            (0..BOLGE_SAYISI).filter(|&id| !saydam(id)).for_each(|id| bolge(id, 1.0, 0.0));
            if sol >= 1.0 && katman.damar {
                damarlar(1.0);
            }
            // 2) Yarı saydamlar: kaburgaların arkasındaki organların rengi görünsün. En son deri.
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            if sol > 0.0 && sol < 1.0 && katman.damar {
                damarlar(sol);
            }
            if sol > 0.0 && katman.kemik {
                ciz(KEMIK, renk(0xebe1c8), 0.5 * sol, 0., 0.35);
            }
            for id in (0..BOLGE_SAYISI).filter(|&id| saydam(id)) {
                let s = match (katman.kemik && sol > 0.0, boya.sahip[id].is_some()) {
                    (true, true) => 0.8,
                    (true, false) => 0.4,
                    (false, true) => 0.94,
                    (false, false) => 0.82,
                };
                bolge(id, s, 0.3);
            }
            if sol > 0.0 {
                gl.enable(glow::CULL_FACE);
                gl.cull_face(glow::BACK);
                ciz(DERI, renk(0x9fd3f2), 0.07 * sol, 0., 0.45 * sol);
                gl.disable(glow::CULL_FACE);
            }
            gl.disable(glow::DEPTH_TEST);

            if let Some((c, _)) = h.ornekli {
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(c));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(h.cerceve));
                gl.blit_framebuffer(0, 0, h.boy.0, h.boy.1, 0, 0, h.boy.0, h.boy.1, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            }

            // HTML sürümünün tuvali yarı saydam yerleri bir kez daha saydamlaştırır; aynı görünsün
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(h.cerceve));
            gl.blend_func_separate(glow::ZERO, glow::DST_ALPHA, glow::ZERO, glow::ONE);
            gl.uniform_matrix_4_f32_slice(yer.mvp.as_ref(), false, &tasi(0., 0., 0.));
            gl.uniform_3_f32_slice(yer.kay.as_ref(), &[0.; 3]);
            self.ortu.ciz(gl, yer);

            // egui kendi durumunu yeniden kurar; kalanlar eski hâline döner
            gl.disable_vertex_attrib_array(yer.p);
            gl.disable_vertex_attrib_array(yer.n);
            gl.depth_mask(true);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
            if self.vao.is_some() {
                gl.bind_vertex_array(None);
            }
            gl.use_program(None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }
}

impl Parca {
    fn yeni(gl: &glow::Context, a: &sekil::Ag) -> Self {
        unsafe {
            let yukle = |tur: u32, veri: &[u8]| {
                let b = gl.create_buffer().expect("ekran kartı belleği ayrılamadı");
                gl.bind_buffer(tur, Some(b));
                gl.buffer_data_u8_slice(tur, veri, glow::STATIC_DRAW);
                gl.bind_buffer(tur, None);
                b
            };
            let nokta = yukle(glow::ARRAY_BUFFER, baytlar(&a.v));
            let sira = (!a.ix.is_empty()).then(|| yukle(glow::ELEMENT_ARRAY_BUFFER, baytlar(&a.ix)));
            Parca { nokta, sira, adet: if sira.is_some() { a.ix.len() } else { a.v.len() } as i32 }
        }
    }

    /// SAFETY: program ve çerçeve bağlıyken çağrılır.
    unsafe fn ciz(&self, gl: &glow::Context, yer: &Yer) {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.nokta));
            gl.vertex_attrib_pointer_f32(yer.p, 3, glow::FLOAT, false, 24, 0);
            gl.vertex_attrib_pointer_f32(yer.n, 3, glow::FLOAT, false, 24, 12);
            match self.sira {
                Some(s) => {
                    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(s));
                    gl.draw_elements(glow::TRIANGLES, self.adet, glow::UNSIGNED_SHORT, 0);
                }
                None => gl.draw_arrays(glow::TRIANGLES, 0, self.adet),
            }
        }
    }
}

impl Kalite {
    fn yeni(hafif: bool) -> Self {
        Kalite { en_cok: if hafif { 1.0 } else { 2.0 }, sade: hafif, yavas: 0, son: 0.0 }
    }

    /// Hareket sürerken iki çizim arasını ölçer; bir basamak düştüyse `true`.
    fn olc(&mut self, t: f64) -> bool {
        let dt = t - std::mem::replace(&mut self.son, t);
        if dt <= 0.0 || dt > 1.0 {
            return false;
        }
        self.yavas = if dt > 0.06 { self.yavas + 1 } else { self.yavas.saturating_sub(1) };
        if self.yavas < 10 {
            return false;
        }
        self.yavas = 0;
        if self.en_cok > 1.0 {
            self.en_cok = 1.0;
        } else if !self.sade {
            self.sade = true;
        } else {
            self.en_cok = 0.75;
        }
        true
    }
}

/// Eski cihaz mı? İlk açılışta hafif görünüm buna göre seçilir.
pub fn zayif_cihaz() -> bool {
    let bellek = std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| {
        t.lines().find_map(|s| s.strip_prefix("MemTotal:")?.trim().strip_suffix(" kB")?.trim().parse::<u64>().ok())
    });
    // "2 GB" telefonlarda çekirdeğin ayırdığı pay yüzünden daha az görünür
    bellek.is_some_and(|kb| kb <= 2_200_000) || std::thread::available_parallelism().is_ok_and(|n| n.get() <= 2)
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn izdusum_ile_isin_birbirini_tutar() {
        let mut b = Bakis::yeni(0);
        (b.aci, b.egim, b.dag_e) = (0.9, -0.2, 0.7);
        let hedef: V3 = [0.4, 1.3, 0.2];
        let c = uygula(&b.matrisler().1, hedef);
        let (x, y) = ((c[0] / c[3] + 1.0) * 180.0, (1.0 - c[1] / c[3]) * 320.0);
        let (o, d) = b.isin(x, y);
        let u: f32 = (0..3).map(|i| (hedef[i] - o[i]) * d[i]).sum();
        for i in 0..3 {
            assert!((o[i] + d[i] * u - hedef[i]).abs() < 1e-3, "ışın hedeften geçer");
        }
    }

    #[test]
    fn dagilma_acilir_ve_toplanir() {
        let mut b = Bakis::yeni(0);
        assert!(!b.ilerlet(10.0, false));
        assert!(b.ilerlet(10.0, true) && b.ilerlet(10.4, true));
        assert!(!b.ilerlet(11.0, true) && (b.dag_e - 1.0).abs() < 1e-6);
        assert!(b.ilerlet(11.0, false) && !b.ilerlet(12.0, false));
        assert_eq!((b.dag_e, b.kayma), (0.0, [[0.0; 3]; BOLGE_SAYISI]));
    }
}
