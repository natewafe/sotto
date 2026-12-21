"""Draw the Sotto mark and render every icon the app uses (all editions).

Usage:  python -I scripts/gen-sotto-icons.py
Needs the Tauri CLI that is already in node_modules (`bunx tauri icon`); nothing else.

The mark is original: a rounded square in the app's pink (#faa2ca) with a white
lowercase "s". Outputs:
  src-tauri/icons/      app, installer and window icons (tauri.conf.json and tauri.student.conf.json)
  src-tauri/resources/student/  tray icons (the file names tray.rs asks for)
  src-tauri/icons/source/*.svg   the drawings, kept so they can be edited
"""
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TAURI = os.path.join(ROOT, "src-tauri")
OUT_APP = os.path.join(TAURI, "icons")
OUT_TRAY = os.path.join(TAURI, "resources", "student")
OUT_SRC = os.path.join(OUT_APP, "source")

PINK = "#faa2ca"
# The lowercase s, one stroke with round ends (512 x 512 box).
S_PATH = "M342 188C318 142 176 138 176 212C176 284 340 236 340 312C340 388 190 384 168 330"
S_STROKE = 54
BADGE = '<circle cx="388" cy="388" r="96"{fill}/>'


def svg(body, defs=""):
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">'
            f"<defs>{defs}</defs>{body}</svg>")


def s_glyph(color):
    return (f'<path d="{S_PATH}" fill="none" stroke="{color}" stroke-width="{S_STROKE}" '
            'stroke-linecap="round" stroke-linejoin="round"/>')


def bars(color):
    # Five rounded bars: a small sound wave.
    out = ""
    for x, h in ((120, 120), (188, 220), (256, 300), (324, 220), (392, 120)):
        out += (f'<rect x="{x - 21}" y="{256 - h / 2}" width="42" height="{h}" rx="21" fill="{color}"/>')
    return out


def dots(color):
    return "".join(f'<circle cx="{x}" cy="256" r="34" fill="{color}"/>' for x in (146, 256, 366))


def app_icon():
    return svg(f'<rect x="32" y="32" width="448" height="448" rx="116" fill="{PINK}"/>' + s_glyph("#fff"))


def knocked(shape, cut, color, extra=""):
    """A solid shape with `cut` cut out of it (transparent), for one-colour tray icons."""
    defs = (f'<mask id="m"><rect width="512" height="512" fill="#fff"/>{cut}</mask>')
    return svg(f'<g mask="url(#m)">{shape.format(fill=color)}</g>{extra}', defs)


def tray_variants(color):
    square = '<rect x="32" y="32" width="448" height="448" rx="116" fill="{fill}"/>'
    circle = '<circle cx="256" cy="256" r="224" fill="{fill}"/>'
    idle = knocked(square, s_glyph("#000"), color)
    rec = knocked(circle, bars("#000"), color)
    trans = knocked(circle, dots("#000"), color)
    # Warning: idle mark with a badge in the corner, a gap ring around it, "!" cut out.
    gap = '<circle cx="388" cy="388" r="122" fill="#000"/>'
    bang = ('<rect x="372" y="326" width="32" height="64" rx="16" fill="#000"/>'
            '<circle cx="388" cy="426" r="19" fill="#000"/>')
    badge = f'<circle cx="388" cy="388" r="96" fill="{color}"/>'
    defs = (f'<mask id="m"><rect width="512" height="512" fill="#fff"/>{s_glyph("#000")}</mask>'
            f'<mask id="w"><rect width="512" height="512" fill="#fff"/>{gap}</mask>'
            f'<mask id="b"><rect width="512" height="512" fill="#fff"/>{bang}</mask>')
    warn = svg(f'<g mask="url(#w)"><g mask="url(#m)">{square.format(fill=color)}</g></g>'
               f'<g mask="url(#b)">{badge}</g>', defs)
    return idle, rec, trans, warn


def colored_variants():
    square = f'<rect x="32" y="32" width="448" height="448" rx="116" fill="{PINK}"/>'
    circle = f'<circle cx="256" cy="256" r="224" fill="{PINK}"/>'
    idle = svg(square + s_glyph("#fff"))
    rec = svg(circle + bars("#fff"))
    trans = svg(circle + dots("#fff"))
    gap = '<circle cx="388" cy="388" r="122" fill="#000"/>'
    bang = ('<rect x="372" y="326" width="32" height="64" rx="16" fill="#000"/>'
            '<circle cx="388" cy="426" r="19" fill="#000"/>')
    defs = (f'<mask id="w"><rect width="512" height="512" fill="#fff"/>{gap}</mask>'
            f'<mask id="b"><rect width="512" height="512" fill="#fff"/>{bang}</mask>')
    warn = svg(f'<g mask="url(#w)">{square}{s_glyph("#fff")}</g>'
               f'<g mask="url(#b)"><circle cx="388" cy="388" r="96" fill="{PINK}"/></g>', defs)
    return idle, rec, trans, warn


def render(svg_text, name, work):
    """Runs `tauri icon` on one drawing; returns the folder with its PNGs."""
    src = os.path.join(work, name + ".svg")
    with open(src, "w", encoding="utf-8") as f:
        f.write(svg_text)
    out = os.path.join(work, name + "-out")
    subprocess.run(["bunx", "tauri", "icon", src, "-o", out], cwd=ROOT, check=True,
                   stdout=subprocess.DEVNULL, shell=(os.name == "nt"))
    return out


def main():
    for d in (OUT_APP, OUT_TRAY, OUT_SRC):
        os.makedirs(d, exist_ok=True)
    work = tempfile.mkdtemp(prefix="sotto-icons-")
    try:
        # App, installer and window icons.
        out = render(app_icon(), "app", work)
        for f in ("32x32.png", "128x128.png", "128x128@2x.png", "icon.png", "icon.ico", "icon.icns"):
            shutil.copy(os.path.join(out, f), os.path.join(OUT_APP, f))
        shutil.copy(os.path.join(work, "app.svg"), os.path.join(OUT_SRC, "app.svg"))

        # Tray: file names match src-tauri/resources/ so src/tray.rs can swap folders.
        names = {
            "tray_idle.png": 0, "tray_recording.png": 1, "tray_transcribing.png": 2, "tray_idle_warning.png": 3,
        }
        for suffix, color in (("", "#ffffff"), ("_dark", "#1a1a1a")):
            variants = tray_variants(color)
            for base, i in names.items():
                stem = base[:-4]
                # tray_idle_warning.png -> tray_idle_warning_dark.png
                fname = f"{stem}{suffix}.png"
                out = render(variants[i], fname[:-4], work)
                shutil.copy(os.path.join(out, "64x64.png"), os.path.join(OUT_TRAY, fname))
                shutil.copy(os.path.join(work, fname[:-4] + ".svg"), os.path.join(OUT_SRC, fname[:-4] + ".svg"))
        colored = colored_variants()
        for fname, i in (("handy.png", 0), ("recording.png", 1), ("transcribing.png", 2), ("handy_warning.png", 3)):
            out = render(colored[i], fname[:-4], work)
            shutil.copy(os.path.join(out, "64x64.png"), os.path.join(OUT_TRAY, fname))
            shutil.copy(os.path.join(work, fname[:-4] + ".svg"), os.path.join(OUT_SRC, fname[:-4] + ".svg"))
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print("wrote", OUT_APP, "and", OUT_TRAY)


if __name__ == "__main__":
    sys.exit(main())
