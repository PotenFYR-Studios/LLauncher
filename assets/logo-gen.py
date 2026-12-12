"""LLauncher doodle logo generator (v2).

    python3 assets/logo-gen.py assets/logo.svg      # variant b, seed 23: the shipped logo
    python3 assets/logo-gen.py <out.svg> [variant] [seed]

Variants: a (palm, smaller sun), b (palm, larger sun; the shipped one),
c (no palm). Render PNGs with rsvg-convert, e.g.
`rsvg-convert -w 256 -h 256 assets/logo.svg -o assets/logo-256.png`.

Hand-drawn ("doodle") strokes: every line is drawn twice with a small random
wobble, like ink over a pencil sketch. The seed fixes the wobble so the logo
is reproducible.
"""
import math, random, sys

OUT = sys.argv[1]
VARIANT = sys.argv[2] if len(sys.argv) > 2 else "b"
random.seed(int(sys.argv[3]) if len(sys.argv) > 3 else 23)

S = 512
out = []
INK = "#140a1c"


def jitter_path(points, amp=1.6, closed=False):
    pts = [(x + random.uniform(-amp, amp), y + random.uniform(-amp, amp)) for x, y in points]
    d = f"M{pts[0][0]:.1f},{pts[0][1]:.1f} "
    for i in range(1, len(pts)):
        (x0, y0), (x1, y1) = pts[i - 1], pts[i]
        cx = (x0 + x1) / 2 + random.uniform(-amp, amp) * 0.6
        cy = (y0 + y1) / 2 + random.uniform(-amp, amp) * 0.6
        d += f"Q{cx:.1f},{cy:.1f} {x1:.1f},{y1:.1f} "
    if closed:
        d += "Z"
    return d


def sketch(points, color, width, passes=2, amp=1.6, closed=False, opacity=1.0):
    for p in range(passes):
        w = width if p == 0 else max(1.5, width * 0.45)
        o = opacity if p == 0 else opacity * 0.5
        out.append(
            f'<path d="{jitter_path(points, amp, closed)}" fill="none" stroke="{color}" '
            f'stroke-width="{w:.1f}" stroke-linecap="round" stroke-linejoin="round" opacity="{o:.2f}"/>'
        )


def fill_shape(points, color, amp=1.2, opacity=1.0):
    out.append(f'<path d="{jitter_path(points, amp, True)}" fill="{color}" opacity="{opacity:.2f}"/>')


def circle_pts(cx, cy, r, n=32):
    return [(cx + r * math.cos(2 * math.pi * i / n), cy + r * math.sin(2 * math.pi * i / n)) for i in range(n + 1)]


def rrect_pts(x, y, w, h, r, n=8):
    pts = []
    for cx, cy, a0 in [(x + w - r, y + r, -math.pi / 2), (x + w - r, y + h - r, 0),
                       (x + r, y + h - r, math.pi / 2), (x + r, y + r, math.pi)]:
        pts += [(cx + r * math.cos(a0 + math.pi / 2 * i / n), cy + r * math.sin(a0 + math.pi / 2 * i / n)) for i in range(n + 1)]
    return pts + [pts[0]]


def leaf(base, ang, length, droop, width):
    """A filled, curved palm frond with an ink outline and a midrib."""
    a = math.radians(ang)
    ux, uy = math.cos(a), math.sin(a)
    nx, ny = -uy, ux
    spine = []
    for i in range(9):
        t = i / 8
        spine.append((base[0] + ux * length * t, base[1] + uy * length * t + droop * t * t))
    upper, lower = [], []
    for i, (x, y) in enumerate(spine):
        t = i / 8
        w = width * math.sin(math.pi * min(1, t * 1.1)) * (1 - 0.35 * t)
        upper.append((x + nx * w, y + ny * w))
        lower.append((x - nx * w, y - ny * w))
    shape = upper + lower[::-1]
    fill_shape(shape, "#2ee89a", amp=1.0)
    sketch(shape + [shape[0]], INK, 5, passes=1, amp=1.0)
    sketch(spine[:-1], "#b8ffd9", 2.5, passes=1, amp=0.8, opacity=0.8)


# ---------------------------------------------------------------- layout
CARD = (32, 32, 448, 448, 112)
SUN = {"a": (256, 236, 124), "b": (262, 232, 128), "c": (256, 230, 136)}[VARIANT]
PALM = VARIANT in ("a", "b")

out.append(f'<svg xmlns="http://www.w3.org/2000/svg" width="{S}" height="{S}" viewBox="0 0 {S} {S}">')
sx, sy, sr = SUN
out.append(f'''<defs>
 <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#1a0d2e"/><stop offset="0.58" stop-color="#3b1240"/><stop offset="1" stop-color="#0f2236"/>
 </linearGradient>
 <linearGradient id="sun" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#ffd166"/><stop offset="0.55" stop-color="#ff8a4c"/><stop offset="1" stop-color="#ff3d8b"/>
 </linearGradient>
 <radialGradient id="glow" cx="0.5" cy="0.5" r="0.5">
  <stop offset="0" stop-color="#ff6fa8" stop-opacity="0.55"/><stop offset="1" stop-color="#ff6fa8" stop-opacity="0"/>
 </radialGradient>
 <clipPath id="card"><rect x="{CARD[0]}" y="{CARD[1]}" width="{CARD[2]}" height="{CARD[3]}" rx="{CARD[4]}"/></clipPath>
 <clipPath id="sunclip"><circle cx="{sx}" cy="{sy}" r="{sr}"/></clipPath>
</defs>''')

out.append(f'<rect x="{CARD[0]}" y="{CARD[1]}" width="{CARD[2]}" height="{CARD[3]}" rx="{CARD[4]}" fill="url(#bg)"/>')
out.append('<g clip-path="url(#card)">')

# Glow behind the sun, then the sun with retro cut lines.
out.append(f'<circle cx="{sx}" cy="{sy}" r="{sr * 1.55:.0f}" fill="url(#glow)"/>')
out.append(f'<circle cx="{sx}" cy="{sy}" r="{sr}" fill="url(#sun)"/>')
out.append('<g clip-path="url(#sunclip)">')
for i in range(5):
    y = sy + sr * (0.44 + 0.13 * i)
    h = 4.5 + i * 2.4
    out.append(f'<path d="{jitter_path([(sx - sr - 10, y), (sx, y + 1), (sx + sr + 10, y)], 1.0)}" '
               f'stroke="#3b1240" stroke-width="{h:.1f}" fill="none" stroke-linecap="round"/>')
out.append('</g>')
sketch(circle_pts(sx, sy, sr + 1), "#ffe2b0", 4.5, passes=2, amp=1.4, opacity=0.9)

# Sea: a dark band with doodled waves.
fill_shape([(20, 372), (150, 366), (300, 370), (492, 364), (492, 492), (20, 492)], "#0e1c33", amp=1.5)
for i, (y, x0, x1) in enumerate([(382, 60, 452), (404, 96, 420), (426, 140, 380), (446, 186, 330)]):
    pts = [(x0 + (x1 - x0) * t / 8, y + 3.5 * math.sin(t * 1.6 + i)) for t in range(9)]
    sketch(pts, "#43d9ff", 5.5 - i * 0.8, passes=2, amp=1.2, opacity=0.95 - i * 0.14)
# Sun reflection on the water.
for i, (y, half) in enumerate([(392, 70), (414, 48), (436, 28)]):
    sketch([(sx - half, y), (sx + half, y)], "#ffb36b", 4 - i * 0.8, passes=1, amp=1.0, opacity=0.75 - i * 0.18)

# Palm tree, leaning in from the left.
if PALM:
    bx = 128 if VARIANT == "a" else 138
    trunk = [(bx + 18 * math.sin(t / 8 * 1.4) - t * 2.4, 394 - t * 27) for t in range(9)]
    for i in range(len(trunk) - 1):
        w = 19 - i * 1.1
        sketch([trunk[i], trunk[i + 1]], INK, w + 6, passes=1, amp=0.6)
        sketch([trunk[i], trunk[i + 1]], "#ffcf99", w, passes=1, amp=0.6)
    for i in range(1, len(trunk) - 1):  # bark rings
        x, y = trunk[i]
        sketch([(x - 6, y - 2), (x + 6, y + 2)], "#8a4b3a", 2.5, passes=1, amp=0.6)
    top = trunk[-1]
    for ang, length, droop, width in [(-176, 104, 70, 15), (-146, 100, 40, 15), (-112, 76, 14, 13),
                                      (-70, 84, 18, 14), (-34, 110, 42, 16), (-6, 90, 66, 14)]:
        leaf(top, ang, length, droop, width)
    out.append(f'<circle cx="{top[0] + 4:.1f}" cy="{top[1] + 8:.1f}" r="7" fill="#7a3b2a" stroke="{INK}" stroke-width="3"/>')

out.append('</g>')

# Play button: the launcher part. A bold white triangle with an ink outline.
px = sx + (14 if PALM else 8)
size = sr * (0.86 if PALM else 0.9)
tri = [(px - size * 0.42, sy - size * 0.55), (px + size * 0.62, sy), (px - size * 0.42, sy + size * 0.55)]
tri_r = []  # slightly rounded corners
for i in range(3):
    a, b, c = tri[i - 1], tri[i], tri[(i + 1) % 3]
    tri_r += [(b[0] + (a[0] - b[0]) * 0.12, b[1] + (a[1] - b[1]) * 0.12), b,
              (b[0] + (c[0] - b[0]) * 0.12, b[1] + (c[1] - b[1]) * 0.12)]
shadow = [(x + 7, y + 8) for x, y in tri_r]
fill_shape(shadow, INK, amp=0.8, opacity=0.45)
fill_shape(tri_r, "#ffffff", amp=0.8)
sketch(tri_r + [tri_r[0]], INK, 8, passes=1, amp=1.0)
sketch([(px - size * 0.28, sy - size * 0.30), (px - size * 0.28, sy + size * 0.05)], "#ffd6e7", 4, passes=1, amp=0.6, opacity=0.9)

# Sparkles.
for cx, cy, r in [(404, 100, 15), (440, 270, 8), (330, 70, 6)]:
    sketch([(cx - r, cy), (cx + r, cy)], "#ffffff", 4, passes=1, amp=0.8)
    sketch([(cx, cy - r), (cx, cy + r)], "#ffffff", 4, passes=1, amp=0.8)

# Hand-drawn card outline.
sketch(rrect_pts(*CARD), "#ff3d8b", 9, passes=2, amp=1.8)

out.append('</svg>')
open(OUT, "w").write("\n".join(out))
