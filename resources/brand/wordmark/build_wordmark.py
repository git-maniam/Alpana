"""Latin 'Alpana' wordmark as stroked vector paths (spec F.7): one fingertip-width stroke with
rounded terminals, no font at runtime. Writes alpana-latin-light.svg (for rice-paper surfaces)
and alpana-latin-dark.svg (for earth surfaces). Colours come from tokens.json via svgkit.

    python3 build_wordmark.py
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
import svgkit as k

SW = 15  # stroke width; x-height is 100, cap and ascender height 150, descender 50

# Each glyph: (advance, [path data in glyph space, baseline y=0, up is negative]).
GLYPHS = {
    "A": (104, ["M0 0 L50 -150 L100 0", "M17 -46 Q50 -52 83 -46"]),
    "l": (36, ["M2 -150 L2 -22 Q2 0 24 0"]),
    "p": (112, ["M2 -100 L2 52", "M52 -100 C86 -100 102 -76 102 -50 C102 -24 86 0 52 0 C24 0 2 -22 2 -50 C2 -76 24 -100 52 -100Z"]),
    "a": (122, ["M52 -100 C86 -100 102 -76 102 -50 C102 -24 86 0 52 0 C24 0 2 -22 2 -50 C2 -76 24 -100 52 -100Z", "M102 -100 L102 -22 Q102 0 124 0"]),
    "n": (106, ["M2 -100 L2 0", "M2 -58 C2 -86 24 -100 50 -100 C82 -100 102 -84 102 -52 L102 0"]),
}
WORD = "Alpana"
KERN = {("A", "l"): -4, ("l", "p"): -10, ("p", "a"): -2}
GAP = 20


def build(variant):
    pal = k.palette(variant)
    x = 12
    parts, pos = [], {}
    for i, ch in enumerate(WORD):
        adv, paths = GLYPHS["l" if ch == "l" else ch]
        pos[i] = x
        # slight hand-drawn variation: 90-110 % stroke width per glyph
        w = SW * [1.0, 0.94, 1.06, 0.97, 1.04, 0.92][i]
        d = " ".join(paths)
        parts.append(f'<path d="{d}" transform="translate({k.f(x)} 0)" stroke-width="{k.f(w)}"/>')
        nxt = WORD[i + 1] if i + 1 < len(WORD) else None
        x += adv + GAP + KERN.get((ch, nxt), 0)
    total = x - GAP + 12
    # bindu: a vermilion dot in the triangle of the A, as in the icon's centre
    bindu = f'<circle cx="{k.f(pos[0] + 50)}" cy="-92" r="9" fill="{pal["accent"]}" stroke="none"/>'
    body = f'<g stroke="{pal["ink"]}">\n' + "\n".join(parts) + "\n</g>\n" + bindu + "\n"
    h = 150 + 52 + 2 * SW
    return k.svg(
        k.f(total), k.f(h), f"0 {-150 - SW} {k.f(total)} {k.f(h)}", body, "Alpana",
        "Alpana wordmark, Latin script, stroked vector paths",
    )


if __name__ == "__main__":
    for v in ("light", "dark"):
        with open(os.path.join(HERE, f"alpana-latin-{v}.svg"), "w") as fh:
            fh.write(build(v))
    print("ok")
