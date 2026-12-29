# SPDX-License-Identifier: MIT OR Apache-2.0
"""Standalone HTML contact sheet generator for icon masters in light and dark themes."""

from __future__ import annotations

import html
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import icon_palette

_THUMB_SIZES: tuple[int, ...] = (16, 20, 26)


def _sized_svg(svg: str, px: int) -> str:
    return svg.replace("<svg ", f'<svg width="{px}" height="{px}" ', 1)


def render_contact_sheet(design_dir: Path) -> str:
    palette = tomllib.loads((design_dir / "palette.toml").read_text(encoding="utf-8"))
    aliases_path = design_dir / "aliases.toml"
    aliases = tomllib.loads(aliases_path.read_text(encoding="utf-8")).get("alias", {}) if aliases_path.is_file() else {}

    svg_root = design_dir / "svg"
    families = sorted(p for p in svg_root.iterdir() if p.is_dir()) if svg_root.is_dir() else []

    bands: list[str] = []
    for theme, bg, fg in (("light", "#f6f7f9", "#262a32"), ("dark", "#272b34", "#dee2e8")):
        sections: list[str] = []
        for fam_dir in families:
            fam = fam_dir.name
            cards: list[str] = []
            for svg_file in sorted(fam_dir.glob("*.svg")):
                icon = svg_file.stem
                raw = svg_file.read_text(encoding="utf-8")
                _, accent = icon_palette.resolve(palette, aliases, icon)
                hero = _sized_svg(
                    icon_palette.themed(raw, palette, theme, accent, namespace=f"preview-{fam}-{icon}-{theme}-64"),
                    64,
                )
                thumbs = "".join(
                    _sized_svg(
                        icon_palette.themed(raw, palette, theme, accent, namespace=f"preview-{fam}-{icon}-{theme}-{sz}"),
                        sz,
                    )
                    for sz in _THUMB_SIZES
                )
                cards.append(
                    f'<div class="tile"><div class="hero">{hero}</div>'
                    f'<div class="thumbs">{thumbs}</div>'
                    f'<div class="name">{html.escape(icon)}</div></div>'
                )
            sections.append(f"<h3>{html.escape(fam)} - {theme}</h3><div class=\"grid\">{''.join(cards)}</div>")
        bands.append(f'<section style="background:{bg};color:{fg};padding:16px">{"".join(sections)}</section>')

    return (
        "<!doctype html><meta charset=\"utf-8\"><title>Icon Preview</title>"
        "<style>"
        "body{margin:0;font:12px/1.4 system-ui,sans-serif}"
        ".grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(120px,1fr));gap:12px;margin-bottom:20px}"
        ".tile{display:flex;flex-direction:column;align-items:center;gap:6px;padding:8px;border-radius:6px}"
        ".thumbs{display:flex;align-items:center;gap:6px}"
        ".name{font-size:11px;word-break:break-all;text-align:center}"
        "</style>"
        + "".join(bands)
    )


def main(argv: list[str]) -> int:
    if len(argv) < 3:
        sys.stderr.write("usage: preview.py <design_dir> <out.html>\n")
        return 2
    design_dir = Path(argv[1]).resolve()
    out_path = Path(argv[2]).resolve()
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(render_contact_sheet(design_dir), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
