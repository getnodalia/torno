# SPDX-License-Identifier: MIT OR Apache-2.0
"""CLI validator for icon masters, directory hygiene, palette/alias/reference tables, and review locks."""

from __future__ import annotations

import json
import re
import sys
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import icon_palette
import review_state

OK_TAGS: set[str] = {"svg", "title", "path", "circle", "defs", "mask", "clipPath", "g"}
FAMILIES: set[str] = {"model", "small", "flat", "workspace"}

_TOP_ALLOWED: set[str] = {
    "palette.toml",
    "aliases.toml",
    "review.json",
    "references.toml",
    "requested_icons.txt",
}
_STEM_RE = re.compile(r"^[a-z][a-z0-9_]*$")
_PATH_D_RE = re.compile(r"^[MLCQAZ0-9 .\-]+$")
_FORBIDDEN_ATTRS: tuple[str, ...] = ("transform", "style", "class")


def _local(tag: str) -> str:
    return tag.rsplit("}", 1)[1] if "}" in tag else tag


def _is_allowed_resource(rel: Path) -> bool:
    posix = rel.as_posix()
    if posix in _TOP_ALLOWED or rel.suffix == ".md":
        return True
    parts = rel.parts
    if len(parts) >= 2 and parts[0] == "svg" and rel.suffix == ".svg":
        return True
    if len(parts) == 2 and parts[0] == "tools" and rel.suffix == ".py":
        return True
    if len(parts) == 3 and parts[0] == "tools" and parts[1] == "author" and rel.suffix == ".py":
        return True
    if len(parts) == 3 and parts[0] == "tools" and parts[1] == "review" and rel.suffix in {".html", ".css", ".js"}:
        return True
    return False


def _validate_svg(path: Path, rel_str: str, family: str, allowed_hex: set[str], errors: list[str]) -> None:
    if family not in FAMILIES:
        errors.append(f"{rel_str}: unsupported icon family '{family}'")
    if not _STEM_RE.match(path.stem):
        errors.append(f"{rel_str}: invalid icon name '{path.stem}'")

    try:
        root = ET.fromstring(path.read_text(encoding="utf-8"))
    except ET.ParseError as exc:
        errors.append(f"{rel_str}: XML parse error: {exc}")
        return

    if _local(root.tag) != "svg":
        errors.append(f"{rel_str}: root element must be <svg>")
        return
    if root.attrib.get("viewBox") != "64 64" and root.attrib.get("viewBox") != "0 0 64 64":
        errors.append(f'{rel_str}: root <svg> must have viewBox="0 0 64 64"')
    if root.attrib.get("viewBox") != "0 0 64 64":
        if f'{rel_str}: root <svg> must have viewBox="0 0 64 64"' not in errors:
            errors.append(f'{rel_str}: root <svg> must have viewBox="0 0 64 64"')
    if "width" in root.attrib or "height" in root.attrib:
        errors.append(f"{rel_str}: root <svg> must not set width or height")

    seen_ids: set[str] = set()

    def walk(elem: ET.Element, in_mask: bool) -> None:
        tag = _local(elem.tag)
        if tag not in OK_TAGS:
            errors.append(f"{rel_str}: disallowed element <{tag}>")

        for bad in _FORBIDDEN_ATTRS:
            if bad in elem.attrib:
                errors.append(f"{rel_str}: forbidden attribute '{bad}' on <{tag}>")

        el_id = elem.attrib.get("id")
        if el_id is not None:
            if el_id in seen_ids:
                errors.append(f"{rel_str}: duplicate id '{el_id}'")
            seen_ids.add(el_id)

        now_in_mask = in_mask or tag in {"mask", "clipPath"}

        if tag == "path":
            d_attr = elem.attrib.get("d", "")
            if not _PATH_D_RE.match(d_attr):
                errors.append(f"{rel_str}: <path> d must use absolute MLCQAZ commands only")

        for paint_attr in ("fill", "stroke"):
            val = elem.attrib.get(paint_attr)
            if val is None or val in ("none", "currentColor") or val.startswith("url("):
                continue
            lo = val.lower()
            if now_in_mask and lo in ("white", "black"):
                continue
            if lo not in allowed_hex:
                errors.append(f"{rel_str}: {paint_attr}='{val}' is not a palette source colour")
            elif family == "flat" and lo != "#ffffff":
                errors.append(f"{rel_str}: flat icons must use currentColor (or #ffffff knockout), not '{val}'")

        stroke_val = elem.attrib.get("stroke")
        if stroke_val is not None and stroke_val != "none":
            if "stroke-width" not in elem.attrib:
                errors.append(f"{rel_str}: stroked <{tag}> missing stroke-width")
            if elem.attrib.get("stroke-linejoin") != "round":
                errors.append(f'{rel_str}: stroked <{tag}> must set stroke-linejoin="round"')
            if elem.attrib.get("stroke-linecap") != "round":
                errors.append(f'{rel_str}: stroked <{tag}> must set stroke-linecap="round"')

        if tag in ("path", "circle") and not now_in_mask:
            if "fill" not in elem.attrib and "stroke" not in elem.attrib:
                errors.append(f"{rel_str}: <{tag}> must specify fill or stroke")

        for child in elem:
            walk(child, now_in_mask)

    walk(root, False)


def lint(design_dir: Path) -> tuple[int, list[str]]:
    errors: list[str] = []

    for item in sorted(design_dir.rglob("*")):
        if item.is_dir():
            continue
        rel = item.relative_to(design_dir)
        if not _is_allowed_resource(rel):
            errors.append(f"{rel.as_posix()}: generated or unsupported resource; keep temporary output under target/")

    palette = tomllib.loads((design_dir / "palette.toml").read_text(encoding="utf-8"))
    allowed_hex = {
        spec.get("source", spec["light"]).lower()
        for spec in palette.get("roles", {}).values()
        if isinstance(spec, dict) and ("source" in spec or "light" in spec)
    }

    svg_files = sorted((design_dir / "svg").glob("*/*.svg")) if (design_dir / "svg").is_dir() else []
    primary_families: dict[str, set[str]] = {}
    small_names: list[tuple[str, str]] = []

    for svg_path in svg_files:
        rel_str = svg_path.relative_to(design_dir).as_posix()
        family = svg_path.parent.name
        _validate_svg(svg_path, rel_str, family, allowed_hex, errors)
        if family == "small":
            small_names.append((svg_path.stem, rel_str))
        else:
            primary_families.setdefault(svg_path.stem, set()).add(family)

    primary_names = set(primary_families)

    for stem, rel_str in small_names:
        if stem not in primary_names:
            errors.append(f"{rel_str}: small variant has no primary master '{stem}'")

    for stem, fams in sorted(primary_families.items()):
        if len(fams) > 1 and not (stem == "folder" and fams == {"flat", "model"}):
            errors.append(f"svg/{stem}.svg: duplicate master across families {sorted(fams)}")

    aliases_path = design_dir / "aliases.toml"
    aliases_table: dict = {}
    if aliases_path.is_file():
        aliases_table = tomllib.loads(aliases_path.read_text(encoding="utf-8")).get("alias", {})
        accents = palette.get("accents", {})
        for alias_id, target in sorted(aliases_table.items()):
            if alias_id in primary_names:
                errors.append(f"aliases.toml: alias '{alias_id}' shadows primary master")
            if isinstance(target, dict):
                master = target.get("master", "")
                accent = target.get("accent")
                if accent and accent not in accents:
                    errors.append(f"aliases.toml: alias '{alias_id}' references unknown accent '{accent}'")
            else:
                master = str(target)
            if master not in primary_names:
                errors.append(f"aliases.toml: alias '{alias_id}' targets missing master '{master}'")

    refs_path = design_dir / "references.toml"
    if refs_path.is_file():
        refs = tomllib.loads(refs_path.read_text(encoding="utf-8"))
        known = primary_names | set(aliases_table)
        for cat_name, cat_spec in refs.get("category", {}).items():
            for icon_id in cat_spec.get("icons", []):
                if icon_id not in known:
                    errors.append(f"references.toml: category '{cat_name}' references unknown icon '{icon_id}'")

    for err in icon_palette.validation_errors(palette, primary_names | set(aliases_table)):
        errors.append(f"palette.toml: {err}")

    review_path = design_dir / "review.json"
    if review_path.is_file():
        review_data = json.loads(review_path.read_text(encoding="utf-8"))
        final_map = review_data.get("final", {})
        if isinstance(final_map, dict):
            for icon_id, want_hash in sorted(final_map.items()):
                if not want_hash:
                    continue
                master = review_state.master_of(icon_id, aliases_table)
                actual = review_state.master_hash(master, str(design_dir))
                if actual != want_hash:
                    errors.append(f"review.json: accepted icon '{icon_id}' (master '{master}') changed since acceptance")

    return len(svg_files), errors


def main(argv: list[str]) -> int:
    design_dir = Path(argv[1]).resolve() if len(argv) > 1 else Path(__file__).resolve().parent.parent
    count, errors = lint(design_dir)
    if errors:
        for line in errors:
            print(line)
        return 1
    print(f"icons: {count} masters, palette, naming and element rules ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
