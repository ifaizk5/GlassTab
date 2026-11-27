# GlassTab brand kit

![GlassTab](png/banner-readme-1600x400.png)

The mark is a landscape screen with a portrait pane floating over its edge: a video feed sitting on top of your game. A gap is cut out of the screen around the pane, so it reads as *on top*, not *inside*.

Everything here is generated from one geometry by [`build.py`](build.py) (`py -I brand/build.py`). SVGs are the masters: text is converted to outlines, so they scale to any size and need no font. PNGs and ICOs are exports.

## Which file to use

| Use | File (`svg/`) | Size guidance |
| --- | --- | --- |
| App icon, store, social avatar | `glasstab-icon` | 48 px and up; PNGs from 40 to 1024 px |
| App icon at 16–32 px, favicon | `glasstab-icon-small` | Heavier strokes for small sizes; `favicon.ico` has 16/32/48 |
| Tray, taskbar, exe, installer | `../assets/glasstab.ico` | 16, 20, 24, 32 (hand-tuned) + 40, 48, 64, 128, 256 |
| Primary logo (horizontal) | `glasstab-horizontal` / `-on-dark` | Height 32 px and up |
| Navbar / header | `glasstab-navbar` / `-on-dark` | Height 20–32 px (uses the small mark) |
| Sidebar, collapsed | `glasstab-sidebar-collapsed` | 24–40 px square |
| Sidebar, expanded | `glasstab-sidebar-expanded` / `-on-dark` | Height 28–40 px |
| Vertical / stacked | `glasstab-vertical` / `-on-dark` | Height 64 px and up; square or tall spaces |
| Open spaces (splash, hero, slides) | `glasstab-open-space` / `-on-dark` | Height 160 px and up; includes the tagline |
| Tight spaces (no room for text) | `glasstab-mark-small` / `-on-dark` | Down to 16 px |
| Mark on its own | `glasstab-mark` / `-on-dark` | 24 px and up |
| One colour (print, engraving, watermarks) | `glasstab-mark-mono-black` / `-white` | Any |
| Wordmark only | `glasstab-wordmark` | When the mark already appears nearby |
| GitHub social preview | `banner-github-social-1280x640` | 1280 × 640 (GitHub's required size) |
| README / website header | `banner-readme-1600x400` | 1600 × 400, 4:1 |
| Vertical banner (stories, roll-ups) | `banner-vertical-1080x1920` | 1080 × 1920, 9:16 |

Files ending in `-on-dark` are for dark backgrounds; the others are for light ones.

## Rules

- **Clear space:** keep empty space around the logo at least the width of the blue pane on every side.
- **Minimum sizes:** the icon at 16 px, the horizontal logo at 20 px tall, the vertical logo at 64 px tall. Below those, use the next simpler variation.
- **Don't:** recolour the pane, stretch or rotate the logo, add shadows or outlines, or place the dark-ink version on a dark background.

## Colours

| Name | Hex | Use |
| --- | --- | --- |
| Pane blue | `#4A9EFF` | The pane, "Tab" in the wordmark, accents (same blue as the app's tray dot and Interact outline) |
| Ink | `#14161E` | App icon tile, text on light backgrounds |
| Paper | `#F5F6FA` | Text on dark backgrounds |
| Frame | `#DCE0EA` | Screen outline on the dark tile |
| Muted | `#8A8FA3` | Taglines and secondary text |

## Type

The wordmark is set in Segoe UI Semibold with slightly tight tracking (−1%); "Glass" in ink, "Tab" in pane blue. Taglines use Segoe UI Regular.
