#!/usr/bin/env python3
"""Render the centered character logo + pixel-perfect CJK-aligned info bar for demo.sh.

Styles (via LX_DEMO_LOGO_STYLE):
  - braille (default): Sharp outline-focused 2x4 Unicode Braille dot-matrix art
  - ink              : Crisp high-contrast true-color half-block (▀/▄) glowing line art on dark terminals
  - block            : Raw true-color half-block render of original image colors
"""

from __future__ import annotations

import os
import re
import shutil
import sys
import unicodedata
from pathlib import Path

ANSI_RE = re.compile(r"\033\[[0-9;]*m")

FALLBACK_ART = [
    r"          \  \   .---.   /  /          ",
    r"         \\  \  /((=))\ /  //          ",
    r"        --\\  \/  'O'  \/  //--        ",
    r"           \\  '-( * )-'  //           ",
    r"         .==\    /| |\    /==.         ",
    r"        / _  |==( (o) )==|  _ \        ",
    r"       | / | |   \___/   | | \ \       ",
    r"       |/  \_/\  / | \  /\_/  | |      ",
    r"            /  \/ (O) \/  \__/  /      ",
    r"         _./  /|  / \  |\  \___/       ",
    r"        |_|  / | |   | | \             ",
    r"            / /| |   | |\ \            ",
    r"           /_/ |_|   |_| \_\           ",
    r"          (__)           (__)          ",
]

BRAILLE_BITS = (
    (0, 0, 0x01),
    (0, 1, 0x02),
    (0, 2, 0x04),
    (1, 0, 0x08),
    (1, 1, 0x10),
    (1, 2, 0x20),
    (0, 3, 0x40),
    (1, 3, 0x80),
)


def disp_w(text: str) -> int:
    clean = ANSI_RE.sub("", text)
    return sum(2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1 for ch in clean)


def center_line(text: str, cols: int) -> str:
    w = disp_w(text)
    pad = max((cols - w) // 2, 0)
    return " " * pad + text


def _load_cropped(img_path: Path, bust_ratio: float | None = None):
    from PIL import Image

    img = Image.open(img_path).convert("RGBA")
    pixels = img.load()
    w, h = img.size
    min_x, min_y, max_x, max_y = w, h, 0, 0
    for y in range(h):
        for x in range(w):
            r, g, b, a = pixels[x, y]
            if a > 35 and (r < 244 or g < 244 or b < 244):
                if x < min_x:
                    min_x = x
                if y < min_y:
                    min_y = y
                if x > max_x:
                    max_x = x
                if y > max_y:
                    max_y = y
    if max_x > min_x and max_y > min_y:
        img = img.crop((min_x, min_y, max_x + 1, max_y + 1))

    if bust_ratio is None:
        raw_r = os.environ.get("LX_DEMO_LOGO_CROP", "0.40").strip()
        try:
            bust_ratio = float(raw_r)
        except ValueError:
            bust_ratio = 0.40
    if 0.15 < bust_ratio < 0.99:
        cw, ch = img.size
        img = img.crop((0, 0, cw, max(1, int(ch * bust_ratio))))
        px2 = img.load()
        cw, ch = img.size
        mx0, mx1 = cw, 0
        for y in range(ch):
            for x in range(cw):
                r, g, b, a = px2[x, y]
                if a > 35 and (r < 244 or g < 244 or b < 244):
                    if x < mx0:
                        mx0 = x
                    if x > mx1:
                        mx1 = x
        if mx1 > mx0:
            img = img.crop((mx0, 0, mx1 + 1, ch))
    return img


def _ink_to_rgb(ink: float) -> tuple[int, int, int]:
    """Map ink darkness [0..1] to crisp warm ivory/gold shading on dark terminals."""
    # Gentle gamma so fine lines glow clearly while thick shadows stay distinct
    t = max(0.0, min(1.0, ink ** 0.78))
    r = int(52 + (252 - 52) * t)
    g = int(46 + (232 - 46) * t)
    b = int(38 + (188 - 38) * t)
    return r, g, b


def render_image_ink_blocks(img_path: Path, max_w: int = 64, max_rows: int = 22) -> list[str]:
    """
    Render line-art as razor-sharp anti-aliased glowing ink half-blocks (▀ / ▄).
    No Braille dot-grid spacing gaps; keeps white spaces inside head straps, feathers, and gauges crisp.
    """
    from PIL import Image, ImageEnhance, ImageOps

    img = _load_cropped(img_path)
    bg = Image.new("RGBA", img.size, (255, 255, 255, 255))
    bg.alpha_composite(img)
    gray = ImageOps.grayscale(bg.convert("RGB"))
    gray = ImageEnhance.Sharpness(gray).enhance(1.8)
    gray = ImageEnhance.Contrast(gray).enhance(1.35)

    cw, ch = gray.size
    target_h = max_rows * 2
    scale = min(max_w / cw, target_h / ch)
    nw = max(12, int(round(cw * scale)))
    nh = max(12, int(round(ch * scale)))
    if nh % 2 == 1:
        nh += 1
    gray = gray.resize((nw, nh), Image.Resampling.LANCZOS)
    px = gray.load()

    def ink_val(x: int, y: int) -> float:
        lum = px[x, y]
        if lum >= 232:
            return 0.0
        return (232 - lum) / 232.0

    lines: list[str] = []
    # Minimum ink threshold keeps empty background genuinely transparent
    min_ink = 0.14
    for y in range(0, nh, 2):
        row: list[str] = []
        for x in range(nw):
            t_ink = ink_val(x, y)
            b_ink = ink_val(x, y + 1)
            top_on = t_ink >= min_ink
            bot_on = b_ink >= min_ink
            if top_on and bot_on:
                tr, tg, tb = _ink_to_rgb(t_ink)
                br, bgc, bb = _ink_to_rgb(b_ink)
                row.append(f"\033[38;2;{tr};{tg};{tb}m\033[48;2;{br};{bgc};{bb}m▀\033[0m")
            elif top_on:
                tr, tg, tb = _ink_to_rgb(t_ink)
                row.append(f"\033[38;2;{tr};{tg};{tb}m▀\033[0m")
            elif bot_on:
                br, bgc, bb = _ink_to_rgb(b_ink)
                row.append(f"\033[38;2;{br};{bgc};{bb}m▄\033[0m")
            else:
                row.append(" ")
        lines.append("".join(row))
    return lines


def render_image_braille(img_path: Path, max_cols: int = 62, max_rows: int = 22) -> list[str]:
    """Outline-focused Unicode Braille (2x4 dots/char) with tighter threshold so fine features stay distinct."""
    from PIL import Image, ImageEnhance, ImageFilter, ImageOps

    img = _load_cropped(img_path)
    bg = Image.new("RGBA", img.size, (255, 255, 255, 255))
    bg.alpha_composite(img)
    gray = ImageOps.grayscale(bg.convert("RGB"))
    gray = gray.filter(ImageFilter.SHARPEN)
    gray = ImageEnhance.Contrast(gray).enhance(1.5)

    cw, ch = gray.size
    max_px_w = max(20, max_cols * 2)
    max_px_h = max(24, max_rows * 4)
    scale = min(max_px_w / cw, max_px_h / ch)
    nw = max(4, int(round(cw * scale / 2)) * 2)
    nh = max(8, int(round(ch * scale / 4)) * 4)
    gray = gray.resize((nw, nh), Image.Resampling.LANCZOS)
    px = gray.load()

    lines: list[str] = []
    # Tighter threshold avoids filling white gaps inside coiled head straps & gears
    threshold = 178
    for cy in range(0, nh, 4):
        row_chars: list[str] = []
        for cx in range(0, nw, 2):
            mask = 0
            ink_sum = 0
            ink_cnt = 0
            for dx, dy, bit in BRAILLE_BITS:
                lum = px[cx + dx, cy + dy]
                if lum < threshold:
                    mask |= bit
                    ink_sum += 255 - lum
                    ink_cnt += 1
            if mask == 0:
                row_chars.append(" ")
            else:
                ch_braille = chr(0x2800 + mask)
                avg_ink = ink_sum / max(ink_cnt, 1)
                if avg_ink > 150:
                    row_chars.append(f"\033[38;2;252;232;188m{ch_braille}\033[0m")
                elif avg_ink > 95:
                    row_chars.append(f"\033[38;2;214;182;136m{ch_braille}\033[0m")
                else:
                    row_chars.append(f"\033[38;2;152;128;94m{ch_braille}\033[0m")
        lines.append("".join(row_chars))
    return lines


def render_image_blocks(img_path: Path, max_w: int = 58, max_rows: int = 22) -> list[str]:
    """Raw true-color half-block render preserving original image colors."""
    from PIL import Image

    img = _load_cropped(img_path)
    cw, ch = img.size
    target_h = max_rows * 2
    scale = min(max_w / cw, target_h / ch)
    nw = max(8, int(cw * scale))
    nh = max(8, int(ch * scale))
    if nh % 2 == 1:
        nh += 1
    img = img.resize((nw, nh), Image.Resampling.LANCZOS)
    px = img.load()

    def is_fg(r: int, g: int, b: int, a: int) -> bool:
        return a > 60 and (r < 238 or g < 238 or b < 238)

    lines: list[str] = []
    for y in range(0, nh, 2):
        row: list[str] = []
        for x in range(nw):
            tr, tg, tb, ta = px[x, y]
            br, bgc, bb, ba = px[x, y + 1]
            top_on = is_fg(tr, tg, tb, ta)
            bot_on = is_fg(br, bgc, bb, ba)
            if top_on and bot_on:
                row.append(f"\033[38;2;{tr};{tg};{tb}m\033[48;2;{br};{bgc};{bb}m▀\033[0m")
            elif top_on:
                row.append(f"\033[38;2;{tr};{tg};{tb}m▀\033[0m")
            elif bot_on:
                row.append(f"\033[38;2;{br};{bgc};{bb}m▄\033[0m")
            else:
                row.append(" ")
        lines.append("".join(row))
    return lines


def render_box(lines: list[str], inner_w: int = 58) -> list[str]:
    cyan = "\033[1;36m"
    reset = "\033[0m"
    out = [f"{cyan}╭{'─' * inner_w}╮{reset}"]
    for text in lines:
        w = disp_w(text)
        left_pad = max((inner_w - w) // 2, 0)
        right_pad = max(inner_w - w - left_pad, 0)
        out.append(f"{cyan}│{reset}{' ' * left_pad}{text}{' ' * right_pad}{cyan}│{reset}")
    out.append(f"{cyan}╰{'─' * inner_w}╯{reset}")
    return out


def main() -> None:
    term = shutil.get_terminal_size((90, 34))
    cols, rows = term.columns, term.lines
    script_dir = Path(__file__).resolve().parent
    repo_root = script_dir.parent

    style = os.environ.get("LX_DEMO_LOGO_STYLE", "braille").lower()
    candidates: list[Path] = []
    if len(sys.argv) >= 2 and sys.argv[1]:
        candidates.append(Path(sys.argv[1]).expanduser())
    if os.environ.get("LX_DEMO_LOGO"):
        candidates.append(Path(os.environ["LX_DEMO_LOGO"]).expanduser())
    for ext in ("png", "jpg", "jpeg", "webp"):
        candidates.append(repo_root / "assets" / f"logo.{ext}")

    logo_lines: list[str] | None = None
    # Fast zero-dependency path: use pre-baked Braille logo when default style is active
    explicit_logo = (len(sys.argv) >= 2 and bool(sys.argv[1])) or bool(os.environ.get("LX_DEMO_LOGO"))
    prebaked = repo_root / "assets" / "logo_braille.ansi"
    if style == "braille" and not explicit_logo and prebaked.is_file():
        logo_lines = prebaked.read_text(encoding="utf-8").splitlines()
    else:
      for cand in candidates:
          if cand.is_file():
              try:
                  max_logo_rows = max(14, min(24, rows - 11))
                  max_logo_cols = max(36, min(68, cols - 4))
                  if style == "braille":
                      logo_lines = render_image_braille(cand, max_cols=max_logo_cols, max_rows=max_logo_rows)
                  elif style == "block":
                      logo_lines = render_image_blocks(cand, max_w=max_logo_cols, max_rows=max_logo_rows)
                  else:
                      logo_lines = render_image_ink_blocks(cand, max_w=max_logo_cols, max_rows=max_logo_rows)
                  break
              except Exception:
                  logo_lines = None

    print()
    if logo_lines is not None:
        for ln in logo_lines:
            print(center_line(ln, cols))
    else:
        for ln in FALLBACK_ART:
            print(center_line(f"\033[1;33m{ln}\033[0m", cols))

    print()
    info_lines = [
        "\033[1;33m简单终端  (easy-terminal / lx v2.0.0)\033[0m",
        "",
        "\033[1;32m专门为中文学习者设计的 Linux & 云计算词源助记助手\033[0m",
        "\033[2m纯终端内联 · 零分屏接管 · 零第三方依赖\033[0m",
        "",
        "\033[1;35m作者: 米第海文\033[0m",
    ]
    inner_w = min(max(disp_w(x) for x in info_lines) + 8, max(cols - 4, 46))
    for bl in render_box(info_lines, inner_w=inner_w):
        print(center_line(bl, cols))
    print()


if __name__ == "__main__":
    main()
