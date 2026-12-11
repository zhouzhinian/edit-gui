#!/usr/bin/env python3
"""Generate the Edit GUI app icon at several sizes.

The icon is drawn from scratch with distance-field coverage and 4x supersampling,
so the shapes stay crisp at 256 px and the tiny sizes get a simplified mark
instead of a mush of downscaled text.

    ./packaging/make-icons.py [OUTPUT_DIR]

Writes <OUTPUT_DIR>/edit-gui.png (256 px master, embedded in the binary) and
<OUTPUT_DIR>/icons/<size>/edit-gui.png for every size in SIZES.
"""

import math
import os
import struct
import sys
import zlib

BG = (0x1D, 0x1D, 0x24)
BORDER = (0x6B, 0x8C, 0xFF)
TEXT = (0xF0, 0x93, 0x2B)
MARK = (0x6B, 0x8C, 0xFF)
LINES = (0x40, 0x40, 0x4B)

SIZES = [256, 128, 64, 48, 32, 24, 16]
SS = 4  # supersampling factor


# --------------------------------------------------------------------------
# tiny canvas
# --------------------------------------------------------------------------
class Canvas:
    def __init__(self, size):
        self.size = size
        # straight-alpha RGBA, float 0..1
        self.px = [[0.0, 0.0, 0.0, 0.0] for _ in range(size * size)]

    def paint(self, x0, y0, x1, y1, coverage, color):
        """Composite `color` with per-pixel `coverage(x, y)` inside a bbox."""
        r, g, b = (c / 255.0 for c in color)
        size = self.size
        x0 = max(0, int(x0))
        y0 = max(0, int(y0))
        x1 = min(size, int(math.ceil(x1)) + 1)
        y1 = min(size, int(math.ceil(y1)) + 1)
        for y in range(y0, y1):
            py = y + 0.5
            row = y * size
            for x in range(x0, x1):
                a_s = coverage(x + 0.5, py)
                if a_s <= 0.001:
                    continue
                a_s = min(1.0, a_s)
                dst = self.px[row + x]
                a_d = dst[3]
                out_a = a_s + a_d * (1.0 - a_s)
                if out_a <= 0.0:
                    continue
                for i, s in enumerate((r, g, b)):
                    dst[i] = (s * a_s + dst[i] * a_d * (1.0 - a_s)) / out_a
                dst[3] = out_a

    def downsample(self, factor):
        size = self.size // factor
        out = bytearray(size * size * 4)
        area = factor * factor
        for y in range(size):
            for x in range(size):
                r = g = b = a = 0.0
                for sy in range(factor):
                    base = (y * factor + sy) * self.size + x * factor
                    for sx in range(factor):
                        p = self.px[base + sx]
                        r += p[0] * p[3]
                        g += p[1] * p[3]
                        b += p[2] * p[3]
                        a += p[3]
                o = (y * size + x) * 4
                if a > 0:
                    out[o] = int(round(r / a * 255))
                    out[o + 1] = int(round(g / a * 255))
                    out[o + 2] = int(round(b / a * 255))
                    out[o + 3] = int(round(a / area * 255))
        return size, bytes(out)


# --------------------------------------------------------------------------
# coverage helpers
# --------------------------------------------------------------------------
def clamp01(v):
    return 0.0 if v < 0.0 else 1.0 if v > 1.0 else v


def round_rect_cov(px, py, x0, y0, x1, y1, radius):
    cx = min(max(px, x0 + radius), x1 - radius)
    cy = min(max(py, y0 + radius), y1 - radius)
    d = math.hypot(px - cx, py - cy)
    return clamp01(radius - d + 0.5)


def ring_cov(px, py, x0, y0, x1, y1, radius, width):
    outer = round_rect_cov(px, py, x0, y0, x1, y1, radius)
    inner = round_rect_cov(
        px, py, x0 + width, y0 + width, x1 - width, y1 - width, max(radius - width, 0.5)
    )
    return clamp01(outer - inner)


def seg_dist(px, py, ax, ay, bx, by):
    dx = bx - ax
    dy = by - ay
    length2 = dx * dx + dy * dy
    if length2 <= 1e-9:
        return math.hypot(px - ax, py - ay)
    t = clamp01(((px - ax) * dx + (py - ay) * dy) / length2)
    return math.hypot(px - (ax + t * dx), py - (ay + t * dy))


def seg_cov(px, py, ax, ay, bx, by, width):
    return clamp01((width * 0.5 - seg_dist(px, py, ax, ay, bx, by)) + 0.5)


def arc_cov(px, py, cx, cy, radius, start, end, width):
    """Coverage of a stroked circular arc (angles in radians)."""
    ang = math.atan2(py - cy, px - cx)
    if ang < start:
        ang += 2 * math.pi
    if ang > end:
        # outside the arc: distance to the nearer end point
        a0x = cx + radius * math.cos(start)
        a0y = cy + radius * math.sin(start)
        a1x = cx + radius * math.cos(end)
        a1y = cy + radius * math.sin(end)
        d = min(math.hypot(px - a0x, py - a0y), math.hypot(px - a1x, py - a1y))
    else:
        d = abs(math.hypot(px - cx, py - cy) - radius)
    return clamp01((width * 0.5 - d) + 0.5)


# --------------------------------------------------------------------------
# icon design
# --------------------------------------------------------------------------
def draw_icon(size, simple):
    s = size * SS
    canvas = Canvas(s)

    # outer square
    inset = s * 0.031
    radius = s * 0.225
    canvas.paint(
        0,
        0,
        s,
        s,
        lambda px, py: round_rect_cov(px, py, inset, inset, s - inset, s - inset, radius),
        BG,
    )

    # border ring
    border_w = max(s * 0.019, 1.0)
    canvas.paint(
        0,
        0,
        s,
        s,
        lambda px, py: ring_cov(
            px, py, inset, inset, s - inset, s - inset, radius, border_w
        ),
        BORDER,
    )

    if simple:
        weight = 1.25 if size <= 24 else 1.05
        draw_mark(canvas, s, cy_f=0.51, big=True, weight=weight)
    else:
        draw_wordmark(canvas, s, cap_f=0.212, top_f=0.118)
        draw_mark(canvas, s, cy_f=0.615, big=False, weight=1.05)
    return canvas


def draw_wordmark(canvas, s, cap_f, top_f):
    """Monoline 'EDIT', centred with a generous safe margin."""
    cap = cap_f * s
    stroke = cap * 0.19
    gap = cap * 0.26
    e_w = cap * 0.68
    d_w = cap * 0.52 + stroke
    i_w = stroke
    t_w = cap * 0.68
    total = e_w + gap + d_w + gap + i_w + gap + t_w
    x = (s - total) / 2.0
    y0 = top_f * s
    y1 = y0 + cap

    def stroke_seg(ax, ay, bx, by, color=TEXT, width=stroke):
        canvas.paint(
            min(ax, bx) - width,
            min(ay, by) - width,
            max(ax, bx) + width,
            max(ay, by) + width,
            lambda px, py: seg_cov(px, py, ax, ay, bx, by, width),
            color,
        )

    # E
    stroke_seg(x, y0, x, y1)
    for frac, length in ((0.0, 1.0), (0.5, 0.84), (1.0, 1.0)):
        yy = y0 + frac * (y1 - y0)
        stroke_seg(x, yy, x + e_w * length, yy)
    x += e_w + gap

    # D: stem plus a semicircular bowl
    stroke_seg(x, y0, x, y1)
    radius = (y1 - y0) / 2.0
    cy = (y0 + y1) / 2.0
    canvas.paint(
        x - stroke,
        y0 - stroke,
        x + radius + stroke,
        y1 + stroke,
        lambda px, py: arc_cov(px, py, x, cy, radius, -math.pi / 2, math.pi / 2, stroke),
        TEXT,
    )
    x += d_w + gap

    # I
    stroke_seg(x, y0, x, y1)
    x += i_w + gap

    # T
    stroke_seg(x, y0, x + t_w, y0)
    stroke_seg(x + t_w / 2.0, y0, x + t_w / 2.0, y1)


def draw_mark(canvas, s, cy_f, big, weight=1.0):
    """The '>_' prompt mark, laid out as fractions of the canvas."""
    cx = s * 0.5
    cy = s * cy_f

    if big:
        chevron = (0.24, 0.43, 0.235)   # left x, right x, half height
        thickness = s * 0.085 * weight
        caret_from, caret_to = 0.47, 0.75
        caret_y = 0.235
    else:
        chevron = (0.275, 0.455, 0.175)
        thickness = s * 0.06 * weight
        caret_from, caret_to = 0.505, 0.70
        caret_y = 0.225

    ax = s * chevron[0]
    bx = s * chevron[1]
    ay = cy - s * chevron[2]
    by = cy + s * chevron[2]
    canvas.paint(
        ax - thickness,
        ay - thickness,
        bx + thickness,
        by + thickness,
        lambda px, py: max(
            seg_cov(px, py, ax, ay, bx, cy, thickness),
            seg_cov(px, py, bx, cy, ax, by, thickness),
        ),
        MARK,
    )

    if not big:
        for yy, length in ((-0.115, 0.235), (0.0, 0.19), (0.115, 0.14)):
            ly = cy + s * yy
            lx = s * 0.515
            canvas.paint(
                lx - s * 0.02,
                ly - s * 0.02,
                lx + s * length + s * 0.02,
                ly + s * 0.02,
                lambda px, py, ly=ly, lx=lx, length=length: seg_cov(
                    px, py, lx, ly, lx + s * length, ly, s * 0.032
                ),
                LINES,
            )

    crow = cy + s * caret_y
    c0 = s * caret_from
    c1 = s * caret_to
    caret_thickness = s * ((0.062 if big else 0.055) * weight)
    canvas.paint(
        c0 - caret_thickness,
        crow - caret_thickness,
        c1 + caret_thickness,
        crow + caret_thickness,
        lambda px, py: seg_cov(px, py, c0, crow, c1, crow, caret_thickness),
        MARK,
    )



# --------------------------------------------------------------------------
# svg (scalable variant, same geometry as the 256px raster)
# --------------------------------------------------------------------------
def svg_icon():
    S = 256.0
    inset, radius, border = S * 0.031, S * 0.225, S * 0.019
    cap, top = S * 0.212, S * 0.118
    stroke = cap * 0.19
    gap = cap * 0.26
    e_w, d_w, i_w, t_w = cap * 0.68, cap * 0.52 + stroke, stroke, cap * 0.68
    total = e_w + gap + d_w + gap + i_w + gap + t_w
    x = (S - total) / 2.0
    y0, y1 = top, top + cap
    parts = []

    parts.append(
        f'<rect x="{inset:.2f}" y="{inset:.2f}" width="{S-2*inset:.2f}" height="{S-2*inset:.2f}" '
        f'rx="{radius:.2f}" fill="#1d1d24"/>'
    )
    parts.append(
        f'<rect x="{inset:.2f}" y="{inset:.2f}" width="{S-2*inset:.2f}" height="{S-2*inset:.2f}" '
        f'rx="{radius:.2f}" fill="none" stroke="#6b8cff" stroke-width="{border:.2f}"/>'
    )

    def line(ax, ay, bx, by, width=stroke, color="#f0932b"):
        parts.append(
            f'<path d="M {ax:.2f} {ay:.2f} L {bx:.2f} {by:.2f}" stroke="{color}" '
            f'stroke-width="{width:.2f}" stroke-linecap="round" fill="none"/>'
        )

    # E
    line(x, y0, x, y1)
    for frac, length in ((0.0, 1.0), (0.5, 0.84), (1.0, 1.0)):
        yy = y0 + frac * (y1 - y0)
        line(x, yy, x + e_w * length, yy)
    x += e_w + gap

    # D
    line(x, y0, x, y1)
    r = (y1 - y0) / 2.0
    cy = (y0 + y1) / 2.0
    parts.append(
        f'<path d="M {x:.2f} {y0:.2f} A {r:.2f} {r:.2f} 0 0 1 {x:.2f} {y1:.2f}" stroke="#f0932b" '
        f'stroke-width="{stroke:.2f}" fill="none"/>'
    )
    x += d_w + gap

    # I
    line(x, y0, x, y1)
    x += i_w + gap

    # T
    line(x, y0, x + t_w, y0)
    line(x + t_w / 2.0, y0, x + t_w / 2.0, y1)

    # mark
    cy = S * 0.615
    thick = S * 0.06
    ax, ay = S * 0.275, cy - S * 0.175
    bx = S * 0.455
    line(ax, ay, bx, cy, thick, "#6b8cff")
    line(bx, cy, ax, cy + S * 0.175, thick, "#6b8cff")
    for yy, length in ((-0.115, 0.235), (0.0, 0.19), (0.115, 0.14)):
        ly = cy + S * yy
        lx = S * 0.515
        line(lx, ly, lx + S * length, ly, S * 0.032, "#40404b")
    caret = S * 0.055
    line(S * 0.505, cy + S * 0.225, S * 0.70, cy + S * 0.225, caret, "#6b8cff")

    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" '
        'viewBox="0 0 256 256">\n  ' + "\n  ".join(parts) + "\n</svg>\n"
    )


def write_svg(path):
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(svg_icon())
    print(f"svg   -> {path}")


# --------------------------------------------------------------------------
# png output
# --------------------------------------------------------------------------
def write_png(path, size, rgba):
    raw = bytearray()
    stride = size * 4
    for y in range(size):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    compressed = zlib.compress(bytes(raw), 9)

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", compressed)
        + chunk(b"IEND", b"")
    )
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "wb") as handle:
        handle.write(png)


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "assets"
    for size in SIZES:
        simple = size <= 32
        canvas = draw_icon(size, simple)
        rendered_size, rgba = canvas.downsample(SS)
        assert rendered_size == size
        if size == 256:
            path = os.path.join(out, "edit-gui.png")
        else:
            path = os.path.join(out, "icons", str(size), "edit-gui.png")
        write_png(path, size, rgba)
        print(f"{size:>3} px -> {path}{'  (simple mark)' if simple else ''}")
    write_svg(os.path.join(out, "edit-gui.svg"))


if __name__ == "__main__":
    main()
