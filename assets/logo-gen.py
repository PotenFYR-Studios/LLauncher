import math, random, sys
random.seed(7)
S = 512
out = []
def jitter_path(points, amp=3.0, closed=False):
    pts = [(x + random.uniform(-amp, amp), y + random.uniform(-amp, amp)) for x, y in points]
    d = f"M{pts[0][0]:.1f},{pts[0][1]:.1f} "
    for i in range(1, len(pts)):
        (x0, y0), (x1, y1) = pts[i-1], pts[i]
        cx, cy = (x0 + x1) / 2 + random.uniform(-amp, amp), (y0 + y1) / 2 + random.uniform(-amp, amp)
        d += f"Q{cx:.1f},{cy:.1f} {x1:.1f},{y1:.1f} "
    if closed: d += "Z"
    return d
def sketch(points, color, width, passes=2, amp=3.0, closed=False, opacity=1.0):
    for p in range(passes):
        out.append(f'<path d="{jitter_path(points, amp, closed)}" fill="none" stroke="{color}" stroke-width="{width - p*1.5:.1f}" stroke-linecap="round" stroke-linejoin="round" opacity="{opacity if p == 0 else opacity*0.55:.2f}"/>')
def circle_pts(cx, cy, r, n=28, start=0.0, end=2*math.pi):
    return [(cx + r*math.cos(start + (end-start)*i/n), cy + r*math.sin(start + (end-start)*i/n)) for i in range(n+1)]
def rrect_pts(x, y, w, h, r, n=6):
    pts = []
    for cx, cy, a0 in [(x+w-r, y+r, -math.pi/2), (x+w-r, y+h-r, 0), (x+r, y+h-r, math.pi/2), (x+r, y+r, math.pi)]:
        pts += [(cx + r*math.cos(a0 + math.pi/2*i/n), cy + r*math.sin(a0 + math.pi/2*i/n)) for i in range(n+1)]
    return pts + [pts[0]]

out.append(f'<svg xmlns="http://www.w3.org/2000/svg" width="{S}" height="{S}" viewBox="0 0 {S} {S}">')
out.append('''<defs>
 <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1b0f2a"/><stop offset="0.62" stop-color="#3a1236"/><stop offset="1" stop-color="#13202f"/></linearGradient>
 <linearGradient id="sun" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffb04a"/><stop offset="1" stop-color="#ff3d8b"/></linearGradient>
 <clipPath id="card"><rect x="36" y="36" width="440" height="440" rx="108"/></clipPath>
 <clipPath id="sunclip"><circle cx="256" cy="246" r="118"/></clipPath>
</defs>''')
# Card
out.append('<rect x="36" y="36" width="440" height="440" rx="108" fill="url(#bg)"/>')
out.append('<g clip-path="url(#card)">')
# Sun with doodled horizontal cut lines
out.append('<circle cx="256" cy="246" r="118" fill="url(#sun)" opacity="0.95"/>')
out.append('<g clip-path="url(#sunclip)">')
for i, y in enumerate([262, 286, 308, 328, 346]):
    h = 6 + i*2.4
    out.append(f'<path d="{jitter_path([(120, y), (256, y+1), (392, y)], 1.5)}" stroke="#2a1031" stroke-width="{h:.1f}" fill="none" stroke-linecap="round"/>')
out.append('</g>')
sketch(circle_pts(256, 246, 120), "#ffd29a", 5, passes=2, amp=2.5, opacity=0.9)
# Sea lines
for i, (y, x0, x1) in enumerate([(372, 70, 442), (398, 100, 410), (422, 140, 372), (444, 180, 330)]):
    sketch([(x0 + (x1-x0)*t/6, y + 4*math.sin(t*1.7)) for t in range(7)], "#3ad7ff", 6 - i*0.8, passes=2, amp=2.0, opacity=0.9 - i*0.12)
out.append('</g>')
# Palm tree (doodle) on the left
trunk = [(150 + 18*math.sin(t/8*1.3) - t*2.2, 380 - t*22) for t in range(9)]
sketch(trunk, "#120a18", 15, passes=1, amp=1.5)
sketch(trunk, "#ffe7c2", 5, passes=2, amp=1.8)
top = trunk[-1]
for ang, length, droop in [(-160, 95, 40), (-125, 85, 30), (-60, 90, 25), (-20, 100, 45), (-95, 70, 10)]:
    a = math.radians(ang)
    pts = []
    for i in range(8):
        t = i / 7
        pts.append((top[0] + math.cos(a)*length*t, top[1] + math.sin(a)*length*t + droop*t*t))
    sketch(pts, "#120a18", 13, passes=1, amp=1.2)
    sketch(pts, "#3dffa8", 5, passes=2, amp=2.0)
# Play triangle doodle (the launcher bit)
tri = [(300, 168), (388, 222), (300, 276), (300, 168)]
out.append(f'<path d="{jitter_path(tri, 1.0, True)}" fill="#ffffff" opacity="0.92"/>')
sketch(tri, "#120a18", 7, passes=1, amp=1.5)
# Sparkle doodles
for cx, cy, r in [(400, 110, 14), (118, 124, 10), (430, 300, 8)]:
    sketch([(cx - r, cy), (cx + r, cy)], "#ffffff", 4, passes=1, amp=1.0)
    sketch([(cx, cy - r), (cx, cy + r)], "#ffffff", 4, passes=1, amp=1.0)
# Hand-drawn card outline, twice, slightly off
sketch(rrect_pts(36, 36, 440, 440, 108), "#ff3d8b", 9, passes=2, amp=3.5, closed=False)
out.append('</svg>')
open(sys.argv[1], 'w').write("\n".join(out))
