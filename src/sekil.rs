//! 3D vücudun şekilleri: gerçek anatomi modeli ve hafif görünümün basit şekilleri; dokunulan organı bulma.
//!
//! Koordinatlar: y yukarı, kişi kameraya (+z) bakar, kişinin sağı -x tarafıdır.

use crate::beden::{BOLGE_SAYISI, BOLGELER, Bolge};
use serde::Deserialize;
use std::f32::consts::{PI, TAU};

pub type V3 = [f32; 3];

// İlk 12 parça oyunun bölgeleridir
pub const KEMIK: usize = BOLGE_SAYISI;
pub const ATAR: usize = KEMIK + 1;
pub const TOPLAR: usize = KEMIK + 2;
pub const DERI: usize = KEMIK + 3;
pub const PARCA: usize = KEMIK + 4;

/// Üçgen ağı: nokta başına konum ve yüzey yönü.
pub struct Ag {
    pub v: Vec<[f32; 6]>,
    /// Boşsa noktalar sırayla üçer üçer okunur.
    pub ix: Vec<u16>,
    lo: V3,
    hi: V3,
}

pub struct Sekil {
    pub ag: [Vec<Ag>; PARCA],
    /// Bölge işaretlerinin duracağı yerler.
    pub merkez: [V3; BOLGE_SAYISI],
}

impl Ag {
    pub fn yeni(v: Vec<[f32; 6]>, ix: Vec<u16>) -> Ag {
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in &v {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        Ag { v, ix, lo, hi }
    }

    fn ucgenler(&self) -> impl Iterator<Item = [V3; 3]> {
        let n = if self.ix.is_empty() { self.v.len() } else { self.ix.len() };
        let nokta = |i: usize| {
            let p = &self.v[if self.ix.is_empty() { i } else { self.ix[i] as usize }];
            [p[0], p[1], p[2]]
        };
        (0..n / 3).map(move |t| [nokta(t * 3), nokta(t * 3 + 1), nokta(t * 3 + 2)])
    }

    /// Işının kutudan geçip geçmediği; geçiyorsa giriş uzaklığı.
    fn kutu(&self, o: V3, d: V3) -> Option<f32> {
        let (mut t0, mut t1) = (f32::NEG_INFINITY, f32::INFINITY);
        for a in 0..3 {
            let (x, y) = ((self.lo[a] - 0.03 - o[a]) / d[a], (self.hi[a] + 0.03 - o[a]) / d[a]);
            t0 = t0.max(x.min(y));
            t1 = t1.min(x.max(y));
        }
        (t0 <= t1 && t1 >= 0.0).then_some(t0)
    }
}

fn cikar(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn vektorel(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn nokta(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn birim(a: V3) -> V3 {
    let l = nokta(a, a).sqrt().max(1e-9);
    a.map(|x| x / l)
}

/// Işının üçgeni kestiği uzaklık (Möller–Trumbore).
fn kesisim(o: V3, d: V3, [a, b, c]: [V3; 3]) -> Option<f32> {
    let (e1, e2) = (cikar(b, a), cikar(c, a));
    let h = vektorel(d, e2);
    let det = nokta(e1, h);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = cikar(o, a);
    let u = nokta(s, h) / det;
    let q = vektorel(s, e1);
    let w = nokta(d, q) / det;
    let t = nokta(e2, q) / det;
    (u >= 0.0 && w >= 0.0 && u + w <= 1.0 && t > 0.0).then_some(t)
}

impl Sekil {
    /// Işının ilk değdiği bölge. `kayma`: vücut dağılmışken parçaların yerinden ne kadar oynadığı.
    /// Kemik, damar ve deri seçilmez.
    pub fn dokunulan(&self, o: V3, d: V3, kayma: &[V3; BOLGE_SAYISI]) -> Option<Bolge> {
        let mut en = (f32::INFINITY, None);
        for id in 0..BOLGE_SAYISI {
            let o = cikar(o, kayma[id]);
            for ag in &self.ag[id] {
                if ag.kutu(o, d).is_none_or(|t| t > en.0) {
                    continue;
                }
                for u in ag.ucgenler() {
                    if let Some(t) = kesisim(o, d, u).filter(|&t| t < en.0) {
                        en = (t, Some(id));
                    }
                }
            }
        }
        en.1
    }
}

// ---------- Gerçek anatomi modeli (BodyParts3D, © DBCLS, CC BY 4.0) ----------

#[derive(Deserialize)]
struct Baslik {
    gruplar: Vec<Grup>,
}

#[derive(Deserialize)]
struct Grup {
    g: String,
    /// Nokta ve sıra numarası sayıları, sonra dosyadaki yerleri.
    n: usize,
    i: usize,
    pv: usize,
    pi: usize,
    /// Kutunun köşesi ve boyu: konumlar 16 bitle bu kutunun içinde saklanır.
    lo: V3,
    ol: V3,
}

/// Dosya: başlığın boyu (4 bayt), JSON başlık, sonra konumlar (i16) ve üçgenler (u16).
pub fn model(b: &[u8]) -> Option<Sekil> {
    let boy = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
    let baslik: Baslik = serde_json::from_slice(b.get(4..4 + boy)?).ok()?;
    let govde = &b[4 + boy..];
    let oku = |bas: usize, adet: usize| Some(govde.get(bas..bas + adet * 2)?.chunks_exact(2).map(|x| [x[0], x[1]]));
    let mut s = Sekil { ag: Default::default(), merkez: MERKEZ };
    for g in baslik.gruplar {
        let yer = match g.g.as_str() {
            "kemik" => KEMIK,
            "atar" => ATAR,
            "toplar" => TOPLAR,
            "deri" => DERI,
            ad => BOLGELER.iter().position(|b| b.kimlik == ad)?,
        };
        let mut v = vec![[0.0f32; 6]; g.n];
        for (i, x) in oku(g.pv, g.n * 3)?.enumerate() {
            v[i / 3][i % 3] = g.lo[i % 3] + (i16::from_le_bytes(x) as f32 + 32768.0) / 65535.0 * g.ol[i % 3];
        }
        let ix: Vec<u16> = oku(g.pi, g.i)?.map(u16::from_le_bytes).collect();
        if ix.iter().any(|&i| i as usize >= g.n) {
            return None;
        }
        for t in ix.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| { let p = v[i as usize]; [p[0], p[1], p[2]] });
            let n = vektorel(cikar(b, a), cikar(c, a));
            for &i in t {
                for k in 0..3 {
                    v[i as usize][3 + k] += n[k];
                }
            }
        }
        for p in &mut v {
            let n = birim([p[3], p[4], p[5]]);
            p[3..].copy_from_slice(&n);
        }
        s.ag[yer].push(Ag::yeni(v, ix));
    }
    for (yer, l) in s.merkez.iter_mut().zip(&s.ag) {
        let n = l.iter().map(|a| a.v.len()).sum::<usize>().max(1) as f32;
        let top = |k: usize| l.iter().flat_map(|a| &a.v).map(|p| p[k]).sum::<f32>();
        // İşaret organın ortasında, önden görünecek yerde durur
        let on = l.iter().map(|a| a.hi[2]).fold(-9.0, f32::max);
        *yer = [top(0) / n, top(1) / n, on * 0.6];
    }
    Some(s)
}

// ---------- Basit şekiller ----------

const MERKEZ: [V3; BOLGE_SAYISI] = [
    [0., 2.72, 0.1], [0., 2.2, 0.14], [-0.72, 1.25, 0.05], [0.72, 1.25, 0.05], [0.22, 1.62, 0.15], [0.06, 1.45, 0.2],
    [-0.18, 1.1, 0.2], [0.2, 1.03, 0.2], [0., 0.78, 0.05], [0., 0.5, 0.2], [-0.25, -1.2, 0.12], [0.25, -1.2, 0.12],
];

#[derive(Clone, Copy)]
enum P {
    /// Elipsoit: merkez ve yarıçaplar.
    E(V3, V3),
    /// Uçları yuvarlak koni: iki uç ve yarıçapları.
    K(V3, V3, f32, f32),
    /// Eliptik halka: merkez, x ve z yarıçapı, kalınlık, açı aralığı, öne eğim.
    H(V3, f32, f32, f32, f32, f32, f32),
}
use P::{E, H, K};

fn ayna(l: &[P]) -> Vec<P> {
    let x = |p: V3| [-p[0], p[1], p[2]];
    l.iter()
        .map(|p| match *p {
            E(c, r) => E(x(c), r),
            K(a, b, ra, rb) => K(x(a), x(b), ra, rb),
            h => h,
        })
        .collect()
}

// Eklem noktaları (kişinin solu); sağ taraf aynalanır
const OMUZ: V3 = [0.56, 1.93, -0.02];
const DIRSEK: V3 = [0.74, 1.22, -0.02];
const BILEK: V3 = [0.84, 0.58, 0.04];
const KALCA: V3 = [0.22, 0.12, 0.];
const DIZ: V3 = [0.25, -1.38, 0.03];
const AYAK: V3 = [0.25, -2.78, -0.02];

/// Noktadan şu kadar öteye.
fn ote(p: V3, x: f32, y: f32, z: f32) -> V3 {
    [p[0] + x, p[1] + y, p[2] + z]
}

fn parcalar() -> [Vec<P>; PARCA] {
    let kol = vec![E(OMUZ, [0.14; 3]), K(OMUZ, DIRSEK, 0.125, 0.095), K(DIRSEK, BILEK, 0.095, 0.062), E(ote(BILEK, 0.01, -0.1, 0.01), [0.06, 0.1, 0.03])];
    let bacak = vec![K(KALCA, DIZ, 0.2, 0.125), K(DIZ, AYAK, 0.125, 0.07), E([AYAK[0], -2.9, AYAK[2] + 0.1], [0.08, 0.05, 0.17])];
    let boru = |a: V3, b: V3, r: f32| K(a, b, r, r);

    let mut kemik_sol = vec![
        boru([0.05, 1.98, 0.14], [0.5, 2.0, -0.03], 0.022),                     // köprücük kemiği
        E([0.4, 1.82, -0.16], [0.11, 0.14, 0.03]),                              // kürek kemiği
        K(OMUZ, DIRSEK, 0.034, 0.028),
        K(DIRSEK, BILEK, 0.022, 0.02),
        K(ote(DIRSEK, -0.03, 0., 0.02), ote(BILEK, -0.03, 0., 0.03), 0.02, 0.018),
        E(ote(BILEK, 0.01, -0.06, 0.01), [0.045, 0.035, 0.022]),
        E([0.17, 0.42, -0.05], [0.16, 0.17, 0.05]),                             // leğen kemiği kanadı
        E(KALCA, [0.05; 3]),
        K(KALCA, DIZ, 0.042, 0.034),
        E(ote(DIZ, 0., 0., 0.07), [0.04, 0.045, 0.02]),                         // diz kapağı
        K(DIZ, AYAK, 0.034, 0.026),
        boru(ote(DIZ, 0.05, -0.05, -0.02), ote(AYAK, 0.05, 0., -0.02), 0.016),
        E([AYAK[0], -2.88, AYAK[2] + 0.04], [0.05, 0.035, 0.1]),
    ];
    for i in 0..5 {
        let f = i as f32;
        let b = ote(BILEK, -0.03 + f * 0.022, -0.14, 0.01 + (f - 2.0) * 0.012);
        kemik_sol.push(K(b, ote(b, (f - 2.0) * 0.012, -0.13 + (f - 2.0).abs() * 0.02, 0.01), 0.011, 0.008));
        let x = AYAK[0] - 0.05 + f * 0.025;
        kemik_sol.push(boru([x, -2.93, 0.13], [x, -2.95, 0.25 - (f - 1.0).abs() * 0.02], 0.013));
    }
    let mut kemik = vec![
        E([0., 2.47, 0.05], [0.25, 0.24, 0.25]), E([0., 2.3, 0.14], [0.13, 0.07, 0.11]),        // kafatası ve alt çene
        E([-0.1, 2.5, 0.27], [0.05, 0.045, 0.02]), E([0.1, 2.5, 0.27], [0.05, 0.045, 0.02]),    // göz çukurları
        boru([0., 1.92, 0.21], [0., 1.28, 0.23], 0.03),                                         // göğüs kemiği
        H([0., 0.3, 0.], 0.2, 0.17, 0.03, 0., TAU, 0.), E([0., 0.22, 0.15], [0.05, 0.04, 0.03]), // leğen halkası ve kasık
    ];
    kemik.extend((0..22).map(|i| E([0., 0.3 + i as f32 * 0.09, -0.2 - (i as f32 / 21.0 * PI).sin() * 0.03], [0.04, 0.035, 0.04]))); // omurga
    kemik.extend((0..9).map(|i| {
        let f = i as f32;
        H([0., 1.86 - f * 0.075, -0.02], 0.26 + (((f + 1.0) / 5.0).min(1.0) * PI / 2.0).sin() * 0.14 - f * 0.006, 0.23, 0.016, 0.35, TAU - 0.35, 0.25)
    })); // kaburgalar
    kemik.extend(ayna(&kemik_sol));
    kemik.extend(kemik_sol);

    let (dirsek, kasik, diz) = (ote(DIRSEK, -0.04, 0., 0.06), [KALCA[0] - 0.02, KALCA[1] - 0.05, 0.1], ote(DIZ, -0.04, 0., -0.06));
    let atar_sol = [
        ([0.05, 1.72, 0.], [0.12, 1.92, 0.05], 0.02), ([0.12, 1.92, 0.05], OMUZ, 0.018), (OMUZ, dirsek, 0.014), (dirsek, ote(BILEK, -0.02, 0., 0.05), 0.011),
        ([0.04, 0.45, -0.05], kasik, 0.02), (kasik, diz, 0.017), (diz, [AYAK[0], AYAK[1] + 0.1, 0.06], 0.012), ([0.04, 1.9, 0.04], [0.06, 2.3, 0.02], 0.016),
    ];
    let toplar_sol = atar_sol.map(|(a, b, r)| boru(ote(a, 0.035, 0., -0.02), ote(b, 0.035, 0., -0.02), r * 0.95));
    let atar_sol = atar_sol.map(|(a, b, r)| boru(a, b, r));
    let damar = |ana: P, sol: &[P]| [vec![ana], sol.to_vec(), ayna(sol)].concat();

    let deri_sol = [
        K(OMUZ, DIRSEK, 0.15, 0.115), K(DIRSEK, BILEK, 0.115, 0.075), E(ote(BILEK, 0.01, -0.12, 0.01), [0.075, 0.15, 0.04]),
        K(KALCA, DIZ, 0.235, 0.15), K(DIZ, AYAK, 0.15, 0.085), E([AYAK[0], -2.9, AYAK[2] + 0.1], [0.1, 0.07, 0.2]),
    ];
    let bas_boyun = vec![E([0., 2.56, 0.02], [0.33, 0.42, 0.37]), boru([0., 1.98, -0.01], [0., 2.3, 0.01], 0.15)];

    [
        /* beyin */ vec![E([0., 2.71, -0.04], [0.27, 0.2, 0.3]), E([0., 2.57, -0.27], [0.13, 0.08, 0.09])],
        /* ağız ve boğaz */ vec![E([0., 2.36, 0.19], [0.1, 0.045, 0.09]), boru([0., 2.33, 0.06], [0., 1.92, 0.07], 0.045), boru([0., 2.3, -0.04], [0., 1.92, -0.02], 0.035)],
        /* sağ kol */ ayna(&kol),
        /* sol kol */ kol,
        /* akciğer */ vec![E([-0.22, 1.57, -0.02], [0.17, 0.31, 0.19]), E([0.23, 1.57, -0.02], [0.16, 0.29, 0.19]), boru([0., 1.92, 0.05], [0., 1.73, 0.03], 0.03)],
        /* kalp */ vec![E([0.06, 1.45, 0.12], [0.13, 0.15, 0.11]), boru([0.02, 1.55, 0.08], [0.02, 1.72, 0.02], 0.04), boru([0.02, 1.72, 0.02], [-0.08, 1.72, -0.06], 0.035)],
        /* karaciğer */ vec![E([-0.15, 1.1, 0.05], [0.28, 0.13, 0.18]), E([-0.1, 1.02, 0.16], [0.04; 3])],
        /* mide, dalak, pankreas */ vec![E([0.18, 1.03, 0.1], [0.16, 0.12, 0.11]), E([0.04, 0.91, -0.03], [0.2, 0.045, 0.055]), E([0.36, 1.1, -0.08], [0.055, 0.1, 0.06])],
        /* boşaltım */ vec![
            E([-0.18, 0.87, -0.19], [0.07, 0.12, 0.055]), E([0.18, 0.89, -0.19], [0.07, 0.12, 0.055]),
            boru([-0.17, 0.76, -0.17], [-0.06, 0.22, 0.03], 0.012), boru([0.17, 0.78, -0.17], [0.06, 0.22, 0.03], 0.012), E([0., 0.17, 0.08], [0.11, 0.09, 0.09]),
        ],
        /* bağırsak */ vec![
            E([0., 0.52, 0.1], [0.21, 0.17, 0.12]), E([-0.1, 0.58, 0.16], [0.08, 0.06, 0.05]), E([0.1, 0.46, 0.16], [0.08, 0.06, 0.05]),
            boru([-0.29, 0.32, 0.07], [-0.29, 0.8, 0.07], 0.06), boru([-0.29, 0.8, 0.07], [0.29, 0.8, 0.07], 0.06),
            boru([0.29, 0.8, 0.07], [0.29, 0.34, 0.07], 0.06), boru([0.29, 0.34, 0.07], [0.05, 0.2, 0.08], 0.055),
        ],
        /* sağ bacak */ ayna(&bacak),
        /* sol bacak */ bacak,
        kemik,
        damar(boru([0., 1.72, -0.04], [0., 0.45, -0.1], 0.03), &atar_sol),
        damar(boru([-0.06, 1.7, -0.07], [-0.06, 0.45, -0.12], 0.03), &toplar_sol),
        [bas_boyun, deri_sol.to_vec(), ayna(&deri_sol)].concat(),
    ]
}

type Noktalar = Vec<[f32; 6]>;

/// İki yönde bölünmüş yüzeyi üçgenlere çevirir.
fn yuzey(v: &mut Noktalar, n1: usize, n2: usize, nok: impl Fn(usize, usize) -> [f32; 6]) {
    for i in 0..n1 {
        for j in 0..n2 {
            let q = [nok(i, j), nok(i + 1, j), nok(i + 1, j + 1), nok(i, j + 1)];
            v.extend([0, 1, 2, 0, 2, 3].map(|x| q[x]));
        }
    }
}

// Küçük parçalar daha az üçgenle çizilir (zayıf telefonlar için)
fn elipsoit(v: &mut Noktalar, c: V3, r: V3) {
    let m = r[0].max(r[1]).max(r[2]);
    let (dilim, halka) = if m < 0.05 { (6, 4) } else if m < 0.1 { (9, 6) } else { (14, 8) };
    yuzey(v, halka, dilim, |i, j| {
        let (t, f) = (i as f32 / halka as f32 * PI, j as f32 / dilim as f32 * TAU);
        let p = [t.sin() * f.cos(), t.cos(), t.sin() * f.sin()];
        [c[0] + p[0] * r[0], c[1] + p[1] * r[1], c[2] + p[2] * r[2], p[0] / r[0], p[1] / r[1], p[2] / r[2]]
    });
}

fn koni(v: &mut Noktalar, a: V3, b: V3, ra: f32, rb: f32) {
    let dilim = if ra < 0.03 { 5 } else if ra < 0.08 { 8 } else { 12 };
    let d = cikar(b, a);
    let l = nokta(d, d).sqrt().max(1e-6);
    let u = birim(d);
    let v1 = birim(vektorel(u, if u[1].abs() < 0.9 { [0., 1., 0.] } else { [1., 0., 0.] }));
    let v2 = vektorel(u, v1);
    let egim = (ra - rb) / l;
    yuzey(v, 1, dilim, |i, j| {
        let (sn, cs) = (j as f32 / dilim as f32 * TAU).sin_cos();
        let (m, r) = if i == 0 { (a, ra) } else { (b, rb) };
        let y: V3 = [0, 1, 2].map(|k| v1[k] * cs + v2[k] * sn);
        [m[0] + y[0] * r, m[1] + y[1] * r, m[2] + y[2] * r, y[0] + u[0] * egim, y[1] + u[1] * egim, y[2] + u[2] * egim]
    });
    elipsoit(v, a, [ra; 3]);
    elipsoit(v, b, [rb; 3]);
}

fn halka(v: &mut Noktalar, (c, rx, rz): (V3, f32, f32), tup: f32, (bas, son): (f32, f32), egik: f32) {
    let (n1, n2) = (26, 5);
    yuzey(v, n1, n2, |a, b| {
        let (sf, cf) = (bas + (son - bas) * a as f32 / n1 as f32).sin_cos();
        let (sg, cg) = (b as f32 / n2 as f32 * TAU).sin_cos();
        let y = [sf * cg, sg, -cf * cg];
        [c[0] + sf * rx + y[0] * tup, c[1] - egik * (1.0 + cf) / 4.0 + y[1] * tup, c[2] - cf * rz + y[2] * tup, y[0], y[1], y[2]]
    });
}

fn govde_deri(v: &mut Noktalar) {
    /// Yükseklik ve yarıçap.
    const P: [(f32, f32); 11] = [(-0.08, 0.22), (0.05, 0.38), (0.25, 0.45), (0.6, 0.44), (0.95, 0.4), (1.25, 0.44), (1.6, 0.5), (1.85, 0.55), (1.99, 0.5), (2.07, 0.3), (2.11, 0.14)];
    const DILIM: usize = 30;
    const D: f32 = 0.6;
    yuzey(v, P.len() - 1, DILIM, |i, j| {
        let ((y, r), (s, c)) = (P[i], (j as f32 / DILIM as f32 * TAU).sin_cos());
        [c * r, y, s * r * D - 0.01, c / r, 0.1, s / (r * D)]
    });
}

pub fn basit() -> Sekil {
    let mut i = 0;
    let ag = parcalar().map(|l| {
        let mut v = vec![];
        for p in l {
            match p {
                E(c, r) => elipsoit(&mut v, c, r),
                K(a, b, ra, rb) => koni(&mut v, a, b, ra, rb),
                H(c, rx, rz, tup, bas, son, egik) => halka(&mut v, (c, rx, rz), tup, (bas, son), egik),
            }
        }
        if i == DERI {
            govde_deri(&mut v);
        }
        i += 1;
        vec![Ag::yeni(v, vec![])]
    });
    Sekil { ag, merkez: MERKEZ }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn dene(s: &Sekil) {
        assert!(s.ag.iter().all(|l| l.iter().any(|a| a.ucgenler().next().is_some())), "her parçada üçgen var");
        for a in s.ag.iter().flatten() {
            assert!(a.v.iter().flatten().all(|x| x.is_finite()));
            assert!(a.lo[1] > -3.2 && a.hi[1] < 3.2, "vücut görünen alana sığar");
        }
        // Önden bakınca bacağa ve beyne dokunulabilir, boşluğa dokunulunca bir şey seçilmez
        let sabit = [[0.0; 3]; BOLGE_SAYISI];
        let bak = |x: f32, y: f32| s.dokunulan([x, y, 12.0], [1e-6, 1e-6, -1.0], &sabit).map(|i| BOLGELER[i].kimlik);
        assert_eq!(bak(0.0, 2.75), Some("beyin"));
        assert_eq!(bak(s.merkez[10][0], -0.9), Some("sagbacak"));
        assert_eq!(bak(s.merkez[11][0], -0.9), Some("solbacak"));
        assert_eq!(bak(2.5, 0.0), None);
        // Yerinden kayan parça yeni yerinde bulunur
        let mut kay = sabit;
        kay[0] = [2.5, 0.0, 0.0];
        assert_eq!(s.dokunulan([2.5, 2.75, 12.0], [1e-6, 1e-6, -1.0], &kay), Some(0));
    }

    #[test]
    fn gercek_model() {
        let b = include_bytes!("../android/app/src/main/assets/model3d.bin");
        dene(&model(b).unwrap());
        assert!(model(&b[..b.len() / 2]).is_none(), "yarım dosya oyunu düşürmez");
    }

    #[test]
    fn basit_sekiller() {
        dene(&basit());
    }
}
