"""Generates every GlassTab logo asset from one master geometry.

Writes scalable SVGs (text converted to outlines, so no font is needed to view
them), renders PNGs with headless Microsoft Edge, and builds the Windows .ico
files used by the app, tray and installer.

    py -I brand/build.py
"""
import shutil
import subprocess
import tempfile
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from PIL import Image

ROOT = Path(__file__).resolve().parent
SVG_DIR, PNG_DIR = ROOT / "svg", ROOT / "png"
APP_ICO = ROOT.parent / "assets" / "glasstab.ico"
INSTALLER_ICO = ROOT.parent / "installer" / "glasstab.ico"
EDGE = Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
FONT_SEMIBOLD = Path(r"C:\Windows\Fonts\seguisb.ttf")
FONT_REGULAR = Path(r"C:\Windows\Fonts\segoeui.ttf")

INK = "#14161E"      # tile, dark text
PAPER = "#F5F6FA"    # light text on dark
FRAME = "#DCE0EA"    # screen outline on the dark tile
BLUE = "#4A9EFF"     # the floating pane (same blue as the tray dot and Interact outline)
MUTED = "#8A8FA3"

TAGLINE = "Never leave your game."
SUBLINE = "Shorts, TikTok, Reels and more over any game. Free and open source for Windows."

# Logo B on a 96-unit grid: a landscape screen, and a portrait pane floating over its
# right edge with a gap cut out of the screen around it.
#   full  - for 40 px and up
#   small - heavier strokes and a bigger pane, hand-tuned for 16-32 px
GEOMETRY = {
    "full": dict(screen=(10, 28, 64, 46, 7), stroke=4, pane=(58, 16, 28, 50, 6), gap=4),
    "small": dict(screen=(8, 30, 66, 46, 8), stroke=9, pane=(54, 14, 34, 54, 7), gap=6),
}


def mark_bbox(variant):
    g = GEOMETRY[variant]
    x, y, w, h, _ = g["screen"]
    half = g["stroke"] / 2
    px, py, pw, ph, _ = g["pane"]
    left, top = min(x - half, px), min(y - half, py)
    return left, top, max(x + w + half, px + pw) - left, max(y + h + half, py + ph) - top


def mark(variant, frame_color, pane_color, uid, transform=""):
    """The mark as SVG elements. The gap is a mask, so it works on any background."""
    g = GEOMETRY[variant]
    x, y, w, h, r = g["screen"]
    px, py, pw, ph, pr = g["pane"]
    gap = g["gap"]
    return (
        f'<g transform="{transform}">'
        f'<mask id="gap-{uid}" maskUnits="userSpaceOnUse" x="-10" y="-10" width="116" height="116">'
        f'<rect x="-10" y="-10" width="116" height="116" fill="#fff"/>'
        f'<rect x="{px - gap}" y="{py - gap}" width="{pw + 2 * gap}" height="{ph + 2 * gap}" rx="{pr + gap}" fill="#000"/></mask>'
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="none" stroke="{frame_color}" '
        f'stroke-width="{g["stroke"]}" mask="url(#gap-{uid})"/>'
        f'<rect x="{px}" y="{py}" width="{pw}" height="{ph}" rx="{pr}" fill="{pane_color}"/></g>'
    )


class Text:
    """Turns text into SVG path outlines so logos render identically everywhere."""

    def __init__(self, font_path):
        self.font = TTFont(font_path)
        self.glyphs = self.font.getGlyphSet()
        self.cmap = self.font.getBestCmap()
        self.upm = self.font["head"].unitsPerEm
        self.cap = self.font["OS/2"].sCapHeight / self.upm
        kern = self.font["kern"].kernTables[0].kernTable if "kern" in self.font else {}
        self.kern = kern

    def width(self, text, size, tracking=0.0):
        return self._layout(text, size, tracking)[1]

    def _layout(self, text, size, tracking):
        scale = size / self.upm
        positions, cursor = [], 0.0
        for i, ch in enumerate(text):
            name = self.cmap[ord(ch)]
            positions.append((name, cursor))
            cursor += self.glyphs[name].width + tracking * self.upm
            if i + 1 < len(text):
                cursor += self.kern.get((name, self.cmap[ord(text[i + 1])]), 0)
        return positions, (cursor - tracking * self.upm) * scale

    def path(self, text, size, x, baseline, color, tracking=0.0):
        scale = size / self.upm
        positions, _ = self._layout(text, size, tracking)
        commands = []
        for name, offset in positions:
            pen = SVGPathPen(self.glyphs)
            self.glyphs[name].draw(TransformPen(pen, (scale, 0, 0, -scale, x + offset * scale, baseline)))
            commands.append(pen.getCommands())
        return f'<path fill="{color}" d="{" ".join(commands)}"/>'


SEMIBOLD, REGULAR = Text(FONT_SEMIBOLD), Text(FONT_REGULAR)
WORD_TRACKING = -0.01


def wordmark(size, x, baseline, ink):
    """'Glass' in the ink colour, 'Tab' in blue: the tab is the pane."""
    glass_w = SEMIBOLD.width("Glass", size, WORD_TRACKING)
    # Kerning across the colour split (s-T) is zero in Segoe UI, so the two halves join exactly.
    return (SEMIBOLD.path("Glass", size, x, baseline, ink, WORD_TRACKING)
            + SEMIBOLD.path("Tab", size, x + glass_w + WORD_TRACKING * size, baseline, BLUE, WORD_TRACKING))


def wordmark_width(size):
    return SEMIBOLD.width("GlassTab", size, WORD_TRACKING)


def svg(body, view, size=None):
    x, y, w, h = view
    dims = f' width="{size[0]}" height="{size[1]}"' if size else ""
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x:g} {y:g} {w:g} {h:g}"{dims} '
            f'role="img" aria-label="GlassTab">{body}</svg>\n')


# ---------- variations ----------

def icon_tile(variant, tile=INK):
    """App icon: the mark on a rounded dark tile, centred."""
    bx, by, bw, bh = mark_bbox(variant)
    dx, dy = 48 - (bx + bw / 2), 48 - (by + bh / 2)
    body = f'<rect width="96" height="96" rx="22" fill="{tile}"/>' + mark(variant, FRAME, BLUE, f"tile-{variant}", f"translate({dx:g} {dy:g})")
    return body, (0, 0, 96, 96)


def mark_only(variant, frame_color, pane_color=BLUE, uid="m"):
    return mark(variant, frame_color, pane_color, uid), mark_bbox(variant)


def horizontal(variant, ink, frame, uid):
    """Mark + wordmark on one line: navbars, headers, sidebars, documents."""
    bx, by, bw, bh = mark_bbox(variant)
    size = bh * 0.56 / SEMIBOLD.cap
    gap = bh * 0.34
    baseline = by + bh / 2 + bh * 0.56 / 2
    body = mark(variant, frame, BLUE, uid) + wordmark(size, bx + bw + gap, baseline, ink)
    return body, (bx, by, bw + gap + wordmark_width(size), bh)


def tile_horizontal(ink, uid, tile=INK):
    """App-icon tile + wordmark: expanded sidebars and app headers."""
    tile, _ = icon_tile("small", tile)
    size = 96 * 0.42 / SEMIBOLD.cap
    gap = 26
    body = tile + wordmark(size, 96 + gap, 48 + 96 * 0.42 / 2, ink)
    return body, (0, 0, 96 + gap + wordmark_width(size), 96)


def vertical(ink, frame, uid, tagline=False):
    """Mark above the wordmark: splash screens, square spaces, open layouts."""
    bx, by, bw, bh = mark_bbox("full")
    # Wordmark about 1.5x the mark's width: the mark leads, the name supports it.
    size = bw * 1.5 / wordmark_width(1)
    word_w = wordmark_width(size)
    width = max(bw, word_w)
    mark_x = (width - bw) / 2 - bx
    baseline = bh + bh * 0.3 + size * SEMIBOLD.cap
    body = mark("full", frame, BLUE, uid, f"translate({mark_x:g} {-by:g})") + wordmark(size, (width - word_w) / 2, baseline, ink)
    height = baseline + bh * 0.12
    if tagline:
        t_size = size * 0.42
        t_w = REGULAR.width(TAGLINE, t_size)
        width = max(width, t_w)
        body = (f'<g transform="translate({(width - max(bw, word_w)) / 2:g} 0)">{body}</g>'
                + REGULAR.path(TAGLINE, t_size, (width - t_w) / 2, baseline + size * 0.85, MUTED))
        height = baseline + size * 0.85 + t_size * 0.3
    return body, (0, 0, width, height)


def banner(width, height, layout):
    """Flat dark banners. `layout` is 'wide' (lockup above tagline) or 'tall'."""
    bx, by, bw, bh = mark_bbox("full")
    body = f'<rect width="{width}" height="{height}" fill="{INK}"/>'
    if layout == "wide":
        mark_h = height * 0.22
        scale = mark_h / bh
        size = mark_h * 0.56 / SEMIBOLD.cap
        gap = mark_h * 0.34
        lock_w = bw * scale + gap + wordmark_width(size)
        x0 = (width - lock_w) / 2
        y0 = height * 0.36 - mark_h / 2
        body += mark("full", FRAME, BLUE, f"b{width}", f"translate({x0 - bx * scale:g} {y0 - by * scale:g}) scale({scale:g})")
        body += wordmark(size, x0 + bw * scale + gap, y0 + mark_h / 2 + mark_h * 0.28, PAPER)
        t_size = height * 0.075
        body += REGULAR.path(TAGLINE, t_size, (width - REGULAR.width(TAGLINE, t_size)) / 2, height * 0.66, PAPER)
        s_size = height * 0.042
        body += REGULAR.path(SUBLINE, s_size, (width - REGULAR.width(SUBLINE, s_size)) / 2, height * 0.78, MUTED)
    else:
        mark_w = width * 0.42
        scale = mark_w / bw
        y0 = height * 0.34
        body += mark("full", FRAME, BLUE, f"b{width}", f"translate({(width - mark_w) / 2 - bx * scale:g} {y0 - by * scale:g}) scale({scale:g})")
        size = width * 0.14
        body += wordmark(size, (width - wordmark_width(size)) / 2, y0 + bh * scale + size * 1.35, PAPER)
        t_size = width * 0.05
        body += REGULAR.path(TAGLINE, t_size, (width - REGULAR.width(TAGLINE, t_size)) / 2, y0 + bh * scale + size * 2.25, MUTED)
    return body, (0, 0, width, height)


def variations():
    """name -> (svg body, viewBox). Names match the usage table in brand/README.md."""
    v = {
        "glasstab-icon": icon_tile("full"),
        "glasstab-icon-small": icon_tile("small"),
        "glasstab-mark": mark_only("full", INK, uid="mk"),
        "glasstab-mark-on-dark": mark_only("full", PAPER, uid="mkd"),
        "glasstab-mark-small": mark_only("small", INK, uid="ms"),
        "glasstab-mark-small-on-dark": mark_only("small", PAPER, uid="msd"),
        "glasstab-mark-mono-black": mark_only("full", "#000", "#000", uid="mb"),
        "glasstab-mark-mono-white": mark_only("full", "#fff", "#fff", uid="mw"),
        "glasstab-horizontal": horizontal("full", INK, INK, "h"),
        "glasstab-horizontal-on-dark": horizontal("full", PAPER, PAPER, "hd"),
        "glasstab-navbar": horizontal("small", INK, INK, "n"),
        "glasstab-navbar-on-dark": horizontal("small", PAPER, PAPER, "nd"),
        "glasstab-sidebar-expanded": tile_horizontal(INK, "se"),
        # On dark sidebars a slightly lighter tile keeps the icon's edge visible.
        "glasstab-sidebar-expanded-on-dark": tile_horizontal(PAPER, "sed", tile="#262A38"),
        "glasstab-vertical": vertical(INK, INK, "v"),
        "glasstab-vertical-on-dark": vertical(PAPER, PAPER, "vd"),
        "glasstab-open-space": vertical(INK, INK, "o", tagline=True),
        "glasstab-open-space-on-dark": vertical(PAPER, PAPER, "od", tagline=True),
        "banner-github-social-1280x640": banner(1280, 640, "wide"),
        "banner-readme-1600x400": banner(1600, 400, "wide"),
        "banner-vertical-1080x1920": banner(1080, 1920, "tall"),
    }
    v["glasstab-sidebar-collapsed"] = v["glasstab-icon-small"]
    v["glasstab-wordmark"] = (wordmark(100, 0, 100 * SEMIBOLD.cap, INK), (0, 0, wordmark_width(100), 100 * SEMIBOLD.cap))
    return v


# ---------- rendering ----------

def render(body, view, width, height, out, profile):
    """Rasterises an SVG with headless Edge on a transparent background."""
    render_w, render_h = width, height
    if max(width, height) < 128:  # tiny sizes: supersample, then downscale cleanly
        factor = 8
        render_w, render_h = width * factor, height * factor
    with tempfile.NamedTemporaryFile("w", suffix=".svg", delete=False, encoding="utf-8") as tmp:
        tmp.write(svg(body, view, (render_w, render_h)))
    try:
        subprocess.run([str(EDGE), "--headless", "--disable-gpu", "--hide-scrollbars",
                        "--default-background-color=00000000", f"--window-size={render_w},{render_h}",
                        f"--user-data-dir={profile}", f"--screenshot={out}", Path(tmp.name).as_uri()],
                       check=True, capture_output=True, timeout=60)
    finally:
        Path(tmp.name).unlink()
    if (render_w, render_h) != (width, height):
        Image.open(out).resize((width, height), Image.LANCZOS).save(out)


def main():
    for d in (SVG_DIR, PNG_DIR):
        d.mkdir(parents=True, exist_ok=True)
        for old in d.iterdir():
            old.unlink()
    all_variations = variations()
    for name, (body, view) in all_variations.items():
        (SVG_DIR / f"{name}.svg").write_text(svg(body, view), encoding="utf-8")

    profile = Path(tempfile.mkdtemp(prefix="glasstab-brand-"))
    try:
        # App icon sizes: hand-tuned small mark up to 32 px, full mark above.
        icon_pngs = {}
        for size in (16, 20, 24, 32, 40, 48, 64, 128, 256, 512, 1024):
            name = "glasstab-icon-small" if size <= 32 else "glasstab-icon"
            out = PNG_DIR / f"glasstab-icon-{size}.png"
            render(*all_variations[name], size, size, out, profile)
            icon_pngs[size] = out

        # Lockups at a few common heights; banners at their native size.
        for name, heights in {
            "glasstab-horizontal": (32, 128), "glasstab-horizontal-on-dark": (32, 128),
            "glasstab-navbar": (32,), "glasstab-navbar-on-dark": (32,),
            "glasstab-sidebar-expanded": (40,), "glasstab-sidebar-expanded-on-dark": (40,),
            "glasstab-vertical": (256,), "glasstab-vertical-on-dark": (256,),
            "glasstab-open-space": (400,), "glasstab-open-space-on-dark": (400,),
            "glasstab-mark": (512,), "glasstab-mark-on-dark": (512,),
        }.items():
            body, view = all_variations[name]
            for h in heights:
                w = round(view[2] / view[3] * h)
                render(body, view, w, h, PNG_DIR / f"{name}-{h}.png", profile)
        for name in ("banner-github-social-1280x640", "banner-readme-1600x400", "banner-vertical-1080x1920"):
            body, view = all_variations[name]
            render(body, view, view[2], view[3], PNG_DIR / f"{name}.png", profile)
    finally:
        shutil.rmtree(profile, ignore_errors=True)

    # One .ico for the exe, tray and installer; Windows picks the right size per DPI.
    sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
    images = [Image.open(icon_pngs[s]).convert("RGBA") for s in sizes]
    for target in (APP_ICO, INSTALLER_ICO):
        target.parent.mkdir(parents=True, exist_ok=True)
        images[-1].save(target, format="ICO", sizes=[(s, s) for s in sizes], append_images=images[:-1])
    images_fav = [Image.open(icon_pngs[s]).convert("RGBA") for s in (16, 32, 48)]
    images_fav[-1].save(ROOT / "favicon.ico", format="ICO", sizes=[(16, 16), (32, 32), (48, 48)], append_images=images_fav[:-1])
    print(f"{len(all_variations)} SVGs, {len(list(PNG_DIR.glob('*.png')))} PNGs, icons: {APP_ICO.name}, favicon.ico")


if __name__ == "__main__":
    main()
