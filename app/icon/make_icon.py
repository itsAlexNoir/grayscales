#!/usr/bin/env python3
"""Draws the app icon and writes it for both apps.

    python3 app/icon/make_icon.py      (needs rsvg-convert and magick)

The motif is a studio palette set with a value string: five greys mixed from
light to dark, as laid out before painting a value study.
"""
import math
import random
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
IOS = HERE.parent / "iosApp/Grayscales/Assets.xcassets"
RES = HERE.parent / "androidApp/app/src/main/res"

GROUND = "#2B2420"
WOOD, WOOD_EDGE = "#BE8148", "#7A4A26"
# Each paint: body, lit ridge, shaded side.
PAINTS = [
    ("#EDE8DE", "#FFFFFF", "#CBC4B7"),
    ("#BDB7AD", "#DAD5CC", "#979188"),
    ("#8A847C", "#ABA59C", "#67625B"),
    ("#57524D", "#7B756E", "#3B3733"),
    ("#26221F", "#57514B", "#110F0E"),
]
TILT = math.radians(-16)
CX, CY, RX, RY = 512, 506, 418, 338


def spline(points):
    """Closed smooth path through points (Catmull-Rom as cubic Beziers)."""
    n = len(points)
    d = "M%.1f,%.1f" % points[0]
    for i in range(n):
        a, b, c, e = (points[(i + k) % n] for k in (-1, 0, 1, 2))
        d += "C%.1f,%.1f %.1f,%.1f %.1f,%.1f" % (
            b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6,
            c[0] - (e[0] - b[0]) / 6, c[1] - (e[1] - b[1]) / 6, *c)
    return d + "Z"


def on_palette(deg, scale=1.0, dy=0.0):
    """Point at an angle round the tilted oval; scale 1 is the rim."""
    t = math.radians(deg)
    x, y = RX * scale * math.cos(t), RY * scale * math.sin(t)
    return (CX + x * math.cos(TILT) - y * math.sin(TILT),
            CY + x * math.sin(TILT) + y * math.cos(TILT) + dy)


def evenly(start, end, count, scale):
    """Points at equal distances along an arc, which equal angles would not give."""
    arc = [on_palette(start + (end - start) * i / 400, scale) for i in range(401)]
    run = [0.0]
    for a, b in zip(arc, arc[1:]):
        run.append(run[-1] + math.dist(a, b))
    return [arc[min(range(401), key=lambda j: abs(run[j] - run[-1] * k / (count - 1)))]
            for k in range(count)]


def outline(dy=0.0):
    def rim(deg):  # the notch where the fingers hold the palette
        return 1 - 0.34 * math.exp(-(((deg - 64) / 19) ** 2))
    return spline([on_palette(a, rim(a), dy) for a in range(0, 360, 6)])


def oval(cx, cy, rx, ry, deg=0.0):
    r = math.radians(deg)
    return spline([(cx + rx * math.cos(t) * math.cos(r) - ry * math.sin(t) * math.sin(r),
                    cy + rx * math.cos(t) * math.sin(r) + ry * math.sin(t) * math.cos(r))
                   for t in (math.tau * i / 16 for i in range(16))])


def dab(cx, cy, r, seed):
    rnd = random.Random(seed)
    return spline([(cx + r * k * math.cos(t), cy + r * k * math.sin(t))
                   for t, k in ((math.tau * i / 9, rnd.uniform(0.9, 1.1)) for i in range(9))])


def shapes():
    """(path, colour) from back to front, on a 1024 square."""
    hx, hy = on_palette(22, 0.60)
    hole = oval(hx, hy, 66, 50, -30)
    out = [(outline(30), WOOD_EDGE), (outline(), WOOD)]
    out += [(hole, WOOD_EDGE), (oval(hx + 4, hy + 12, 60, 42, -30), GROUND)]
    r = 80
    for i, ((x, y), (body, lit, shade)) in enumerate(zip(evenly(150, 324, 5, 0.69), PAINTS)):
        out += [(dab(x + 5, y + 12, r, i + 3), shade), (dab(x, y, r * 0.96, i + 3), body),
                (oval(x - 22, y - 28, 34, 15, -32), lit)]
    return out


def svg(items, ground=True):
    body = '<rect width="1024" height="1024" fill="%s"/>' % GROUND if ground else ""
    body += "".join('<path d="%s" fill="%s"/>\n' % s for s in items)
    return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">%s</svg>\n' % body


def vector(items):
    """Android adaptive layer: 108dp, of which launchers show the middle 72dp."""
    paths = "".join('        <path android:fillColor="%s" android:pathData="%s" />\n' % (c, d)
                    for d, c in items)
    return ("""<?xml version="1.0" encoding="utf-8"?>
<!-- Written by app/icon/make_icon.py -->
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp" android:height="108dp"
    android:viewportWidth="1536" android:viewportHeight="1536">
    <group android:translateX="256" android:translateY="256"
        android:pivotX="512" android:pivotY="512"
        android:scaleX="0.94" android:scaleY="0.94">
%s    </group>
</vector>
""" % paths)


def monochrome():
    """One-colour layer for themed icons: the launcher uses only its alpha."""
    hx, hy = on_palette(22, 0.60)
    holes = [oval(hx, hy, 66, 50, -30)]
    holes += [dab(x, y, 70, i + 3) for i, (x, y) in enumerate(evenly(150, 324, 5, 0.69))]
    path = '        <path android:fillColor="#FFFFFF" android:fillType="evenOdd"'
    return vector([(outline() + "".join(holes), "#FFFFFF")]).replace(
        '        <path android:fillColor="#FFFFFF"', path)


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


if __name__ == "__main__":
    art = shapes()
    write(HERE / "icon.svg", svg(art))

    info = '"info" : { "author" : "xcode", "version" : 1 }'
    write(IOS / "Contents.json", "{ %s }\n" % info)
    write(IOS / "AppIcon.appiconset/Contents.json",
          '{\n  "images" : [\n    { "filename" : "icon-1024.png", "idiom" : "universal", '
          '"platform" : "ios", "size" : "1024x1024" }\n  ],\n  %s\n}\n' % info)
    # The App Store refuses an icon with an alpha channel, so flatten it.
    png = subprocess.run(["rsvg-convert", "-w", "1024", HERE / "icon.svg"],
                         check=True, capture_output=True).stdout
    subprocess.run(["magick", "-", "-alpha", "off", "-strip",
                    "PNG24:%s" % (IOS / "AppIcon.appiconset/icon-1024.png")],
                   check=True, input=png)

    # The launch screen: the palette alone, 240pt wide, on the icon's ground.
    launch = IOS / "Launch.imageset"
    launch.mkdir(parents=True, exist_ok=True)
    images = []
    for k in (1, 2, 3):
        name = "launch@%dx.png" % k
        images.append('    { "filename" : "%s", "idiom" : "universal", "scale" : "%dx" }' % (name, k))
        subprocess.run(["rsvg-convert", "-w", str(240 * k), "-o", launch / name],
                       check=True, input=svg(art, ground=False).encode())
    write(launch / "Contents.json",
          '{\n  "images" : [\n%s\n  ],\n  %s\n}\n' % (",\n".join(images), info))
    r, g, b = (GROUND[i:i + 2] for i in (1, 3, 5))
    write(IOS / "LaunchGround.colorset/Contents.json",
          '{\n  "colors" : [\n    { "idiom" : "universal", "color" : { "color-space" : "srgb", '
          '"components" : { "red" : "0x%s", "green" : "0x%s", "blue" : "0x%s", "alpha" : "1.000" } } }'
          '\n  ],\n  %s\n}\n' % (r, g, b, info))

    write(RES / "drawable/ic_launcher_foreground.xml", vector(art))
    write(RES / "drawable/ic_launcher_monochrome.xml", monochrome())
    write(RES / "values/ic_launcher_background.xml",
          '<resources>\n    <color name="ic_launcher_background">%s</color>\n</resources>\n' % GROUND)
    write(RES / "mipmap-anydpi/ic_launcher.xml", """<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/ic_launcher_background" />
    <foreground android:drawable="@drawable/ic_launcher_foreground" />
    <monochrome android:drawable="@drawable/ic_launcher_monochrome" />
</adaptive-icon>
""")
