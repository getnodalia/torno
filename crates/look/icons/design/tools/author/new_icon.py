# SPDX-License-Identifier: MIT OR Apache-2.0
"""CLI scaffolder for creating new 64x64 icon masters without overwriting existing artwork."""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bases import grey_cube, grey_slab
from lib import Icon

_NAME_RE = re.compile(r"^[a-z][a-z0-9_]*$")
_DESIGN = Path(__file__).resolve().parent.parent.parent
_ROOT = _DESIGN.parent.parent.parent.parent
_PLACEHOLDER_ANCHOR = "| crates/look/icons/design/svg/model/placeholder.svg"


def _update_attribution(rel_svg: str) -> None:
    attr_path = _ROOT / "ATTRIBUTION.md"
    if not attr_path.is_file():
        return
    text = attr_path.read_text(encoding="utf-8")
    needle = f"| {rel_svg} |"
    if needle in text:
        return
    row = f"| {rel_svg} | Torno contributors | original icon master (64 grid) | MIT OR Apache-2.0 |\n"
    idx = text.find(_PLACEHOLDER_ANCHOR)
    if idx != -1:
        updated = text[:idx] + row + text[idx:]
    else:
        sep = "" if text.endswith("\n") else "\n"
        updated = text + sep + row
    attr_path.write_text(updated, encoding="utf-8", newline="\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Create a new 64x64 icon master starter SVG.")
    parser.add_argument("name", help="Icon ID in lower_snake_case")
    parser.add_argument("--base", choices=("cube", "slab", "empty"), default="cube")
    parser.add_argument("--family", choices=("model", "flat", "workspace"), default="model")
    args = parser.parse_args(argv)

    name: str = args.name
    if not _NAME_RE.match(name):
        parser.error(f"invalid icon name '{name}': expected lower_snake_case (^[a-z][a-z0-9_]*$)")

    aliases_path = _DESIGN / "aliases.toml"
    if aliases_path.is_file():
        aliases = tomllib.loads(aliases_path.read_text(encoding="utf-8")).get("alias", {})
        if name in aliases:
            parser.error(f"icon '{name}' already exists in aliases.toml")

    existing = list((_DESIGN / "svg").glob(f"*/{name}.svg"))
    if existing:
        parser.error(f"icon '{name}' already exists at {existing[0].relative_to(_ROOT).as_posix()}")

    if args.family != "model" and args.base != "empty":
        parser.error(f"--family {args.family} requires --base empty")

    icon = Icon(name)
    if args.base == "cube":
        grey_cube(icon)
    elif args.base == "slab":
        grey_slab(icon)
    icon.write(args.family)

    rel_svg = f"crates/look/icons/design/svg/{args.family}/{name}.svg"
    _update_attribution(rel_svg)
    print(f"wrote {rel_svg}")
    print("starter master only: finish artwork and run lint_icons.py before accepting in review")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
