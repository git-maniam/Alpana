"""Document icon for .mmd / .mermaid files: a rice-paper page with a folded corner,
the small kolam (Appendix F.6, same generator as the app icon) and the label "MMD".

Run with a Python that has pycairo and Pillow (see build_icons.py):
    python3 document_icon.py
Writes ../DocumentIcon.svg, ../DocumentIcon.iconset/ and ../DocumentIcon.icns, and a preview
sheet ../DocumentIcon-preview.png. Colours come from resources/brand/tokens.json.
"""
import io
import json
import math
import os
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cairo
import kolam
from PIL import Image, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..")
TOKENS = json.load(open(os.path.join(HERE, "..", "..", "tokens.json")))["brand"]


def rgb(name):
    h = TOKENS[name].lstrip("#")
    return tuple(int(h[i : i + 2], 16) / 255 for i in (0, 2, 4))


# Page geometry in the 1024 grid (portrait page, fold at top right).
PX0, PY0, PX1, PY1, FOLD, R = 188, 84, 836, 940, 170, 34
BADGE = (600, 694, 196)  # kolam badge centre and radius
LABEL_X, LABEL_BASE, LABEL_SCALE = 262, 440, 1.12


def page_path(c):
    c.new_path()
    c.move_to(PX0 + R, PY0)
    c.line_to(PX1 - FOLD, PY0)
    c.line_to(PX1, PY0 + FOLD)
    c.line_to(PX1, PY1 - R)
    c.arc(PX1 - R, PY1 - R, R, 0, math.pi / 2)
    c.line_to(PX0 + R, PY1)
    c.arc(PX0 + R, PY1 - R, R, math.pi / 2, math.pi)
    c.line_to(PX0, PY0 + R)
    c.arc(PX0 + R, PY0 + R, R, math.pi, 1.5 * math.pi)
    c.close_path()


def draw_page(c):
    page_path(c)
    g = cairo.LinearGradient(0, PY0, 0, PY1)
    g.add_color_stop_rgb(0, *rgb("rice"))
    g.add_color_stop_rgb(1, *[a * 0.55 + b * 0.45 for a, b in zip(rgb("rice"), rgb("ricePaper2"))])
    c.set_source(g)
    c.fill_preserve()
    c.set_source_rgba(*rgb("terracotta"), 0.55)
    c.set_line_width(7)
    c.set_line_join(cairo.LINE_JOIN_ROUND)
    c.stroke()
    # folded corner: the flap lies over the page, its lower edge a diagonal
    c.new_path()
    c.move_to(PX1 - FOLD, PY0)
    c.line_to(PX1 - FOLD, PY0 + FOLD)
    c.line_to(PX1, PY0 + FOLD)
    c.close_path()
    c.set_source_rgb(*rgb("ricePaper2"))
    c.fill_preserve()
    c.set_source_rgba(*rgb("terracotta"), 0.55)
    c.set_line_width(7)
    c.stroke()


def draw_label(c):
    """MMD as stroked vector letters (no font dependency)."""
    c.save()
    c.translate(LABEL_X, LABEL_BASE)
    c.scale(LABEL_SCALE, LABEL_SCALE)
    c.set_line_cap(cairo.LINE_CAP_ROUND)
    c.set_line_join(cairo.LINE_JOIN_ROUND)
    c.set_source_rgb(*rgb("earth2"))
    c.set_line_width(27)
    h = 120
    for ox in (0, 150):  # two M
        c.new_path()
        c.move_to(ox, 0)
        c.line_to(ox, -h)
        c.line_to(ox + 55, -h * 0.38)
        c.line_to(ox + 110, -h)
        c.line_to(ox + 110, 0)
        c.stroke()
    ox = 300  # D
    c.new_path()
    c.move_to(ox, -h)
    c.line_to(ox, 0)
    c.line_to(ox + 36, 0)
    c.curve_to(ox + 95, 0, ox + 118, -h * 0.28, ox + 118, -h / 2)
    c.curve_to(ox + 118, -h * 0.72, ox + 95, -h, ox + 36, -h)
    c.close_path()
    c.stroke()
    c.restore()


def draw_badge(c, simple):
    cx, cy, r = BADGE
    c.save()
    c.new_path()
    c.arc(cx, cy, r, 0, 2 * math.pi)
    g = cairo.RadialGradient(cx, cy - r * 0.15, r * 0.1, cx, cy, r * 1.1)
    g.add_color_stop_rgb(0, *rgb("earth2"))
    g.add_color_stop_rgb(1, *rgb("earth"))
    c.set_source(g)
    c.fill()
    c.translate(cx, cy)
    s = r / 440.0
    c.scale(s, s)
    c.translate(-512, -512)
    kolam.draw(c, simple=simple, part="fg")
    c.restore()


def draw(c, simple=False, label=True):
    draw_page(c)
    if label and not simple:
        draw_label(c)
    draw_badge(c, simple)


def shadow(S):
    s = cairo.ImageSurface(cairo.FORMAT_ARGB32, S, S)
    c = cairo.Context(s)
    c.scale(S / 1024, S / 1024)
    page_path(c)
    c.set_source_rgb(0, 0, 0)
    c.fill()
    buf = io.BytesIO()
    s.write_to_png(buf)
    m = Image.open(io.BytesIO(buf.getvalue())).split()[3].point(lambda v: int(v * 0.38))
    sh = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    sh.putalpha(m)
    sh = sh.transform((S, S), Image.AFFINE, (1, 0, 0, 0, 1, -S * 0.012))
    return sh.filter(ImageFilter.GaussianBlur(max(S * 0.014, 0.5)))


def render(S):
    simple = S <= 64
    s = cairo.ImageSurface(cairo.FORMAT_ARGB32, S, S)
    c = cairo.Context(s)
    c.scale(S / 1024, S / 1024)
    if simple:
        global BADGE
        BADGE = (580, 676, 232)  # larger badge so the kolam survives at 16-64 px
    else:
        BADGE = (600, 694, 196)
    draw(c, simple=simple, label=S >= 128)
    buf = io.BytesIO()
    s.write_to_png(buf)
    page = Image.open(io.BytesIO(buf.getvalue())).convert("RGBA")
    return Image.alpha_composite(shadow(S), page)


def main():
    iconset = os.path.join(OUT, "DocumentIcon.iconset")
    shutil.rmtree(iconset, ignore_errors=True)
    os.makedirs(iconset)
    for s in (16, 32, 128, 256, 512):
        render(s).save(f"{iconset}/icon_{s}x{s}.png")
        render(s * 2).save(f"{iconset}/icon_{s}x{s}@2x.png")
    icns = os.path.join(OUT, "DocumentIcon.icns")
    if shutil.which("iconutil"):
        subprocess.check_call(["iconutil", "-c", "icns", iconset, "-o", icns])
    else:
        render(1024).save(icns, format="ICNS", append_images=[render(x) for x in (16, 32, 64, 128, 256, 512)])
    sv = cairo.SVGSurface(os.path.join(OUT, "DocumentIcon.svg"), 1024, 1024)
    c = cairo.Context(sv)
    global BADGE
    BADGE = (600, 694, 196)
    draw(c)
    sv.finish()
    # preview sheet: 512, 128, 64, 32, 16 on light and dark
    sheet = Image.new("RGBA", (1000, 620), (0, 0, 0, 0))
    for row, bg in enumerate((rgb("rice"), rgb("earth"))):
        band = Image.new("RGBA", (1000, 310), tuple(int(v * 255) for v in bg) + (255,))
        x = 12
        for sz in (256, 128, 64, 32, 16):
            band.alpha_composite(render(sz), (x, 12))
            x += sz + 24
        sheet.alpha_composite(band, (0, row * 310))
    sheet.save(os.path.join(OUT, "DocumentIcon-preview.png"))
    print("ok")


if __name__ == "__main__":
    main()
