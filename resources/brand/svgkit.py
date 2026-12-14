"""Shared helpers for the brand SVG generators (wordmark/build_wordmark.py, motifs/build_motifs.py).

Pure Python, no dependencies. Colours are read from tokens.json; the generators never contain
a hex literal. Two palettes: 'light' (for rice-paper surfaces) and 'dark' (for earth surfaces).
"""
import json
import math
import os
import random

HERE = os.path.dirname(os.path.abspath(__file__))
_T = json.load(open(os.path.join(HERE, "tokens.json")))["brand"]


def palette(variant):
    """Token colours per role. Strokes: terracotta/earth on light, rice on dark (F.4)."""
    if variant == "light":
        return dict(ink=_T["earth"], soft=_T["terracotta"], accent=_T["vermilion"], leaf=_T["leaf"], grain=_T["turmeric"])
    return dict(ink=_T["rice"], soft=_T["rice"], accent=_T["vermilionDark"], leaf=_T["leafDark"], grain=_T["turmeric"])


def f(x):
    """Compact number formatting."""
    s = f"{x:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def pt(r, a):
    return (r * math.cos(a), r * math.sin(a))


def wobble(seed, lo=0.9, hi=1.1):
    """Deterministic stroke-width factors, 90-110 % (F.5)."""
    rng = random.Random(seed)
    while True:
        yield rng.uniform(lo, hi)


def circ3(p1, p2, p3):
    (x1, y1), (x2, y2), (x3, y3) = p1, p2, p3
    d = 2 * (x1 * (y2 - y3) + x2 * (y3 - y1) + x3 * (y1 - y2))
    ux = ((x1 * x1 + y1 * y1) * (y2 - y3) + (x2 * x2 + y2 * y2) * (y3 - y1) + (x3 * x3 + y3 * y3) * (y1 - y2)) / d
    uy = ((x1 * x1 + y1 * y1) * (x3 - x2) + (x2 * x2 + y2 * y2) * (x1 - x3) + (x3 * x3 + y3 * y3) * (x2 - x1)) / d
    return ux, uy, math.hypot(x1 - ux, y1 - uy)


def arc_cmd(p1, pm, p2):
    """SVG 'A' command from p1 to p2 through pm (circular arc). Starts at p1, so the caller
    has already issued the move/line to p1."""
    cx, cy, r = circ3(p1, pm, p2)
    cross = (pm[0] - p1[0]) * (p2[1] - p1[1]) - (pm[1] - p1[1]) * (p2[0] - p1[0])
    a1 = math.atan2(p1[1] - cy, p1[0] - cx)
    am = math.atan2(pm[1] - cy, pm[0] - cx)
    a2 = math.atan2(p2[1] - cy, p2[0] - cx)
    n = lambda x: x % (2 * math.pi)
    sweep = 1 if n(am - a1) < n(a2 - a1) else 0
    large = 1 if (n(a2 - a1) > math.pi) == (sweep == 1) else 0
    return f"A{f(r)} {f(r)} 0 {large} {sweep} {f(p2[0])} {f(p2[1])}"


def lens_path(a, base, tip, half):
    """Closed lens (two circular arcs) along direction a, from radius base to tip."""
    B, T = pt(base, a), pt(tip, a)
    mx, my = (B[0] + T[0]) / 2, (B[1] + T[1]) / 2
    nx, ny = -math.sin(a), math.cos(a)
    m1 = (mx + nx * half, my + ny * half)
    m2 = (mx - nx * half, my - ny * half)
    return f"M{f(B[0])} {f(B[1])}" + arc_cmd(B, m1, T) + arc_cmd(T, m2, B) + "Z"


def svg(width, height, viewbox, body, title, desc=None):
    d = f"<desc>{desc}</desc>\n" if desc else ""
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{viewbox}" '
        f'fill="none" stroke-linecap="round" stroke-linejoin="round">\n<title>{title}</title>\n{d}{body}</svg>\n'
    )


def rasterise(svg_path, png_path, size):
    """Eye-check helper: render an SVG to PNG with QuickLook (macOS) on a white backdrop."""
    import shutil
    import subprocess
    import tempfile

    tmp = tempfile.mkdtemp()
    subprocess.run(["qlmanage", "-t", "-s", str(size), "-o", tmp, svg_path], capture_output=True, check=True)
    shutil.move(os.path.join(tmp, os.path.basename(svg_path) + ".png"), png_path)
