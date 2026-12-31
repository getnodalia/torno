# SPDX-License-Identifier: MIT OR Apache-2.0
"""Semantic icon palette resolution, validation, SVG theming, knockout masking, and TOML colour editing."""

from __future__ import annotations

import copy
import os
import re
import tomllib
import uuid
import xml.etree.ElementTree as ET
from pathlib import Path
from hashlib import sha256

VISIONS: tuple[str, ...] = ("off", "red-green", "blue-yellow")

_SVG_NS = "http://www.w3.org/2000/svg"
_HEX_RE = re.compile(r"^#[0-9a-fA-F]{6}$")
_ANY_HEX_RE = re.compile(r"#[0-9a-fA-F]{6}\b")
_DASH_ELEM_RE = re.compile(r"<(?:path|circle)\b[^>]*\bstroke-dasharray=[^>]*>")
_STROKE_ATTR_RE = re.compile(r'(\bstroke=")(#[0-9a-fA-F]{6}|currentColor)(")')
_ID_ATTR_RE = re.compile(r'(\bid=")([^"]+)(")')
_URL_REF_RE = re.compile(r"(url\(#)([^)]+)(\))")
_NS_SANITIZE_RE = re.compile(r"[^a-zA-Z0-9_-]")

_ROLE_LABELS: dict[str, str] = {
    "ink": "Outline",
    "line": "Line art",
    "passive-1": "Top face",
    "passive-2": "Left face",
    "passive-3": "Right face",
    "gap": "Knockout",
    "guide": "Guides",
    "active-1": "Pale",
    "active-2": "Mid",
    "active-3": "Stroke",
}


def _is_hex(val: object) -> bool:
    return isinstance(val, str) and bool(_HEX_RE.match(val))


def _resolve_accent_role(group: dict, role: str) -> dict | None:
    entry = group.get(role)
    if not isinstance(entry, dict):
        return None
    if "use" in entry:
        target = entry["use"]
        if not isinstance(target, str):
            return None
        resolved = group.get(target)
        return resolved if isinstance(resolved, dict) else None
    return entry


def validation_errors(palette: dict, ids: set[str]) -> list[str]:
    """Validate palette.toml roles, accents, colour-vision variants, and icon-accent assignments."""
    errors: list[str] = []
    roles = palette.get("roles", {})
    accents = palette.get("accents", {})
    variants = palette.get("variants", {})
    icon_accents = palette.get("icon-accents", {})

    for role_name, spec in roles.items():
        if not isinstance(spec, dict):
            errors.append(f"roles.{role_name}: expected table")
            continue
        for theme in ("light", "dark"):
            if not _is_hex(spec.get(theme)):
                errors.append(f"roles.{role_name}.{theme}: invalid or missing hex colour")
        if "source" in spec and not _is_hex(spec.get("source")):
            errors.append(f"roles.{role_name}.source: invalid hex colour")

    for accent_name, group in accents.items():
        if not isinstance(group, dict):
            errors.append(f"accents.{accent_name}: expected table")
            continue
        for role_name, spec in group.items():
            if role_name == "guide":
                errors.append(f"accents.{accent_name}.guide: guide role cannot be overridden")
                continue
            if role_name not in roles:
                errors.append(f"accents.{accent_name}.{role_name}: unknown role")
                continue
            resolved = _resolve_accent_role(group, role_name)
            if resolved is None:
                errors.append(f"accents.{accent_name}.{role_name}: invalid reference or table")
                continue
            for theme in ("light", "dark"):
                if not _is_hex(resolved.get(theme)):
                    errors.append(f"accents.{accent_name}.{role_name}.{theme}: invalid or missing hex colour")

    for vision_name, vision_table in variants.items():
        if vision_name not in VISIONS:
            errors.append(f"variants.{vision_name}: unsupported colour vision")
            continue
        if not isinstance(vision_table, dict):
            errors.append(f"variants.{vision_name}: expected table")
            continue
        for accent_name, group in vision_table.items():
            if accent_name not in accents:
                errors.append(f"variants.{vision_name}.{accent_name}: unknown accent")
                continue
            if not isinstance(group, dict):
                errors.append(f"variants.{vision_name}.{accent_name}: expected table")
                continue
            for role_name, spec in group.items():
                if role_name == "guide":
                    errors.append(f"variants.{vision_name}.{accent_name}.guide: guide role cannot be overridden")
                    continue
                if role_name not in roles:
                    errors.append(f"variants.{vision_name}.{accent_name}.{role_name}: unknown role")
                    continue
                if not isinstance(spec, dict):
                    errors.append(f"variants.{vision_name}.{accent_name}.{role_name}: expected table")
                    continue
                for theme in ("light", "dark"):
                    if not _is_hex(spec.get(theme)):
                        errors.append(f"variants.{vision_name}.{accent_name}.{role_name}.{theme}: invalid or missing hex colour")

    seen_icons: set[str] = set()
    for accent_name, icon_list in icon_accents.items():
        if accent_name not in accents:
            errors.append(f"icon-accents.{accent_name}: unknown accent")
            continue
        for icon_id in icon_list:
            if icon_id not in ids:
                errors.append(f"icon-accents.{accent_name}: unknown icon '{icon_id}'")
            if icon_id in seen_icons:
                errors.append(f"icon-accents.{accent_name}: duplicate icon '{icon_id}'")
            seen_icons.add(icon_id)

    return errors


def default_accent(palette: dict, icon: str) -> str:
    """Return the first accent listing `icon` under `icon-accents`, or ''."""
    for accent_name, icon_list in palette.get("icon-accents", {}).items():
        if icon in icon_list:
            return accent_name
    return ""


def resolve(palette: dict, aliases: dict, icon: str) -> tuple[str, str]:
    """Resolve an icon ID through aliases to `(master_id, accent)`."""
    entry = aliases.get(icon, icon)
    if isinstance(entry, dict):
        master = entry.get("master", icon)
        accent = entry.get("accent") or default_accent(palette, icon)
        return master, accent
    return str(entry), default_accent(palette, icon)


def role_values(palette: dict, theme: str, accent: str = "", vision: str = "off") -> dict[str, str]:
    """Resolve every palette role to a hex colour for `(theme, accent, vision)`."""
    out: dict[str, str] = {role: spec[theme] for role, spec in palette.get("roles", {}).items()}
    if accent:
        accent_group = palette.get("accents", {}).get(accent, {})
        for role in accent_group:
            if role == "guide":
                continue
            resolved = _resolve_accent_role(accent_group, role)
            if resolved and theme in resolved:
                out[role] = resolved[theme]
        vision_group = palette.get("variants", {}).get(vision, {}).get(accent, {})
        for role, spec in vision_group.items():
            if role == "guide":
                continue
            if isinstance(spec, dict) and theme in spec:
                out[role] = spec[theme]
    return out


def variable(path: str, theme: str) -> str:
    """Build the CSS custom-property name for a token path and theme."""
    return f"--icon-palette-{path.replace('.', '-')}-{theme}"


def colour_ref(palette: dict, theme: str, accent: str, role: str, vision: str = "off") -> str:
    """Return a CSS `var(--icon-palette-..., #rrggbb)` reference for the governing token."""
    path = f"roles.{role}"
    if role != "guide" and accent:
        accent_group = palette.get("accents", {}).get(accent, {})
        if role in accent_group:
            target = accent_group[role].get("use", role) if isinstance(accent_group[role], dict) else role
            path = f"accents.{accent}.{target}"
        vision_group = palette.get("variants", {}).get(vision, {}).get(accent, {})
        if role in vision_group:
            path = f"variants.{vision}.{accent}.{role}"
    fallback = role_values(palette, theme, accent, vision)[role]
    return f"var({variable(path, theme)},{fallback})"


def _purpose_label(role: str, group: str) -> str:
    purpose = _ROLE_LABELS.get(role, role)
    if group == "" and role.startswith("active-"):
        return f"Blue {purpose.lower()}"
    return purpose


def tokens(palette: dict) -> list[dict]:
    """Return ordered UI descriptors for every palette token without exposing source hex values."""
    result: list[dict] = []

    for role, spec in palette.get("roles", {}).items():
        name = _purpose_label(role, "")
        result.append(
            {
                "id": f"roles.{role}",
                "name": name,
                "light": spec["light"],
                "dark": spec["dark"],
                "linked": "",
                "knockout": role == "gap",
            }
        )

    for accent_name, group in palette.get("accents", {}).items():
        group_label = "Constr." if accent_name == "construction" else accent_name.title()
        for role, spec in group.items():
            resolved = _resolve_accent_role(group, role)
            if resolved is None:
                continue
            use = spec.get("use", "") if isinstance(spec, dict) else ""
            linked = f"accents.{accent_name}.{use}" if use else ""
            purpose = _purpose_label(role, group_label)
            result.append(
                {
                    "id": f"accents.{accent_name}.{role}",
                    "name": f"{group_label} {purpose}".strip(),
                    "light": resolved["light"],
                    "dark": resolved["dark"],
                    "linked": linked,
                    "knockout": False,
                }
            )

    for vision_name, vision_table in palette.get("variants", {}).items():
        suffix = " R/G" if vision_name == "red-green" else " B/Y"
        for accent_name, group in vision_table.items():
            group_label = accent_name.title() + suffix
            for role, spec in group.items():
                purpose = _purpose_label(role, group_label)
                result.append(
                    {
                        "id": f"variants.{vision_name}.{accent_name}.{role}",
                        "name": f"{group_label} {purpose}".strip(),
                        "light": spec["light"],
                        "dark": spec["dark"],
                        "linked": "",
                        "knockout": False,
                    }
                )

    return result


def palette_css(palette: dict) -> str:
    """Emit `:root{...}` CSS variable declarations for all editable tokens."""
    decls: list[str] = []
    for tok in tokens(palette):
        if tok["linked"] or tok["knockout"]:
            continue
        decls.append(f"{variable(tok['id'], 'light')}:{tok['light']};")
        decls.append(f"{variable(tok['id'], 'dark')}:{tok['dark']};")
    return ":root{" + "".join(decls) + "}"


def revision(path: str | os.PathLike[str]) -> str:
    """Return the LF-normalized SHA-256 hex digest of `path`."""
    text = Path(path).read_text(encoding="utf-8")
    return sha256(text.encode("utf-8")).hexdigest()


def _replace_section_colours(text: str, section_key: str, light: str, dark: str) -> str:
    header_pat = re.compile(rf"(?m)^\[{re.escape(section_key)}\][ \t]*(?:#[^\n]*)?$")
    matches = list(header_pat.finditer(text))
    if len(matches) != 1:
        raise ValueError(f"section [{section_key}] missing or ambiguous in palette")
    start = matches[0].end()
    next_header = re.search(r"(?m)^\[[^\]]+\]", text[start:])
    end = start + next_header.start() if next_header else len(text)
    block = text[start:end]

    for key_name, new_hex in (("light", light), ("dark", dark)):
        key_pat = re.compile(rf'(?m)^([ \t]*{key_name}[ \t]*=[ \t]*")#[0-9a-fA-F]{{6}}(")')
        found = list(key_pat.finditer(block))
        if len(found) != 1:
            raise ValueError(f"{section_key}.{key_name}: missing or ambiguous assignment")
        block = key_pat.sub(rf"\g<1>{new_hex}\g<2>", block, count=1)

    return text[:start] + block + text[end:]


def save_colours(path: str | os.PathLike[str], base_revision: str, changes: dict) -> None:
    """Atomically update `light`/`dark` values in `palette.toml`, checking `base_revision`."""
    target = Path(path)
    text = target.read_text(encoding="utf-8")
    current_rev = sha256(text.encode("utf-8")).hexdigest()
    if current_rev != base_revision:
        raise ValueError("palette changed on disk; reload before saving")

    palette = tomllib.loads(text)
    editable = {t["id"] for t in tokens(palette) if not t["linked"] and not t["knockout"]}

    if not isinstance(changes, dict) or not changes:
        raise ValueError("changes must be a non-empty object")

    expected = copy.deepcopy(palette)
    updated_text = text

    for token_id, pair in changes.items():
        if token_id not in editable:
            raise ValueError(f"token '{token_id}' is not editable")
        if not isinstance(pair, dict) or set(pair.keys()) != {"light", "dark"}:
            raise ValueError(f"token '{token_id}' must provide exactly 'light' and 'dark'")
        light = pair["light"]
        dark = pair["dark"]
        if not (_is_hex(light) and _is_hex(dark)):
            raise ValueError(f"token '{token_id}' has invalid hex colour")
        light_lo = light.lower()
        dark_lo = dark.lower()

        updated_text = _replace_section_colours(updated_text, token_id, light_lo, dark_lo)

        node = expected
        for part in token_id.split("."):
            node = node[part]
        node["light"] = light_lo
        node["dark"] = dark_lo

    reparsed = tomllib.loads(updated_text)
    if reparsed != expected:
        raise ValueError("palette update verification failed")

    tmp = target.parent / f"{target.name}.{uuid.uuid4().hex}.tmp"
    try:
        tmp.write_text(updated_text, encoding="utf-8", newline="\n")
        os.replace(tmp, target)
    except Exception:
        if tmp.exists():
            tmp.unlink()
        raise


def _local_tag(elem: ET.Element) -> str:
    tag = elem.tag
    if "}" in tag:
        return tag.rsplit("}", 1)[1]
    return tag


def _wrap_ancestors(elem: ET.Element, ancestors: list[dict[str, str]]) -> ET.Element:
    node = elem
    for attrs in reversed(ancestors):
        wrapper = ET.Element(f"{{{_SVG_NS}}}g", dict(attrs))
        wrapper.append(node)
        node = wrapper
    return node


def transparent_knockouts(svg: str, source: str) -> str:
    """Convert knockout-coloured shapes into luminance masks erasing only prior layers."""
    needle = source.lower()
    if needle not in svg.lower():
        return svg

    ET.register_namespace("", _SVG_NS)
    root = ET.fromstring(svg)

    used_ids: set[str] = {el.attrib["id"] for el in root.iter() if "id" in el.attrib}
    defs_children: list[ET.Element] = []
    titles: list[ET.Element] = []
    output: list[ET.Element] = []
    mask_seq = 1

    def next_mask_id() -> str:
        nonlocal mask_seq
        while True:
            cid = f"sc-knockout-{mask_seq}"
            mask_seq += 1
            if cid not in used_ids:
                used_ids.add(cid)
                return cid

    def apply_cutout(shape: ET.Element, ancestors: list[dict[str, str]]) -> None:
        nonlocal output
        if not output:
            return
        mid = next_mask_id()
        mask = ET.Element(
            f"{{{_SVG_NS}}}mask",
            {
                "id": mid,
                "maskUnits": "userSpaceOnUse",
                "maskContentUnits": "userSpaceOnUse",
                "x": "0",
                "y": "0",
                "width": "64",
                "height": "64",
                "mask-type": "luminance",
            },
        )
        mask.append(ET.Element(f"{{{_SVG_NS}}}path", {"d": "M0 0H64V64H0Z", "fill": "white"}))
        mask.append(_wrap_ancestors(shape, ancestors))
        defs_children.append(mask)

        grouped = ET.Element(f"{{{_SVG_NS}}}g", {"mask": f"url(#{mid})"})
        for prev in output:
            grouped.append(prev)
        output = [grouped]

    def walk(parent: ET.Element, ancestors: list[dict[str, str]]) -> None:
        for child in list(parent):
            local = _local_tag(child)
            if local == "defs":
                for dchild in list(child):
                    defs_children.append(copy.deepcopy(dchild))
            elif local == "title":
                titles.append(copy.deepcopy(child))
            elif local == "g":
                g_attrs = {k: v for k, v in child.attrib.items() if k != "id"}
                next_anc = ancestors + ([g_attrs] if g_attrs else [])
                walk(child, next_anc)
            else:
                fill_val = child.attrib.get("fill")
                stroke_val = child.attrib.get("stroke")
                fill_cut = isinstance(fill_val, str) and fill_val.lower() == needle
                stroke_cut = isinstance(stroke_val, str) and stroke_val.lower() == needle
                if not fill_cut and not stroke_cut:
                    output.append(_wrap_ancestors(copy.deepcopy(child), ancestors))
                    continue

                # SVG paint order: fill first, then stroke
                if fill_val != "none" and (fill_val is not None or stroke_val is None):
                    part = copy.deepcopy(child)
                    part.attrib.pop("id", None)
                    part.attrib["stroke"] = "none"
                    if fill_cut:
                        part.attrib["fill"] = "black"
                        apply_cutout(part, ancestors)
                    else:
                        output.append(_wrap_ancestors(part, ancestors))

                if stroke_val is not None and stroke_val != "none":
                    part = copy.deepcopy(child)
                    part.attrib.pop("id", None)
                    part.attrib["fill"] = "none"
                    if stroke_cut:
                        part.attrib["stroke"] = "black"
                        apply_cutout(part, ancestors)
                    else:
                        output.append(_wrap_ancestors(part, ancestors))

    walk(root, [])

    new_root = ET.Element(root.tag, dict(root.attrib))
    if defs_children:
        defs = ET.Element(f"{{{_SVG_NS}}}defs")
        for dchild in defs_children:
            defs.append(dchild)
        new_root.append(defs)
    for title in titles:
        new_root.append(title)
    for node in output:
        new_root.append(node)

    return ET.tostring(new_root, encoding="unicode")


def themed(
    svg: str,
    palette: dict,
    theme: str,
    accent: str = "",
    vision: str = "off",
    live: bool = False,
    namespace: str = "",
) -> str:
    """Apply transparent knockouts, semantic recolouring, guide strokes, and optional ID namespacing."""
    roles = palette.get("roles", {})
    if "gap" in roles:
        gap_src = roles["gap"].get("source", roles["gap"]["light"])
        svg = transparent_knockouts(svg, gap_src)

    if live:
        values = {r: colour_ref(palette, theme, accent, r, vision) for r in roles}
    else:
        values = role_values(palette, theme, accent, vision)

    keep_dash_sources: set[str] = set()
    for role_name, spec in roles.items():
        if role_name == "gap" or role_name.startswith("active-"):
            keep_dash_sources.add(spec.get("source", spec["light"]).lower())

    guide_marker = "__SC_GUIDE_STROKE__"

    def mark_dashed_guide(match: re.Match[str]) -> str:
        tag_text = match.group(0)

        def sub_stroke(sm: re.Match[str]) -> str:
            val = sm.group(2)
            if val.lower() in keep_dash_sources:
                return sm.group(0)
            return f"{sm.group(1)}{guide_marker}{sm.group(3)}"

        return _STROKE_ATTR_RE.sub(sub_stroke, tag_text)

    if "guide" in values:
        svg = _DASH_ELEM_RE.sub(mark_dashed_guide, svg)

    source_to_target: dict[str, str] = {}
    for role_name, spec in roles.items():
        if role_name == "line":
            continue
        src = spec.get("source", spec["light"]).lower()
        source_to_target[src] = values[role_name]

    svg = _ANY_HEX_RE.sub(lambda m: source_to_target.get(m.group(0).lower(), m.group(0)), svg)

    if "line" in values:
        svg = svg.replace("currentColor", values["line"])

    if "guide" in values:
        svg = svg.replace(guide_marker, values["guide"])

    if namespace:
        prefix = _NS_SANITIZE_RE.sub("-", namespace)
        svg = _ID_ATTR_RE.sub(rf"\g<1>{prefix}-\g<2>\g<3>", svg)
        svg = _URL_REF_RE.sub(rf"\g<1>{prefix}-\g<2>\g<3>", svg)

    return svg


def _primary_colour(palette: dict, theme: str, accent: str, vision: str, live: bool) -> str:
    roles = palette.get("roles", {})
    role = "active-3" if "active-3" in roles else "line"
    if live:
        return colour_ref(palette, theme, accent, role, vision)
    return role_values(palette, theme, accent, vision)[role]


def review_css(palette: dict, live: bool = False) -> str:
    """Generate light/dark x colour-vision CSS rules for the review application."""
    accents = palette.get("accents", {})
    dark_line = colour_ref(palette, "dark", "", "line", "off") if live else role_values(palette, "dark", "", "off")["line"]
    rules: list[str] = []

    for theme in ("light", "dark"):
        body_sel = "body:not(.dark)" if theme == "light" else "body.dark"
        for vision in VISIONS:
            sel = f'{body_sel}[data-vision="{vision}"]'
            accent_val = _primary_colour(palette, theme, "", vision, live)
            success_val = _primary_colour(palette, theme, "sketch" if "sketch" in accents else "", vision, live)
            warning_val = _primary_colour(palette, theme, "mesh" if "mesh" in accents else "", vision, live)
            error_val = _primary_colour(palette, theme, "constraint" if "constraint" in accents else "", vision, live)
            rules.append(
                f"{sel}{{"
                f"--review-accent:{accent_val};"
                f"--review-accent-ink:{dark_line};"
                f"--review-success:{success_val};"
                f"--review-warning:{warning_val};"
                f"--review-error:{error_val}"
                f"}}"
            )
            for acc in accents:
                acc_val = _primary_colour(palette, theme, acc, vision, live)
                rules.append(f'{sel} .card[data-accent="{acc}"]{{--icon-accent:{acc_val}}}')

    return "\n".join(rules)
