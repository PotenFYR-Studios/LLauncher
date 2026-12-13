"""LLauncher doodle mark generator (v4): a hand-drawn "LL".

    python3 assets/logo-gen.py assets/logo.svg [variant] [seed]

Variants: a (letters straight), b (letters tilted and overlapping, the shipped
one), c (letters with an underline). Render the PNGs with rsvg-convert:

    rsvg-convert -w 512 -h 512 assets/logo.svg -o assets/logo-512.png
    rsvg-convert -w 256 -h 256 assets/logo.svg -o assets/logo-256.png
    rsvg-convert -w 96  -h 96  assets/logo.svg -o assets/logo-96.png

The mark is the monogram and nothing else: two L's, drawn the way they would be
sketched with a marker, each stroke painted twice with a small seed-fixed
wobble and an ink edge wider than the fill. Everything else is one flat card
and one soft glow, so nothing competes with the letters at 96 px.
"""
import math
import random
import sys

OUT = sys.argv[1]
VARIANT = sys.argv[2] if len(sys.argv) > 2 else "b"
random.seed(int(sys.argv[3]) if len(sys.argv) > 3 else 11)

S = 512
INK = "#180a20"
ACCENT = "#ff3d8b"
GLYPH_W = 40.0

out = []


def jitter_path(points, amp=1.3, closed=False):
    pts = [(x + random.uniform(-amp, amp), y + random.uniform(-amp, amp)) for x, y in points]
    d = f"M{pts[0][0]:.1f},{pts[0][1]:.1f} "
    for i in range(1, len(pts)):
        (x0, y0), (x1, y1) = pts[i - 1], pts[i]
        cx = (x0 + x1) / 2 + random.uniform(-amp, amp) * 0.5
        cy = (y0 + y1) / 2 + random.uniform(-amp, amp) * 0.5
        d += f"Q{cx:.1f},{cy:.1f} {x1:.1f},{y1:.1f} "
    if closed:
        d += "Z"
    return d


def stroke(points, color, width, amp=1.3, opacity=1.0, closed=False):
    out.append(
        f'<path d="{jitter_path(points, amp, closed)}" fill="none" stroke="{color}" '
        f'stroke-width="{width:.1f}" stroke-linecap="round" stroke-linejoin="round" opacity="{opacity:.2f}"/>'
    )


def fill(points, color, amp=1.1, opacity=1.0):
    out.append(f'<path d="{jitter_path(points, amp, True)}" fill="{color}" opacity="{opacity:.2f}"/>')


def rrect(x, y, w, h, r, n=8):
    pts = []
    for cx, cy, a0 in [(x + w - r, y + r, -math.pi / 2), (x + w - r, y + h - r, 0),
                       (x + r, y + h - r, math.pi / 2), (x + r, y + r, math.pi)]:
        pts += [(cx + r * math.cos(a0 + math.pi / 2 * i / n), cy + r * math.sin(a0 + math.pi / 2 * i / n)) for i in range(n + 1)]
    return pts + [pts[0]]


def marker(pts, w, color, amp=1.5):
    """A marker stroke: an irregular filled band along the centreline, so the
    thickness wanders the way a felt tip does, then an ink outline on top."""
    left, right = [], []
    for i, (x, y) in enumerate(pts):
        x0, y0 = pts[max(i - 1, 0)]
        x1, y1 = pts[min(i + 1, len(pts) - 1)]
        dx, dy = x1 - x0, y1 - y0
        n = math.hypot(dx, dy) or 1.0
        nx, ny = -dy / n, dx / n
        ww = w / 2 * random.uniform(0.92, 1.08)
        left.append((x + nx * ww, y + ny * ww))
        right.append((x - nx * ww, y - ny * ww))
    shape = left + right[::-1]
    fill(shape, color, amp=amp)
    stroke(shape + [shape[0]], INK, 8.5, amp=amp, closed=True)


def letter_l(x, y, w, h, tilt, lean=3.5):
    """One L in a single pen stroke: down the stem (a touch of lean, so the
    line bows like a hand drew it), round the corner, out along the foot."""
    pts = [(x, y), (x + lean, y + h * 0.4), (x + lean * 0.3, y + h * 0.85), (x, y + h),
           (x + w * 0.5, y + h - 1), (x + w, y + h - 2)]
    cx, cy = x + w / 2, y + h / 2
    a = math.radians(tilt)
    return [((px - cx) * math.cos(a) - (py - cy) * math.sin(a) + cx,
             (px - cx) * math.sin(a) + (py - cy) * math.cos(a) + cy) for px, py in pts]


# ------------------------------------------------------------------ layout
CARD = (26, 26, 460, 460, 118)
TILT = {"a": (0.0, 0.0), "b": (-1.5, 1.0), "c": (-1.0, 0.8)}[VARIANT]

# Two L's on one baseline, with a gap wide enough that the ink edges never
# touch: the first foot ends at 256, the second stem starts at 298.
letters = [
    letter_l(118, 154, 96, 200, TILT[0]),
    letter_l(300, 158, 96, 200, TILT[1]),
]


out.append(f'<svg xmlns="http://www.w3.org/2000/svg" width="{S}" height="{S}" viewBox="0 0 {S} {S}">')
out.append(
    '''<defs>
 <linearGradient id="bg" x1="0" y1="0" x2="0.3" y2="1">
  <stop offset="0" stop-color="#241035"/><stop offset="0.55" stop-color="#2b1030"/><stop offset="1" stop-color="#101a30"/>
 </linearGradient>
 <radialGradient id="glow" cx="0.5" cy="0.45" r="0.55">
  <stop offset="0" stop-color="''' + ACCENT + '''" stop-opacity="0.22"/>
  <stop offset="0.6" stop-color="''' + ACCENT + '''" stop-opacity="0.06"/>
  <stop offset="1" stop-color="''' + ACCENT + '''" stop-opacity="0"/>
 </radialGradient>
 <clipPath id="card"><rect x="''' + str(CARD[0]) + '''" y="''' + str(CARD[1]) + '''" width="''' + str(CARD[2]) + '''" height="''' + str(CARD[3]) + '''" rx="''' + str(CARD[4]) + '''"/></clipPath>
</defs>'''
)

out.append(f'<rect x="{CARD[0]}" y="{CARD[1]}" width="{CARD[2]}" height="{CARD[3]}" rx="{CARD[4]}" fill="url(#bg)"/>')
out.append('<g clip-path="url(#card)">')
out.append(f'<circle cx="256" cy="250" r="210" fill="url(#glow)"/>')

# Ink edge under every stroke, then the accent on top. A thin pencil line down
# the middle of each stroke is what makes it read as drawn rather than as a
# neon tube.
for pts in letters:
    marker(pts, GLYPH_W, ACCENT, amp=1.4)
# A pencil line just off the mark: the underdrawing a doodle keeps.
for pts in letters:
    stroke([(px - 6, py - 5) for px, py in pts], INK, 2.6, amp=1.6, opacity=0.16)


if VARIANT == "c":
    y = 142 + 208 + 40
    stroke([(152, y), (256, y + 8), (360, y - 3)], ACCENT, 16, amp=1.6, opacity=0.95)

out.append('</g>')

out.append('</svg>')
open(OUT, "w").write("\n".join(out))
print(f"wrote {OUT} ({VARIANT})")
