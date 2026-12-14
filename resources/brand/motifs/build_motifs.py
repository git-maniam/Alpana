"""Motif library (spec F.5) as stroked vector SVG, light and dark variants, original geometry
generated here. Nature and geometric only. Run: python3 build_motifs.py

Each motif is written as <name>.svg (for rice-paper surfaces) and <name>-dark.svg (for earth
surfaces). Strokes use round caps and joins with 90-110 % width variation. Colours come from
tokens.json via svgkit; there is no hex literal in this file. Pre-tessellated meshes for the
canvas are generated from these SVGs by the app build, not committed here.
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
import svgkit as k


def kolam_lotus(pal):
    """Hrudaya Kamalam kolam: 8 petals of 3 nested strokes, an 8-petal flower, 8 pulli, a bindu."""
    n, w = 8, k.wobble(1)
    petals = []
    for (tip, base, half) in ((392, 66, 98), (330, 96, 74), (268, 126, 50)):
        for i in range(n):
            a = 2 * math.pi * i / n - math.pi / 2
            petals.append(f'<path d="{k.lens_path(a, base, tip, half)}" stroke-width="{k.f(11 * next(w))}"/>')
    flower = [
        f'<path d="{k.lens_path(2 * math.pi * i / n - math.pi / 2 + math.pi / n, 20, 52, 11)}" stroke-width="{k.f(8 * next(w))}"/>'
        for i in range(n)
    ]
    dots = [
        '<circle cx="{}" cy="{}" r="9.5"/>'.format(*(k.f(v) for v in k.pt(345, 2 * math.pi * i / n - math.pi / 2 + math.pi / n)))
        for i in range(n)
    ]
    body = (
        '<defs><mask id="clear" maskUnits="userSpaceOnUse" x="-420" y="-420" width="840" height="840">'
        '<rect x="-420" y="-420" width="840" height="840" fill="white" stroke="none"/>'
        '<circle r="64" fill="black" stroke="none"/></mask></defs>\n'
        f'<g stroke="{pal["ink"]}"><g mask="url(#clear)">\n' + "\n".join(petals) + "\n</g>\n"
        + "\n".join(flower) + f'\n<g fill="{pal["ink"]}" stroke="none">\n' + "\n".join(dots) + "\n</g></g>\n"
        f'<circle r="15" fill="{pal["accent"]}" stroke="none"/>\n'
    )
    return k.svg(256, 256, "-420 -420 840 840", body, "Kolam lotus", "Hrudaya Kamalam kolam motif")


def rings(pal):
    """Three rings with a dotted ring between neighbouring pairs."""
    w = k.wobble(2)
    parts = [f'<circle r="{r}" stroke-width="{k.f(5 * next(w))}"/>' for r in (50, 110, 170)]
    dots = []
    for ring_r, count in ((80, 24), (140, 36)):
        for i in range(count):
            x, y = k.pt(ring_r, 2 * math.pi * i / count - math.pi / 2)
            dots.append(f'<circle cx="{k.f(x)}" cy="{k.f(y)}" r="3.4"/>')
    body = (
        f'<g stroke="{pal["soft"]}">\n' + "\n".join(parts) + f'\n</g>\n<g fill="{pal["soft"]}" stroke="none">\n'
        + "\n".join(dots) + f'\n</g>\n<circle r="12" fill="{pal["accent"]}" stroke="none"/>\n'
    )
    return k.svg(256, 256, "-190 -190 380 380", body, "Concentric rings")


def dot_chain(pal):
    """Evenly spaced dots (by arc length) along an S curve; the leading dot is the accent."""
    p0, p1, p2, p3 = (20, 120), (90, 10), (170, 230), (240, 110)

    def bez(t):
        u = 1 - t
        return tuple(u**3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t**3 * d for a, b, c, d in zip(p0, p1, p2, p3))

    pts = [bez(i / 4000) for i in range(4001)]
    cum = [0.0]
    for a, b in zip(pts, pts[1:]):
        cum.append(cum[-1] + math.hypot(b[0] - a[0], b[1] - a[1]))
    count, out = 12, []
    for j in range(count):
        target = cum[-1] * j / (count - 1)
        idx = next(i for i, c in enumerate(cum) if c >= target)
        x, y = pts[idx]
        r = 4.5 + 3.5 * j / (count - 1)
        fill = pal["accent"] if j == count - 1 else pal["soft"]
        out.append(f'<circle cx="{k.f(x)}" cy="{k.f(y)}" r="{k.f(r)}" fill="{fill}" stroke="none"/>')
    return k.svg(248, 140, "8 40 248 140", "\n".join(out) + "\n", "Dot chain")


def creeper_border(pal):
    """Band of 24-unit leaf and curl repeats, 10 units wide, seamless at the ends."""
    w, units = k.wobble(3), 10
    stem, leaves, curls = [], [], []
    for u in range(units):
        x = 24 * u
        stem.append(("M" if u == 0 else "") + (f"{x} 20 " if u == 0 else "") + f"C{x + 8} 6 {x + 16} 34 {x + 24} 20")
        # leaf rising from the crest, curl hanging from the trough
        leaves.append(
            f'<path d="M{x + 7} 16.5 Q{x + 6} 4 {x + 19} 1.5 Q{x + 19} 14 {x + 7} 16.5Z" fill="{pal["leaf"]}" stroke="{pal["leaf"]}" stroke-width="1.4"/>'
        )
        curls.append(
            f'<path d="M{x + 17} 23.5 C{x + 17} 34 {x + 24} 37 {x + 25} 32 C{x + 25.6} 28.6 {x + 22.4} 28 {x + 21.6} 30.6" stroke-width="{k.f(2.4 * next(w))}"/>'
        )
    body = (
        f'<path d="{" ".join(stem)}" stroke="{pal["soft"]}" stroke-width="2.8"/>\n'
        + "\n".join(leaves) + f'\n<g stroke="{pal["soft"]}">\n' + "\n".join(curls) + "\n</g>\n"
    )
    return k.svg((units * 24 + 8) * 2, 84, f"-4 -2 {units * 24 + 8} 42", body, "Creeper border")


def rice_sheaf(pal):
    """Paddy stalks curving from a common base; grains alternate along the last stretch of each
    stalk, tied with a vermilion band."""
    tips = [(24, 96), (46, 60), (76, 34), (112, 22), (150, 30), (190, 58), (220, 100)]
    w = k.wobble(4)
    stalks, grains = [], []
    for i, (tx, ty) in enumerate(tips):
        bx, by = 130 + (i - 3) * 4, 250
        c1 = (bx + (tx - bx) * 0.15, by - 120)
        c2 = (tx - (tx - bx) * 0.1, ty + 60)

        def at(t):
            u = 1 - t
            x = u**3 * bx + 3 * u * u * t * c1[0] + 3 * u * t * t * c2[0] + t**3 * tx
            y = u**3 * by + 3 * u * u * t * c1[1] + 3 * u * t * t * c2[1] + t**3 * ty
            return x, y

        stalks.append(
            f'<path d="M{bx} {by} C{k.f(c1[0])} {k.f(c1[1])} {k.f(c2[0])} {k.f(c2[1])} {tx} {ty}" stroke-width="{k.f(3.2 * next(w))}"/>'
        )
        for j in range(6):
            t = 0.70 + 0.052 * j
            x, y = at(t)
            x2, y2 = at(min(t + 0.01, 1.0))
            ang = math.degrees(math.atan2(y2 - y, x2 - x))
            side = 1 if j % 2 else -1
            nx, ny = -math.sin(math.radians(ang)), math.cos(math.radians(ang))
            gx, gy = x + nx * 4.6 * side, y + ny * 4.6 * side
            grains.append(
                f'<ellipse cx="{k.f(gx)}" cy="{k.f(gy)}" rx="8" ry="3.5" transform="rotate({k.f(ang + side * 14)} {k.f(gx)} {k.f(gy)})"/>'
            )
    body = (
        f'<g stroke="{pal["leaf"]}">\n' + "\n".join(stalks) + "\n</g>\n"
        f'<g fill="{pal["grain"]}" stroke="{pal["soft"]}" stroke-width="1.2">\n' + "\n".join(grains) + "\n</g>\n"
        f'<path d="M104 218 Q130 230 156 218" stroke="{pal["accent"]}" stroke-width="8"/>\n'
    )
    return k.svg(260, 260, "0 0 260 270", body, "Rice sheaf")


MOTIFS = {
    "kolam-lotus": kolam_lotus,
    "creeper-border": creeper_border,
    "rings": rings,
    "dot-chain": dot_chain,
    "rice-sheaf": rice_sheaf,
}

if __name__ == "__main__":
    for name, fn in MOTIFS.items():
        for variant, suffix in (("light", ""), ("dark", "-dark")):
            with open(os.path.join(HERE, f"{name}{suffix}.svg"), "w") as fh:
                fh.write(fn(k.palette(variant)))
    print("ok")
