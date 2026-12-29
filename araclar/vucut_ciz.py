#!/usr/bin/env python3
"""2D vücudun organlarını çizer ve varlik/vucut.json içine yazar (DEFS, ORGAN, kalp alanı).

Gerekenler: numpy, contourpy. Çalıştırma: python3 araclar/vucut_ciz.py
Çizim 360×640 birimdir; kişinin sağı solda kalır. Aynı tohumla hep aynı çizim çıkar.
"""
import json
import math
import pathlib
import re

import contourpy
import numpy as np

R = np.random.default_rng(2204)
DOSYA = pathlib.Path(__file__).resolve().parent.parent / "varlik" / "vucut.json"
DEFS, S = [], []


# ---------- Araçlar ----------

def f(x):
    s = f"{x:.1f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def onda(k):
    """Onda bir birimlik tam sayıyı en kısa biçimde yazar."""
    s = f(k / 10)
    return s.replace("0.", ".", 1) if s.startswith(("0.", "-0.")) else s


def egri(p, kapali=False):
    """Noktalardan geçen yumuşak eğri (Catmull-Rom); dosya küçük kalsın diye göreli yazılır."""
    p = np.asarray(p, float)
    n = len(p)
    al = (lambda i: p[i % n]) if kapali else (lambda i: p[min(max(i, 0), n - 1)])
    yer = np.rint(p[0] * 10).astype(int)
    s = f"M{onda(yer[0])} {onda(yer[1])}c"
    ilk = True
    for i in range(n if kapali else n - 1):
        a, b, c, d = al(i - 1), al(i), al(i + 1), al(i + 2)
        uc = np.rint(np.array([b + (c - a) / 6, c - (d - b) / 6, c]) * 10).astype(int)
        for k in (uc - yer).ravel():
            t = onda(k)
            s += t if ilk or t[0] == "-" else " " + t
            ilk = False
        yer = uc[2]
    return s + ("z" if kapali else "")


def ornekle(p, adet, kapali=False):
    """Eğri üzerinde eşit aralıklı noktalar."""
    p = np.asarray(p, float)
    n = len(p)
    al = (lambda i: p[i % n]) if kapali else (lambda i: p[min(max(i, 0), n - 1)])
    q = []
    for i in range(n if kapali else n - 1):
        a, b, c, d = al(i - 1), al(i), al(i + 1), al(i + 2)
        for t in np.linspace(0, 1, 24, endpoint=False):
            q.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t**2 + (3 * b - a - 3 * c + d) * t**3))
    q.append(p[0] if kapali else p[-1])
    q = np.array(q)
    u = np.r_[0, np.cumsum(np.hypot(*np.diff(q, axis=0).T))]
    t = np.linspace(0, u[-1], adet)
    return np.c_[np.interp(t, u, q[:, 0]), np.interp(t, u, q[:, 1])]


def dik(q):
    t = np.gradient(q, axis=0)
    t /= np.maximum(np.hypot(*t.T), 1e-6)[:, None]
    return np.c_[-t[:, 1], t[:, 0]]


def yol(d, renk, en, op=1.0, uc="round"):
    S.append(f'<path d="{d}" fill="none" stroke="{renk}" stroke-width="{f(en) if en >= .1 else en}" stroke-linecap="{uc}" stroke-linejoin="round"' + (f' opacity="{op:g}"' if op < 1 else "") + "/>")


def dolu(d, renk, op=1.0, ek=""):
    S.append(f'<path d="{d}" fill="{renk}"' + (f' opacity="{op:g}"' if op < 1 else "") + f"{ek}/>")


def cizgi(p, renk, en, op=1.0):
    """El çizgisi: uçlara doğru incelir."""
    q = ornekle(p, max(5, len(p) * 2))
    t = np.linspace(0, 1, len(q))
    g = en / 2 * np.sin(np.pi * (0.08 + 0.84 * t)) ** 0.8 * R.uniform(0.85, 1.15, len(q))
    n = dik(q)
    dolu(egri(np.r_[q + n * g[:, None], (q - n * g[:, None])[::-1]], True), renk, op)


class Kirp:
    def __init__(self, d):
        self.k = f"k{len(DEFS)}"
        DEFS.append(f'<clipPath id="{self.k}"><path d="{d}"/></clipPath>')

    def __enter__(self):
        S.append(f'<g clip-path="url(#{self.k})">')

    def __exit__(self, *_):
        S.append("</g>")


def organ(p, renk, golge, isik, kontur, ic=None, derin=3.0, kalin=1.1, oynama=0.25, golge_kontur=True):
    """Mat boyalı organ: sağ altta kademeli gölge, sol üstte ışık, gölge yanında kalınlaşan kontur."""
    p = np.asarray(p, float) + R.normal(0, oynama, (len(p), 2))
    d = egri(p, True)
    dolu(d, renk)
    with Kirp(d):
        for k, op in ((1.0, 0.16), (0.55, 0.18), (0.25, 0.2)):
            dolu("M0 0H360V640H0Z" + egri(p - np.array([0.75, 1]) * derin * k, True), golge, op, ' fill-rule="evenodd"')
        for k, op in ((0.8, 0.14), (0.4, 0.16)):
            dolu("M0 0H360V640H0Z" + egri(p + np.array([0.7, 1]) * derin * k, True), isik, op, ' fill-rule="evenodd"')
        if ic:
            ic()
    yol(d, kontur, kalin * 0.8)
    if not golge_kontur:
        return d
    # Gölge yanındaki kontur daha kalındır
    q = ornekle(p, 60, True)
    m = q.mean(0)
    yan = (q - m) @ np.array([0.6, 0.8]) > np.ptp(q, axis=0).max() * 0.12
    bas = int(np.argmin(yan))
    sira = np.roll(np.arange(59), -bas)
    bolum = []
    for i in sira:
        if yan[i]:
            bolum.append(i)
        if bolum and (not yan[i] or i == sira[-1]):
            if len(bolum) > 6:
                cizgi(q[bolum][::3], kontur, kalin * 1.5)
            bolum = []
    return d


def benek(kutu, renk, adet, op=0.25, en=0.7):
    x0, y0, x1, y1 = kutu
    s = ""
    for _ in range(adet):
        x, y, a = R.uniform(x0, x1), R.uniform(y0, y1), R.uniform(0, math.tau)
        b = R.uniform(0.3, 1.4)
        s += f"M{f(x)} {f(y)}l{f(b * math.cos(a))} {f(b * math.sin(a))}"
    yol(s, renk, en, op)


def damar(p, renk, kontur, en, isik=None):
    d = egri(p)
    yol(d, kontur, en + 1.3)
    yol(d, renk, en)
    if isik:
        yol(egri(np.asarray(p, float) - [en * 0.2, en * 0.12]), isik, en * 0.22, 0.6)


def dal(bas, aci, boy, en, renk, derinlik, op, acilma=0.5):
    """Dallanan ince damar."""
    p = [np.array(bas, float)]
    a = aci
    for _ in range(3):
        a += R.normal(0, 0.16)
        p.append(p[-1] + boy / 3 * np.array([math.cos(a), math.sin(a)]))
    yol(egri(p), renk, en, op)
    if derinlik:
        for yon in (-1, 1):
            dal(p[-1], a + yon * R.uniform(0.6, 1.2) * acilma, boy * R.uniform(0.62, 0.85), en * 0.68, renk, derinlik - 1, op, acilma)


def ayna(ciz):
    """Çizimi öbür yana aynalar; ayrıntılar yeniden üretildiği için iki yan birebir aynı olmaz."""
    ciz()
    S.append('<g transform="matrix(-1 0 0 1 360 0)">')
    ciz()
    S.append("</g>")


# ---------- Organlar ----------

def beyin():
    p = [(180, 25.5), (190, 24.5), (200, 28), (207.5, 35), (211, 45), (210, 55), (205, 61), (196, 62.5), (188, 63), (182, 60.5),
         (178, 60.5), (171, 63.2), (163, 62.5), (154.5, 60.5), (150, 54), (149.5, 44), (153, 34.5), (160, 28), (170, 24.8)]
    # Kıvrımlar: tepkime-yayılma (Turing) deseni gerçek beyin kıvrımlarına benzer
    n, m = 104, 160
    u, v = np.ones((n, m)), np.zeros((n, m))
    for _ in range(70):
        i, j = R.integers(0, n - 5), R.integers(0, m - 5)
        u[i:i + 5, j:j + 5], v[i:i + 5, j:j + 5] = 0.5, 0.25 + R.uniform(0, 0.05)
    lap = lambda z: sum(np.roll(z, k, a) for k in (1, -1) for a in (0, 1)) - 4 * z
    for _ in range(9000):
        t = u * v * v
        u += 0.16 * lap(u) - t + 0.042 * (1 - u)
        v += 0.08 * lap(v) + t - (0.042 + 0.0605) * v
    alan = contourpy.contour_generator(np.linspace(147, 213, m), np.linspace(22, 66, n), v, fill_type="OuterOffset")
    esik = np.quantile(v, 0.3)

    def ic():
        yollar = ""
        for nok, sinir in zip(*alan.filled(esik, 9)):
            for a, b in zip(sinir[:-1], sinir[1:]):
                q = nok[a:b - 1][::4]
                if len(q) > 5:
                    yollar += egri(q, True)
        for (dx, dy), renk in (((0, 0), "#dfaca4"), ((-0.35, -0.45), "#ecc4ba")):
            S.append(f'<path d="{yollar}" fill="{renk}" fill-rule="evenodd"' + (f' opacity=".55" transform="translate({dx} {dy})"' if dx else "") + "/>")
        dolu("M0 0H360V640H0Z" + egri(np.array(p) - [2, 4], True), "#8e4f50", 0.22, ' fill-rule="evenodd"')
        cizgi([(180.4, 24), (179.6, 34), (180.6, 45), (180, 62)], "#80454a", 2.2)
    organ(p, "#ab6a68", "#8e4f50", "#f7ddd2", "#80454a", ic)


def yuz():
    for x in (166, 194):
        dolu(egri([(x - 4.6, 74.6), (x - 2, 72.3), (x + 2, 72.2), (x + 4.6, 74.4), (x + 1.8, 76.4), (x - 2, 76.5)], True), "#fbf3ea")
        S.append(f'<circle cx="{x}" cy="74.2" r="2.1" fill="#5a3a2a"/>')
        cizgi([(x - 5, 74.8), (x - 2, 72), (x + 2, 71.9), (x + 5, 74.6)], "#6b4231", 1.2)
    cizgi([(159, 69), (164, 66.7), (171.5, 68)], "#8a5a44", 1.7, 0.85)
    cizgi([(188.5, 68), (196, 66.7), (201, 69)], "#8a5a44", 1.7, 0.85)
    cizgi([(178.8, 75), (177.6, 82), (176.4, 85), (179, 86.6), (182.6, 86)], "#b97a5e", 1.2)
    dolu(egri([(171, 92.6), (176, 91.2), (180, 91.9), (184, 91.2), (189, 92.6), (184.5, 95.6), (180, 96.4), (175.5, 95.6)], True), "#c47a70")
    cizgi([(170.4, 92.6), (176, 93.2), (180, 93.6), (184, 93.2), (189.6, 92.6)], "#8e4a46", 1.0)


def bogaz():
    # Boyun kasları ve köprücük kemikleri
    for x in (1, -1):
        cizgi([(180 - x * 14.5, 108), (180 - x * 11, 122), (180 - x * 5, 138)], "#c48f76", 1.5, 0.7)
        k = np.array([(180 - x * 6, 141), (180 - x * 18, 138.5), (180 - x * 33, 137), (180 - x * 47, 141.5), (180 - x * 58, 141)], float)
        q, g = ornekle(k, 14), np.array([2.4, 2, 1.6, 1.5, 1.4, 1.4, 1.4, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 1.6])[:, None]
        organ(np.r_[q + dik(q) * g, (q - dik(q) * g)[::-1]], "#ead6bd", "#a98a6c", "#fbf1e0", "#a98468", derin=1.2, kalin=0.8, oynama=0.05)
    # Yemek borusu
    damar([(184, 106), (185.5, 130), (186, 160), (187, 200), (192, 240), (199, 266)], "#cd9482", "#96584c", 4.2, "#e6bcab")
    # Gırtlak, soluk borusu ve kıkırdak halkaları
    q = ornekle([(178, 116), (178.2, 130), (178.6, 146), (179, 161)], 17)
    damar(q[::4], "#d9a69a", "#96584c", 7.4)
    for a in q[1:]:
        cizgi([a + [-3.6, -0.5], a + [0, 0.7], a + [3.6, -0.5]], "#f1e2d2", 1.5)
    for ucu in ([(178.4, 160), (172, 168), (163, 176)], [(179.4, 160), (187, 167), (197, 175)]):
        damar(ucu, "#dcb0a2", "#96584c", 4.4)
    organ([(171.6, 105), (175.5, 104), (178, 106.5), (180.6, 104), (184.4, 105), (184.2, 112), (181.5, 118), (178, 120), (174.4, 118), (171.8, 112)],
          "#e8d3c0", "#a98a6c", "#fbf1e0", "#96685a", lambda: cizgi([(178, 106), (178.2, 112), (178, 118)], "#b38b78", 1.1), derin=1.6, kalin=0.9)


def ana_damarlar():
    damar([(175, 236), (175.5, 300), (176, 340), (176, 386)], "#6f7f9f", "#434f6d", 4.6, "#a4b0c6")
    damar([(176, 385), (170, 400), (160, 421)], "#6f7f9f", "#434f6d", 3.4)
    damar([(176, 385), (184, 401), (194, 421)], "#6f7f9f", "#434f6d", 3.4)
    damar([(186, 236), (185, 300), (184.5, 340), (184.5, 383)], "#b2524a", "#74302c", 4.4, "#d98f82")
    damar([(184.5, 382), (177, 398), (165, 421)], "#b2524a", "#74302c", 3.2)
    damar([(184.5, 382), (190, 398), (199, 421)], "#b2524a", "#74302c", 3.2)


def akciger():
    renk = ("#d59c94", "#8d4a4b", "#f0cdc2", "#87474a")

    def doku(kutu, kok, acilar, koyu="#a76062"):
        def ic():
            benek(kutu, "#9c5657", 90, 0.32, 0.6)
            benek(kutu, "#f3d6cb", 50, 0.4, 0.7)
            for a, b in acilar:
                dal(kok, a, b, 1.3, koyu, 3, 0.45, 0.62)
        return ic
    # Sağ akciğer: üst, orta ve alt lob
    organ([(131, 210), (142, 212), (158, 222), (170, 238), (163, 243), (150, 249), (138, 254.5), (129, 256.5), (126.6, 246), (126.8, 228)], *renk, doku((125, 205, 172, 258), (166, 208), [(2.3, 20), (1.8, 20)]))
    organ([(133, 205), (150, 204), (168, 203), (173, 206), (173.5, 222), (171, 239), (161, 230), (147, 217), (130.5, 211)], *renk, doku((128, 200, 175, 240), (170, 206), [(2.5, 14), (1.9, 14)]))
    organ([(166, 143.5), (159, 141.5), (150, 147), (141, 159), (134, 176), (129.5, 194), (128, 211), (139, 209.5), (155, 206.5), (171, 206), (173, 190), (172, 170), (170.5, 151)],
          *renk, doku((126, 140, 174, 212), (168, 178), [(3.4, 17), (3.9, 17), (2.7, 17)]))
    # Sol akciğer: iki lob, kalbe yer açan çentik
    organ([(230, 190), (235, 214), (234.5, 236), (232, 252), (227, 257), (216, 252), (206, 247), (208, 228), (214, 206), (222, 190)], *renk, doku((204, 188, 236, 258), (208, 206), [(0.9, 20), (1.3, 20)]))
    organ([(193, 143.5), (201, 141.5), (210, 147), (219, 158), (226, 174), (231.5, 193), (228, 208), (222, 226), (214, 242), (207, 249.5), (203.5, 246), (207, 238), (206, 226), (199, 214), (190.5, 203), (188, 186), (188, 166), (189.5, 151)],
          *renk, doku((186, 140, 233, 250), (192, 178), [(-0.3, 17), (-0.9, 16), (0.5, 20), (1.0, 18)]))


KALP = [(177, 205), (184, 201.5), (193, 201), (202, 203.5), (210, 210.5), (215.5, 221), (217.8, 233), (216.5, 244), (212.5, 250.6),
        (206, 250.8), (196, 247.5), (186, 243), (177.5, 237.5), (172.8, 229), (171.6, 217), (173, 209)]


def kalp():
    kir, kir_k, mavi, mavi_k = "#b5534a", "#74302c", "#7484a6", "#434f6d"
    # Üst ana toplardamar, aort yayı ve üç dalı, akciğer atardamarı
    for d in ([(184.5, 186), (182, 176), (177, 166)], [(188.5, 184), (189.5, 174), (190, 163)], [(193, 185.5), (197.5, 176), (202, 168)]):
        damar(d, kir, kir_k, 2.2)
    damar([(197, 190), (199.5, 200), (199, 210)], kir, kir_k, 5.4)
    damar([(184.5, 211), (183, 200), (184, 191), (189, 187), (195, 188.5), (198.4, 195)], kir, kir_k, 6.6, "#dd9a8c")
    damar([(176.4, 178), (176.2, 192), (177, 210)], mavi, mavi_k, 5.2, "#aeb9cf")
    damar([(191, 199.5), (200, 197.5), (208, 199)], mavi, mavi_k, 4.2)
    damar([(192.5, 214), (191.5, 206), (189, 198.5), (180, 196.5)][:3], mavi, mavi_k, 6.4, "#aeb9cf")

    def ic():
        # Sağ kulakçık, yağ dokusu ve koroner damarlar
        dolu(egri([(168, 206), (178, 204), (183, 210), (182, 222), (180, 234), (176, 242), (166, 232)], True), "#8f3f3b", 0.6)
        benek((172, 200, 218, 252), "#7a302d", 90, 0.3, 0.6)
        yag = "#dcb27c"
        yol(egri([(183, 207), (183.6, 218), (181, 229), (178, 237)]), yag, 3.4, 0.85)
        yol(egri([(195, 206), (200, 218), (206, 231), (212, 246)]), yag, 3.0, 0.8)
        yol(egri([(204, 205), (210, 214), (215, 220)]), yag, 2.6, 0.7)
        for a in ([(183.4, 206), (184, 218), (181.2, 229), (177, 238)], [(195.5, 204), (200, 218), (206, 231), (212.4, 247)], [(200, 218), (208, 224), (213, 234)],
                  [(203, 225), (198, 232), (197, 240)], [(182.8, 224), (189, 231), (194, 240)], [(206, 231), (211, 237), (214, 243)]):
            cizgi(a, "#82292a", 1.35)
        cizgi([(196.8, 205), (201.6, 218), (207.6, 230.5), (213, 243)], "#5f6f94", 0.9, 0.9)
        cizgi([(188, 212), (191, 222), (196, 230)], "#e3a294", 1.6, 0.5)
        cizgi([(206, 212), (210, 220), (212.5, 228)], "#e3a294", 1.4, 0.45)
    organ(KALP, "#ad4e45", "#5c1f20", "#dd9384", "#642423", ic, derin=4)
    # Sağ kulakçık kepçesi ayrı durur
    organ([(174.5, 206), (180, 204), (185, 207), (186.5, 211.5), (182, 214), (176, 214)], "#a2473f", "#5c1f20", "#dd9384", "#642423", derin=1.6, kalin=0.8)


def karin_ust():
    cizgi([(127, 259), (142, 254), (160, 255), (176, 259), (190, 257), (212, 254.5), (233, 260)], "#a9654f", 1.6, 0.5)  # diyafram
    # Dalak, midenin arkasında
    organ([(225, 266), (229.5, 267), (232, 275), (231.4, 286), (228.5, 296), (223.5, 300.5), (219, 296), (218, 283), (220, 271)], "#7d4a55", "#43212c", "#b58a8f", "#4a2530",
          lambda: benek((216, 264, 234, 302), "#4f2a35", 40, 0.4))

    def mide_ic():
        for k in range(5):
            t = k * 2.7
            cizgi([(202 + t, 268 + k), (206 + t * 0.9, 280 + k * 0.5), (203 + t * 0.8, 292 + k), (193 + t * 0.4, 299 + k * 1.2)], "#b06f5d", 0.9, 0.5)
        dal((221, 290), 3.0, 9, 0.8, "#a04a42", 2, 0.55)
        dal((213, 302), 3.9, 8, 0.8, "#a04a42", 2, 0.5)
    organ([(197, 265), (201, 266), (204, 262.5), (211, 260.5), (218.5, 263.5), (223, 271), (223.6, 281), (221, 291.5), (214.5, 300.5), (205, 306), (195, 307), (187, 304.6), (180.5, 302),
           (179.5, 297), (184, 294.6), (191, 296), (198, 294), (202.4, 287), (202, 279), (198.6, 272)], "#d6a08c", "#93584b", "#f3d2c1", "#87503f", mide_ic)
    # Safra kesesi karaciğerin alt kenarından sarkar
    organ([(158, 296), (163, 296), (166.2, 301), (165.6, 307.4), (161.6, 310), (157.6, 307), (156.4, 301)], "#8b9356", "#4f562c", "#c3c891", "#4f562c", derin=2, kalin=0.9)

    def kc_ic():
        benek((126, 258, 208, 308), "#54241c", 170, 0.3, 0.6)
        benek((126, 258, 208, 290), "#c08a74", 60, 0.35, 0.7)
        cizgi([(172, 262), (174, 274), (171, 288), (170, 298)], "#4d2019", 1.5, 0.8)
        cizgi([(173.6, 262), (175.6, 274), (172.8, 287)], "#c98f78", 1.0, 0.6)
        cizgi([(134, 268), (145, 264), (158, 264)], "#c08a74", 2.2, 0.45)
    organ([(128.5, 272), (134, 264.5), (145, 260.6), (158, 260), (170, 262.4), (182, 263), (193, 265.4), (200, 269), (198, 273.5), (190, 279), (181, 286), (171.6, 293.4), (160, 299.5),
           (147, 304), (136, 306), (130, 302), (128, 291), (127.4, 281)], "#874a3a", "#47190f", "#bd8570", "#4d2019", kc_ic, derin=4)


def bosaltim():
    # Böbrek damarları, idrar borusu, böbreküstü bezleri
    damar([(184, 325), (196, 325.5), (212, 325)], "#b2524a", "#74302c", 1.7)
    damar([(184, 328), (164, 329), (149, 329)], "#b2524a", "#74302c", 1.7)
    damar([(176, 324.5), (160, 325.5), (149, 326)], "#6f7f9f", "#434f6d", 1.9)
    damar([(148, 333), (151, 350), (158, 374), (171, 400)], "#d8bd86", "#93734a", 1.7)
    damar([(212.5, 331), (210, 350), (203, 374), (189, 400)], "#d8bd86", "#93734a", 1.7)

    def bobrek(dy, sol):
        def c():
            organ([(134, 311 + dy), (138, 306 + dy), (143, 305.4 + dy), (147.6, 310 + dy), (143, 311.6 + dy), (138, 313 + dy)], "#d9b277", "#94693a", "#f2dcab", "#8a6238", derin=1.2, kalin=0.8)

            def ic():
                benek((128, 308, 152, 348), "#54201b", 45, 0.35, 0.6)
                cizgi([(151, 324 + dy), (147.4, 328 + dy), (149, 333 + dy)], "#d8b48e", 2.4, 0.8)
                dal((147, 328 + dy), 3.1, 5, 0.8, "#5e2520", 2, 0.5, 0.9)
            organ([(140, 308.6 + dy), (146, 309.6 + dy), (150, 315 + dy), (150, 321.4 + dy), (147.4, 326 + dy), (147.6, 331 + dy), (149.4, 336 + dy), (147.6, 342.6 + dy), (142, 346 + dy), (135.4, 344.4 + dy),
                   (131, 338 + dy), (129.4, 328 + dy), (131, 317 + dy), (135, 310.6 + dy)], "#a34c44", "#4d1d17", "#d4917f", "#57231c", ic)
        if sol:
            S.append('<g transform="matrix(-1 0 0 1 360 0)">')
        c()
        if sol:
            S.append("</g>")
    bobrek(1.5, False)
    bobrek(-1.5, True)


def pankreas():
    q = ornekle([(158, 329), (165, 325), (176, 324), (188, 322.5), (200, 320), (212, 316)], 30)
    t = np.linspace(0, 1, 30)
    g = (6.6 - 3.2 * t) * np.sqrt(np.clip(np.minimum(t * 9 + 0.25, (1 - t) * 9 + 0.25), 0, 1)) + 0.75 * np.abs(np.sin(t * 27)) + R.normal(0, 0.15, 30)
    n = dik(q)

    def ic():
        for _ in range(46):
            i = R.integers(1, 29)
            m = q[i] + n[i] * R.uniform(-5, 5)
            a = R.uniform(0, math.tau)
            y = [m + 1.7 * np.array([math.cos(a + b), math.sin(a + b)]) for b in (0, 0.8, 1.6, 2.4)]
            cizgi(y, "#a9793f", 0.75, 0.6)
        cizgi(q[2:27:4], "#a9793f", 0.9, 0.5)
    organ(np.r_[q + n * g[:, None], (q - n * g[:, None])[::-1]], "#dcb780", "#95683a", "#f5dfb2", "#8a6238", ic, derin=2.2, oynama=0.05)


def kalin_bagirsak():
    renk = ("#c4917a", "#7d4a3a", "#e9c4b0", "#774435")
    damar([(135, 398), (138, 405), (143, 407), (145.6, 403)], "#c98f7c", "#774435", 2.0)  # apandis
    # Tek parça: çıkan, yatay, inen kolon ve sigmoid; sigmoid daha dardır
    kisimlar = [
        ([(134.5, 400), (133.5, 388), (133, 374), (133.6, 361), (138, 352), (148, 349.6), (160, 352.6), (174, 355), (188, 354), (202, 349.6), (214, 344.6), (223, 345), (227.6, 352), (228.4, 364), (228.4, 378),
          (227, 391), (221, 399), (213, 400), (205, 395.6), (197, 394.6), (190, 401)], 6.3, 28),
    ]
    for p, r, bogum in kisimlar:
        m = bogum * 8
        q = ornekle(p, m)
        t = np.linspace(0, 1, m)
        evre = t * bogum * math.pi + 0.35 * np.sin(t * 17)
        dal_ = np.abs(np.sin(evre)) ** 0.55
        uc = np.sqrt(np.clip(np.minimum(t, 1 - t) * 26 + 0.15, 0, 1))
        n = dik(q)
        r = r * (1 - 0.25 * np.clip((t - 0.72) * 6, 0, 1))
        g1, g2 = (r * (0.72 + 0.3 * dal_) * uc * (1 + 0.05 * np.sin(t * k + k)) for k in (31, 43))

        def ic(q=q, n=n, dal_=dal_, r=r, m=m):
            for i in range(3, m - 3):
                if dal_[i] < dal_[i - 1] and dal_[i] <= dal_[i + 1]:
                    ileri = (q[i + 1] - q[i - 1]) * 0.55
                    a, b = R.uniform(0.35, 0.8), R.uniform(0.3, 0.7)
                    cizgi([q[i] + n[i] * r[i], q[i] + n[i] * r[i] * a + ileri, q[i] + n[i] * r[i] * 0.1 + ileri], "#774435", 1.3, 0.75)
                    cizgi([q[i] - n[i] * r[i], q[i] - n[i] * r[i] * b + ileri, q[i] - n[i] * r[i] * 0.15 + ileri], "#774435", 1.1, 0.6)
            yol(egri(q[2:-2:6]), "#e6c4ad", 1.2, 0.7)
        organ(np.r_[q + n * g1[:, None], (q - n * g2[:, None])[::-1]][::2], *renk, ic, derin=2.4, kalin=1.5, oynama=0.08, golge_kontur=False)


def ince_bagirsak():
    kivrim = [
        [(152, 388), (147, 381), (150, 374), (158, 373), (163, 378), (170, 383), (178, 380)],
        [(148, 369), (153, 363), (161, 362.5), (166, 367), (171, 372.5), (178, 371), (181, 365), (175, 360.6), (169, 363)],
        [(212, 387.5), (216, 381), (212, 375), (204, 375.5), (199, 381), (191, 383.5), (185, 379)],
        [(189, 361.5), (187.6, 368), (192, 373), (199, 371), (201, 364.5), (208, 360.5), (215, 364), (215, 370.4), (209, 372)],
        [(156, 391.5), (163, 388), (170, 390.6), (178, 388.4), (185, 390), (193, 388), (201, 389.4), (206, 385)],
        [(172, 376.8), (179, 376), (186, 373.6)],
    ]
    dolu(egri([(149, 364), (165, 361), (190, 361), (211, 360), (215, 372), (212, 386), (195, 390), (165, 391), (151, 387), (147, 377)], True), "#9a5a4e")
    for p in kivrim:
        p = np.array(p) + R.normal(0, 0.5, (len(p), 2))
        d = egri(p)
        yol(d, "#7f4340", 8.4)
        yol(d, "#c78478", 7.0)
        yol(egri(p - [0.5, 0.7]), "#d99f92", 5.0)
        yol(egri(p - [0.9, 1.4]), "#eebfb1", 1.8, 0.75)
        m = len(p) * 3
        q = ornekle(p, m)
        n = dik(q)
        for i in range(1, m - 1):
            y = R.choice((-1, 1))
            cizgi([q[i] + n[i] * 3.3 * y, q[i] + n[i] * R.uniform(0.6, 1.8) * y + R.normal(0, 0.4, 2)], "#94534b", 0.8, 0.55)


def mesane():
    def ic():
        for k in range(-2, 3):
            cizgi([(180 + k * 3, 397), (180 + k * 6.4, 405), (180 + k * 3.4, 414)], "#a57a54", 0.8, 0.5)
        dal((171, 412), -1.0, 6, 0.8, "#a8584e", 2, 0.55)
    organ([(180, 394), (187, 395), (194, 399.4), (197, 405), (194, 411), (187, 415), (180, 417), (173, 415), (166, 411), (163, 405), (166.4, 399), (173, 395.2)],
          "#d9b48e", "#8f6642", "#f5dfc2", "#855c3e", ic, derin=3)


def kas(sol, sag, renk="#b3625a", lif=7):
    """Kas: iki kenarı verilir; lifler arada uzanır, uçları açık renkli kirişe döner."""
    a, b = ornekle(sol, 22), ornekle(sag, 22)

    def ic():
        for k in np.linspace(0.08, 0.92, lif):
            i, j = R.integers(0, 4), R.integers(18, 22)
            q = a + (b - a) * (k + R.normal(0, 0.02))
            cizgi(q[i:j:4], "#7e3533", 0.9, 0.6)
            q = a + (b - a) * (k + 0.5 / lif)
            cizgi(q[i + 3:j - 2:4], "#dca094", 0.9, 0.6)
        # Kirişler liflerin arasına düzensiz uzanır
        for k in np.linspace(0.02, 0.98, lif * 2):
            q = a + (b - a) * k
            cizgi(q[:R.integers(3, 6)], "#ead3bd", 1.3, 0.6)
            cizgi(q[-R.integers(3, 6):], "#ead3bd", 1.3, 0.6)
    orta = (a + b) / 2
    daral = np.clip(np.minimum(np.linspace(0, 1, 22), np.linspace(1, 0, 22)) * 6 + 0.25, 0, 1)[:, None]
    a, b = orta + (a - orta) * daral, orta + (b - orta) * daral
    organ(np.r_[a[::3], b[::-3]], renk, "#6a2a2a", "#dfa598", "#6f2f2d", ic, derin=2.4, kalin=0.9, oynama=0.12)


def kol():
    kas([(98, 164), (94, 190), (92.6, 216), (91, 242)], [(107, 180), (107, 200), (103, 224), (95, 246)], lif=6)          # pazı
    kas([(91, 186), (87.4, 206), (85.4, 230), (87, 250)], [(96, 188), (94, 208), (92, 230), (89.6, 250)], "#a65850", 3)   # üç başlı kasın yanı
    kas([(110, 147), (97, 154), (89.6, 170), (89, 196)], [(121, 151), (117, 168), (106, 186), (92.6, 203)], "#ba6a60", 7)   # omuz
    kas([(90, 254), (91, 274), (88, 300), (82.6, 340)], [(98.6, 256), (97.6, 276), (92, 304), (84.6, 342)], "#a65850", 4)
    kas([(82, 252), (79, 274), (76.4, 300), (77, 338)], [(91, 252), (91, 274), (86.6, 302), (80.4, 340)], lif=5)          # ön kol
    for p in ([(64.6, 388), (64.4, 396), (65.6, 403)], [(70, 390), (70, 398), (70.6, 405)], [(75.8, 389), (76, 397), (76, 404)], [(86, 372), (84.4, 379), (81, 385)]):
        cizgi(p, "#b97a5e", 1.4, 0.8)


def bacak():
    kas([(121, 432), (124, 456), (128, 480), (136, 504)], [(132, 430), (136, 456), (139, 482), (143, 506)], "#a65850", 5)   # dış geniş kas
    kas([(160, 440), (156, 462), (154, 484), (153.6, 506)], [(170, 436), (169, 462), (166.6, 486), (160, 508)], "#a65850", 5)  # iç geniş kas
    kas([(140, 424), (136.6, 450), (139, 478), (146, 504)], [(153, 424), (158, 450), (156, 480), (151, 504)], lif=7)          # uyluğun düz kası
    kas([(124, 420), (138, 440), (154, 460), (165, 492)], [(129, 419), (143, 436), (160, 456), (168.4, 490)], "#bd6f64", 2)   # terzi kası
    organ([(148.6, 506), (154, 508), (156, 513.6), (153, 519.6), (148.6, 522), (144, 519.4), (141.4, 513.4), (143.4, 508)], "#ead6bd", "#a98a6c", "#fbf1e0", "#a98468", derin=1.8, kalin=0.9)
    kas([(137, 524), (137.4, 540), (140, 558), (145, 578)], [(146, 526), (149, 542), (149, 560), (148, 578)], lif=4)
    kas([(157, 524), (155, 540), (154, 556), (154, 576)], [(163.6, 526), (164.6, 540), (162, 558), (157.6, 576)], "#a65850", 3)
    cizgi([(151, 524), (151.6, 548), (151, 580)], "#ead6bd", 3.4, 0.9)                                                       # kaval kemiği
    for x, y in ((122, 606), (128.6, 608), (135.4, 609), (142.6, 609)):
        cizgi([(x, y), (x - 0.4, y + 4), (x, y + 7)], "#b97a5e", 1.2, 0.8)


def ac(m):
    """Rengi açar (OKLab): orta tonlar en çok, konturlar az açılır; böylece ayrıntı ve biçim kaybolmaz."""
    c = np.array([int(m[1][i:i + 2], 16) for i in (0, 2, 4)]) / 255
    c = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    a = np.array([[0.4122214708, 0.5363325363, 0.0514459929], [0.2119034982, 0.6806995451, 0.1073969566], [0.0883024619, 0.2817188376, 0.6299787005]])
    b = np.array([[0.2104542553, 0.793617785, -0.0040720468], [1.9779984951, -2.428592205, 0.4505937099], [0.0259040371, 0.4072456, -0.4331496]])
    lab = b @ np.cbrt(a @ c)
    lab[0] += 0.15 * math.exp(-(((lab[0] - 0.58) / 0.17) ** 2))
    lab[1:] *= 1.12
    c = np.clip(np.linalg.inv(a) @ (np.linalg.inv(b) @ lab) ** 3, 0, 1)
    c = np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)
    return "#" + "".join(f"{round(x * 255):02x}" for x in c)


def main():
    for c in (ana_damarlar, bogaz, akciger, kalp, bosaltim, pankreas, karin_ust, ince_bagirsak, kalin_bagirsak, mesane):
        c()
    ayna(kol)
    ayna(bacak)
    beyin()
    yuz()
    d = json.loads(DOSYA.read_text("utf-8"))
    # Gövdenin geçişleri korunur, organların eski geçişleri ve kırpma yolları yenilenir
    sabit = [s for s in d["DEFS"].splitlines() if any(f'id="{k}"' in s for k in ("gTen", "gBas", "fGolge"))]
    d["DEFS"] = "\n".join(sabit + DEFS)
    d["ORGAN"] = '<g id="organlar">' + re.sub(r"#([0-9a-f]{6})\b", ac, "\n".join(S)) + "</g>"
    kalp_yolu = egri(KALP, True)
    alan = d["D12"]["ALAN"]
    alan["kalp"] = kalp_yolu
    alan["akciger"] = alan["akciger"].split("Z")[0] + "Z " + kalp_yolu
    DOSYA.write_text(json.dumps(d, ensure_ascii=False, separators=(",", ":")), "utf-8")
    print(f"{DOSYA.name}: {DOSYA.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
