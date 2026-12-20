"""Generate the Fun Editor app icon from code.

Writes the master SVGs to assets/ and renders every bitmap the build uses
(icon.icns, icon.ico, icon*.png, icon_square*.png) with headless Chrome,
whose SVG renderer handles gradients and filters correctly.

Usage (macOS):  python3 scripts/app_icon.py
Override the browser with CHROME=/path/to/chrome.
"""

import math
import os
import pathlib
import subprocess
import sys
import tempfile

from PIL import Image

from icons import save_ico

ROOT = pathlib.Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
CHROME = os.environ.get(
    "CHROME", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
)

# Sizes at or below this use the simplified artwork (bold F + caret only).
SMALL_MAX = 48
# macOS uses Apple's 824px body on a 1024 canvas; other platforms fill 960px.
BLEED_SCALE = 960 / 824


def squircle(
    half: float, cx: float = 512.0, cy: float = 512.0, n: float = 5.0, steps: int = 128
) -> str:
    """Continuous-corner body as a superellipse fitted with cubic Beziers."""
    pts = []
    for i in range(steps):
        t = 2 * math.pi * i / steps
        c, s = math.cos(t), math.sin(t)
        pts.append(
            (
                cx + half * math.copysign(abs(c) ** (2 / n), c),
                cy + half * math.copysign(abs(s) ** (2 / n), s),
            )
        )

    def f(v: float) -> str:
        return f"{v:.1f}".rstrip("0").rstrip(".")

    d = f"M{f(pts[0][0])} {f(pts[0][1])}"
    for i in range(steps):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[(i + 1) % steps], pts[(i + 2) % steps]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += f"C{f(c1[0])} {f(c1[1])} {f(c2[0])} {f(c2[1])} {f(p2[0])} {f(p2[1])}"
    return d + "Z"


def f_path(
    x0: int,
    top: int,
    stem: int,
    arm1_r: int,
    arm1_h: int,
    arm2_top: int,
    arm2_r: int,
    arm2_h: int,
    bottom: int,
    r_end: int,
    r_c: int,
) -> str:
    """The letter F: a stem plus two text lines with rounded line ends."""
    s = x0 + stem
    a1b = top + arm1_h
    a2b = arm2_top + arm2_h
    return (
        f"M{x0 + r_c} {top}H{arm1_r - r_end}A{r_end} {r_end} 0 0 1 {arm1_r} {top + r_end}"
        f"V{a1b - r_end}A{r_end} {r_end} 0 0 1 {arm1_r - r_end} {a1b}H{s}V{arm2_top}"
        f"H{arm2_r - r_end}A{r_end} {r_end} 0 0 1 {arm2_r} {arm2_top + r_end}"
        f"V{a2b - r_end}A{r_end} {r_end} 0 0 1 {arm2_r - r_end} {a2b}H{s}"
        f"V{bottom - r_c}A{r_c} {r_c} 0 0 1 {s - r_c} {bottom}H{x0 + r_c}"
        f"A{r_c} {r_c} 0 0 1 {x0} {bottom - r_c}V{top + r_c}"
        f"A{r_c} {r_c} 0 0 1 {x0 + r_c} {top}Z"
    )


BODY = squircle(412)
BODY_EDGE = squircle(410.5)

DEFS = f"""  <defs>
    <linearGradient id="bg" x1="0" y1="100" x2="0" y2="924" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#21404f"/>
      <stop offset="1" stop-color="#0f1e27"/>
    </linearGradient>
    <linearGradient id="ink" x1="0" y1="240" x2="0" y2="790" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#fff6dc"/>
      <stop offset="1" stop-color="#ffd07a"/>
    </linearGradient>
    <linearGradient id="caret" x1="0" y1="440" x2="0" y2="610" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#ff9a5a"/>
      <stop offset="1" stop-color="#ec6a3a"/>
    </linearGradient>
    <clipPath id="body"><path d="{BODY}"/></clipPath>
    <filter id="drop" x="-20%" y="-20%" width="140%" height="140%">
      <feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="#000" flood-opacity=".32"/>
    </filter>
    <filter id="lift" x="-20%" y="-20%" width="140%" height="140%">
      <feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="#040c11" flood-opacity=".55"/>
    </filter>
    <filter id="glow" x="-300%" y="-50%" width="700%" height="200%">
      <feGaussianBlur stdDeviation="14"/>
    </filter>
  </defs>
"""


def wrap(content: str, layout: str) -> str:
    if layout == "mac":
        body = content.replace("{DROP}", ' filter="url(#drop)"')
    else:
        t = 512 * (1 - BLEED_SCALE)
        body = (
            f'  <g transform="matrix({BLEED_SCALE:.6f} 0 0 {BLEED_SCALE:.6f} {t:.3f} {t:.3f})">\n'
            + content.replace("{DROP}", "")
            + "  </g>\n"
        )
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">\n{DEFS}{body}</svg>\n'


def full_svg(layout: str = "mac") -> str:
    letter = f_path(358, 247, 90, 790, 90, 474, 678, 84, 785, 28, 14)
    marks = "\n".join(
        f'      <rect x="194" y="{y}" width="52" height="16" rx="8"/>'
        for y in (284, 396, 620, 732)
    )
    return wrap(
        f"""  <!-- body: continuous-corner squircle -->
  <path d="{BODY}" fill="url(#bg)"{{DROP}}/>
  <g clip-path="url(#body)">
    <!-- gutter panel + divider -->
    <rect x="100" y="100" width="194" height="824" fill="#000000" opacity=".14"/>
    <rect x="294" y="100" width="3" height="824" fill="#ffffff" opacity=".07"/>
    <!-- current-line highlight -->
    <rect x="100" y="460" width="824" height="112" fill="#ffffff" opacity=".07"/>
    <!-- line-number marks; the current line is amber -->
    <g fill="#ffffff" opacity=".2">
{marks}
    </g>
    <rect x="194" y="508" width="52" height="16" rx="8" fill="#ffc668"/>
  </g>
  <!-- the F: a stem and two lines of text -->
  <path d="{letter}" fill="url(#ink)" filter="url(#lift)"/>
  <!-- text cursor at the end of the current line -->
  <rect x="702" y="450" width="24" height="132" rx="7" fill="#ff7a40" opacity=".6" filter="url(#glow)"/>
  <rect x="702" y="450" width="24" height="132" rx="7" fill="url(#caret)"/>
  <!-- crisp inner edge -->
  <path d="{BODY_EDGE}" fill="none" stroke="#ffffff" stroke-opacity=".08" stroke-width="3"/>
""",
        layout,
    )


def small_svg(layout: str = "mac") -> str:
    letter = f_path(318, 236, 128, 800, 124, 462, 664, 116, 792, 40, 20)
    return wrap(
        f"""  <path d="{BODY}" fill="url(#bg)"{{DROP}}/>
  <path d="{letter}" fill="url(#ink)"/>
  <rect x="704" y="434" width="44" height="172" rx="12" fill="url(#caret)"/>
""",
        layout,
    )


def render(svg: str, out: pathlib.Path, workdir: pathlib.Path) -> Image.Image:
    """Rasterise an SVG string to a 1024x1024 transparent PNG."""
    page = workdir / f"{out.stem}.html"
    page.write_text(
        "<!doctype html><html><head><style>html,body{margin:0;background:transparent}"
        "svg{display:block;width:1024px;height:1024px}</style></head><body>"
        f"{svg}</body></html>"
    )
    subprocess.run(
        [
            CHROME,
            "--headless=new",
            "--disable-gpu",
            "--hide-scrollbars",
            "--default-background-color=00000000",
            "--force-device-scale-factor=1",
            "--window-size=1024,1024",
            f"--screenshot={out}",
            page.as_uri(),
        ],
        check=True,
        capture_output=True,
    )
    img = Image.open(out).convert("RGBA")
    if img.size != (1024, 1024):
        sys.exit(f"unexpected render size {img.size} for {out.name}")
    return img


def main() -> None:
    if not pathlib.Path(CHROME).exists():
        sys.exit(f"Chrome not found at {CHROME}; set CHROME=/path/to/chrome")

    (ASSETS / "funiz-icon.svg").write_text(full_svg("mac"))
    (ASSETS / "funiz-icon-small.svg").write_text(small_svg("mac"))

    with tempfile.TemporaryDirectory() as tmp:
        work = pathlib.Path(tmp)
        art = {
            ("mac", "full"): render(full_svg("mac"), work / "mac_full.png", work),
            ("mac", "small"): render(small_svg("mac"), work / "mac_small.png", work),
            ("bleed", "full"): render(full_svg("bleed"), work / "bleed_full.png", work),
            ("bleed", "small"): render(small_svg("bleed"), work / "bleed_small.png", work),
        }

        def at(layout: str, size: int) -> Image.Image:
            src = art[(layout, "small" if size <= SMALL_MAX else "full")]
            return src if size == 1024 else src.resize((size, size), Image.LANCZOS)

        # Linux hicolor, window icon, About dialog and ICO sources.
        at("bleed", 1024).save(ASSETS / "icon.png")
        at("bleed", 1024).save(ASSETS / "icon_square.png")
        for size in (16, 32, 48, 64, 128, 256, 512):
            at("bleed", size).save(ASSETS / f"icon_{size}.png")
        for size in (16, 32, 48, 64, 128, 256):
            at("bleed", size).save(ASSETS / f"icon_square_{size}.png")

        # Windows ICO, including taskbar sizes.
        save_ico(
            [at("bleed", s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)],
            ASSETS / "icon.ico",
        )

        # macOS ICNS on Apple's icon grid.
        iconset = work / "icon.iconset"
        iconset.mkdir()
        for pt in (16, 32, 128, 256, 512):
            at("mac", pt).save(iconset / f"icon_{pt}x{pt}.png")
            at("mac", pt * 2).save(iconset / f"icon_{pt}x{pt}@2x.png")
        subprocess.run(
            ["iconutil", "-c", "icns", str(iconset), "-o", str(ASSETS / "icon.icns")],
            check=True,
        )

    print("Wrote assets/funiz-icon*.svg, icon.icns, icon.ico, icon*.png, icon_square*.png")


if __name__ == "__main__":
    main()
