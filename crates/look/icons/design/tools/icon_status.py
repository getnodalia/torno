# SPDX-License-Identifier: MIT OR Apache-2.0
"""Icon discovery scanner, inventory/check CLI, static HTML generator, and loopback review server."""

from __future__ import annotations

import datetime
import html
import json
import os
import re
import sys
import tomllib
import uuid
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
DESIGN = TOOLS.parent
ROOT = DESIGN.parent.parent.parent.parent

sys.path.insert(0, str(TOOLS))
import icon_palette
import review_state

SERVER_REV = ""

TABS: list[str] = ["SOLID", "SURFACE", "MESH", "SHEET METAL", "PLASTIC", "RENDER", "SKETCH"]
PANELS: list[str] = [
    "CREATE",
    "MODIFY",
    "ASSEMBLE",
    "POSITION",
    "CONFIGURE",
    "CONSTRUCT",
    "CONSTRAINTS",
    "SETUP",
    "SCENE",
    "IMAGE",
    "INSPECT",
    "INSERT",
    "SELECT",
    "FINISH SKETCH",
]
UI_NAMES: dict[str, str] = {
    "browser.rs": "Browser",
    "timeline.rs": "Timeline",
    "timeline_left.rs": "Timeline",
    "context_menu.rs": "Context menus",
    "update.rs": "Update banner",
    "sketch constraint glyph": "Sketch constraint glyphs",
}

_CMD_RE = re.compile(r'(?:CommandSpec::new|planned!)\(\s*"([^"]+)"\s*,\s*"([^"]*)"')
_ICON_CALL_RE = re.compile(r'\.icon\(\s*"([^"]+)"')
_AT_CALL_RE = re.compile(r'\.at\(\s*"([^"]+)"\s*,\s*"([^"]+)"')
_PAINT_CALL_RE = re.compile(r"icons::paint[a-z_]*\((.*?);", re.DOTALL)
_QUOTED_ID_RE = re.compile(r'"([a-z][a-z0-9_]*)"')
_PATTERN_CALL_RE = re.compile(r"\bpattern_toggle\([^;]*?\);", re.DOTALL)
_PATTERN_ARG_RE = re.compile(r'pattern_toggle\(\s*\w+\s*,\s*(?:"[^"]*"|\w+)\s*,\s*"[^"]*"\s*,\s*"([a-z][a-z0-9_]*)"')
_TUPLE_LOOP_RE = re.compile(r"for\s*\(i,\s*\(label,\s*icon,\s*tip\)\)\s*in\s*\[(.*?)\]\s*\.iter\(", re.DOTALL)
_TUPLE_ITEM_RE = re.compile(r'\("[^"]*",\s*"([a-z][a-z0-9_]*)",\s*"[^"]*"\)')
_WINDOW_NEW_RE = re.compile(r'\b(?:Window|Confirm)::new\([^;]*?,\s*"([a-z][a-z0-9_]*)"\s*,', re.DOTALL)
_WINDOW_PAGE_RE = re.compile(r'\bWindowPage\s*\{[^}]*?\bicon:\s*"([a-z][a-z0-9_]*)"', re.DOTALL)
_MARKER_RE = re.compile(r'=>\s*"(c_[a-z_]+)"')
_VALID_ID_RE = re.compile(r"^[a-z][a-z0-9_]*$")

_MISSING_SVG = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">'
    "<title>Missing artwork</title>"
    '<path d="M10 10L54 10L54 54L10 54Z" fill="none" stroke="currentColor" '
    'stroke-width="2" stroke-dasharray="3 5" stroke-linejoin="round" stroke-linecap="round"/>'
    "</svg>"
)
_MAX_BODY = 4_000_000


def _load_palette() -> dict:
    return tomllib.loads((DESIGN / "palette.toml").read_text(encoding="utf-8"))


def _load_aliases() -> dict:
    path = DESIGN / "aliases.toml"
    if not path.is_file():
        return {}
    return tomllib.loads(path.read_text(encoding="utf-8")).get("alias", {})


def ui_icon_names(source: str) -> set[str]:
    """Extract icon ID string literals referenced directly from a Rust UI source file."""
    found: set[str] = set()
    for match in _PAINT_CALL_RE.finditer(source):
        for ident in _QUOTED_ID_RE.findall(match.group(1)):
            found.add(ident)
    for match in _PATTERN_CALL_RE.finditer(source):
        inner = _PATTERN_ARG_RE.search(match.group(0))
        if inner:
            found.add(inner.group(1))
    for match in _TUPLE_LOOP_RE.finditer(source):
        for ident in _TUPLE_ITEM_RE.findall(match.group(1)):
            found.add(ident)
    for ident in _WINDOW_NEW_RE.findall(source):
        found.add(ident)
    for ident in _WINDOW_PAGE_RE.findall(source):
        found.add(ident)
    return found


def requested_icons() -> dict[str, bool]:
    """Parse `design/requested_icons.txt` mapping icon ID -> whether it rendered as placeholder."""
    path = DESIGN / "requested_icons.txt"
    if not path.is_file():
        return {}
    result: dict[str, bool] = {}
    for lineno, raw_line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        parts = raw_line.rstrip("\r\n").split("\t")
        if len(parts) != 2 or not _VALID_ID_RE.match(parts[0]) or parts[1] not in ("true", "false"):
            raise ValueError(f"{path}:{lineno}: invalid requested_icons entry '{raw_line}'")
        icon_id, flag = parts[0], parts[1] == "true"
        if icon_id in result:
            raise ValueError(f"{path}:{lineno}: duplicate icon '{icon_id}'")
        result[icon_id] = flag
    return result


def scan() -> dict:
    """Discover all icons across masters, aliases, engine commands, UI code, and runtime audit."""
    palette = _load_palette()
    alias_raw = _load_aliases()

    masters: dict[str, tuple[str, Path]] = {}
    svg_root = DESIGN / "svg"
    if svg_root.is_dir():
        for svg_path in sorted(svg_root.glob("*/*.svg")):
            family = svg_path.parent.name
            if family == "small":
                continue
            masters[svg_path.stem] = (family, svg_path)

    uses: dict[str, list[str]] = {}
    where: dict[str, list[tuple[str, str, str]]] = {}
    unassigned: list[str] = []

    engine_src = ROOT / "crates" / "engine" / "src"
    if engine_src.is_dir():
        for rs_file in sorted(engine_src.rglob("*.rs")):
            src = rs_file.read_text(encoding="utf-8")
            matches = list(_CMD_RE.finditer(src))
            for idx, match in enumerate(matches):
                cmd_id = match.group(1)
                end = matches[idx + 1].start() if idx + 1 < len(matches) else len(src)
                chunk = src[match.start() : end]
                icon_m = _ICON_CALL_RE.search(chunk)
                if icon_m:
                    icon_id = icon_m.group(1)
                    uses.setdefault(icon_id, []).append(cmd_id)
                    at_m = _AT_CALL_RE.search(chunk)
                    if at_m:
                        where.setdefault(icon_id, []).append((at_m.group(1), at_m.group(2), cmd_id))
                else:
                    unassigned.append(cmd_id)

    ui_src = ROOT / "crates" / "ui-egui" / "src"
    if ui_src.is_dir():
        for rs_file in sorted(ui_src.rglob("*.rs")):
            rel = rs_file.relative_to(ui_src).as_posix()
            for icon_id in sorted(ui_icon_names(rs_file.read_text(encoding="utf-8"))):
                uses.setdefault(icon_id, []).append(f"ui:{rel}")

    runtime = requested_icons()
    for icon_id in sorted(runtime):
        uses.setdefault(icon_id, []).append("ui:runtime audit")

    markers_file = ui_src / "icons" / "markers.rs"
    if markers_file.is_file():
        for icon_id in sorted(set(_MARKER_RE.findall(markers_file.read_text(encoding="utf-8")))):
            uses.setdefault(icon_id, []).append("ui:sketch constraint glyph")

    alias_targets = {review_state.master_of(alias_id, alias_raw) for alias_id in alias_raw}

    rows: list[dict] = []
    all_ids = sorted(set(uses) | set(masters) | set(alias_raw))
    for icon_id in all_ids:
        master, accent = icon_palette.resolve(palette, alias_raw, icon_id)
        is_done = master in masters and icon_id != "placeholder" and not runtime.get(icon_id, False)
        status = "done" if is_done else "placeholder"
        if not is_done:
            master = "placeholder"

        raw_uses = uses.get(icon_id, [])
        commands = sorted({u for u in raw_uses if not u.startswith("ui:")})
        ui_refs = sorted({u[3:] for u in raw_uses if u.startswith("ui:")})
        rows.append(
            {
                "id": icon_id,
                "status": status,
                "master": master,
                "accent": accent,
                "commands": commands,
                "ui": ui_refs,
                "where": where.get(icon_id, []),
                "alias_target": icon_id in alias_targets,
            }
        )

    counted = [r for r in rows if r["id"] != "placeholder"]
    total = len(counted)
    done = sum(1 for r in counted if r["status"] == "done")
    missing = total - done
    assigned_cmds = sum(len(r["commands"]) for r in counted)
    summary = f"{total} discovered icon ids \u00b7 {done} with artwork \u00b7 {missing} missing \u00b7 {assigned_cmds} assigned commands."
    if unassigned:
        summary += f" {len(unassigned)} commands have no icon assignment."

    return {
        "rows": rows,
        "masters": masters,
        "aliases": alias_raw,
        "palette": palette,
        "unassigned": sorted(set(unassigned)),
        "summary": summary,
    }


def art_rev() -> str:
    """Compute a 16-hex content revision hash across artwork, tools, and source references."""
    digest = sha256()
    digest.update(SERVER_REV.encode("utf-8"))

    candidates: set[Path] = set()
    for folder, pattern in (
        (DESIGN / "svg", "*/*.svg"),
        (TOOLS / "review", "*"),
        (ROOT / "crates" / "engine" / "src", "**/*.rs"),
        (ROOT / "crates" / "ui-egui" / "src", "**/*.rs"),
        (TOOLS, "*.py"),
    ):
        if folder.is_dir():
            for path in folder.glob(pattern):
                if path.is_file():
                    candidates.add(path.resolve())

    for single in (
        DESIGN / "palette.toml",
        DESIGN / "aliases.toml",
        Path(__file__).resolve(),
        DESIGN / "requested_icons.txt",
    ):
        if single.is_file():
            candidates.add(single.resolve())

    for file_path in sorted(candidates, key=lambda p: p.as_posix()):
        try:
            rel = file_path.relative_to(ROOT).as_posix()
        except ValueError:
            rel = file_path.as_posix()
        digest.update(rel.encode("utf-8") + b"\0")
        digest.update(sha256(review_state.lf(file_path.read_bytes())).digest())

    return digest.hexdigest()[:16]


def _rank(order: list[str], value: str) -> int:
    try:
        return order.index(value)
    except ValueError:
        return len(order)


def group_of(row: dict) -> tuple[int, int, str, str]:
    """Assign a stable `(tab_rank, panel_rank, tab_label, panel_label)` group key for `row`."""
    if row["where"]:
        best_tab, best_panel, _ = min(row["where"], key=lambda item: (_rank(TABS, item[0]), _rank(PANELS, item[1]), item[0], item[1]))
        return (_rank(TABS, best_tab), _rank(PANELS, best_panel), best_tab, best_panel)
    if row["ui"]:
        pretty = sorted({UI_NAMES.get(ref, ref) for ref in row["ui"]})
        return (50, 0, "IN THE APP", " \u00b7 ".join(pretty))
    if row["commands"]:
        return (60, 0, "MENUS & PALETTE", "commands without a toolbar button")
    if row["alias_target"]:
        return (65, 0, "SHARED MASTERS", "used through aliases")
    return (70, 0, "UNUSED", "no app use yet")


def palette_state() -> dict:
    """Return current palette revision and UI token descriptors."""
    pal_path = DESIGN / "palette.toml"
    palette = tomllib.loads(pal_path.read_text(encoding="utf-8"))
    return {"revision": icon_palette.revision(pal_path), "tokens": icon_palette.tokens(palette)}


def _render_card_art(icon_id: str, master: str, accent: str, missing: bool, masters: dict, palette: dict) -> tuple[str, bool]:
    small_path = DESIGN / "svg" / "small" / f"{master}.svg"
    has_small = (not missing) and small_path.is_file()
    raw_full = _MISSING_SVG if missing else masters[master][1].read_text(encoding="utf-8")
    raw_small = small_path.read_text(encoding="utf-8") if has_small else ""

    chunks: list[str] = []
    for vision in icon_palette.VISIONS:
        parts: list[str] = []
        for theme, full_cls, small_cls in (("light", "al", "sl"), ("dark", "ad", "sd")):
            full_svg = icon_palette.themed(
                raw_full,
                palette,
                theme,
                accent,
                vision=vision,
                live=True,
                namespace=f"review-{icon_id}-{vision}-{theme}-full",
            )
            parts.append(f'<span class="{full_cls}">{full_svg}</span>')
            if has_small:
                small_svg = icon_palette.themed(
                    raw_small,
                    palette,
                    theme,
                    accent,
                    vision=vision,
                    live=True,
                    namespace=f"review-{icon_id}-{vision}-{theme}-small",
                )
                parts.append(f'<span class="{small_cls}">{small_svg}</span>')
        chunks.append(f'<span class="vision vision-{vision}">{"".join(parts)}</span>')

    art_cls = "art hs" if has_small else "art"
    return f'<div class="{art_cls}">{"".join(chunks)}</div>', has_small


def build_page(serving: bool, out_name: str = "icon-status.html") -> str:
    """Build the complete icon review HTML document."""
    data = scan()
    palette = data["palette"]
    masters = data["masters"]
    aliases = data["aliases"]
    rv = review_state.load()
    valid = review_state.valid_final(rv)
    protected_masters = {review_state.master_of(i, aliases) for i in valid}

    shown_rows = [r for r in data["rows"] if r["id"] != "placeholder"]
    shown_rows.sort(key=lambda r: (group_of(r), r["id"]))

    tabs_seen: list[str] = []
    cards_html: list[str] = []
    last_group: tuple[str, str] | None = None
    last_tab: str | None = None
    hashes: dict[str, str] = {}

    for row in shown_rows:
        _, _, tab, panel = group_of(row)
        if tab not in tabs_seen:
            tabs_seen.append(tab)
        if (tab, panel) != last_group:
            first_of_tab = tab != last_tab
            gm_cls = "gm tab" if first_of_tab else "gm"
            gm_text = f"{tab} \u25b8 {panel}" if first_of_tab else panel
            cards_html.append(
                f'<i class="{gm_cls}" data-tab="{html.escape(tab, quote=True)}" '
                f'title="{html.escape(f"{tab} \u25b8 {panel}", quote=True)}">{html.escape(gm_text)}</i>'
            )
            last_group = (tab, panel)
            last_tab = tab

        icon_id = row["id"]
        master = row["master"]
        accent = row["accent"]
        missing = row["status"] != "done"
        if not missing:
            hashes[icon_id] = review_state.master_hash(master)

        art_html, _ = _render_card_art(icon_id, master, accent, missing, masters, palette)

        example = row["commands"][0] if row["commands"] else (", ".join(row["ui"]) if row["ui"] else "")
        search_key = f"{icon_id} {example} {accent} {panel.lower()}".lower()
        tip_parts = [icon_id]
        if master != icon_id:
            tip_parts.append(f"master: {master}")
        if accent:
            tip_parts.append(f"accent: {accent}")
        if example:
            tip_parts.append(example)
        tip = " \u00b7 ".join(tip_parts)

        meta_parts = [f"<b>{html.escape(icon_id)}</b>"]
        if master != icon_id:
            meta_parts.append(f'<span class="src"> = {html.escape(master)}</span>')
        if accent:
            meta_parts.append(f' <i class="acc">{html.escape(accent)} accent</i>')
        if row["status"] != "done":
            meta_parts.append(f' <i class="st">{html.escape(row["status"])}</i>')
        if icon_id not in valid and (not missing) and review_state.master_of(icon_id, aliases) in protected_masters:
            meta_parts.append(
                ' <span class="shared" title="Another icon sharing this master is accepted as final">shared artwork accepted</span>'
            )
        if icon_id in rv["final"] and icon_id not in valid:
            meta_parts.append(' <i class="st">changed since acceptance</i>')
        meta_parts.append(f"<br><small>{html.escape(example)}</small>")

        ck_disabled = " disabled" if missing else ""
        cards_html.append(
            f'<div class="card" data-id="{html.escape(icon_id, quote=True)}" '
            f'data-accent="{html.escape(accent, quote=True)}" '
            f'data-tab="{html.escape(tab, quote=True)}" '
            f'data-k="{html.escape(search_key, quote=True)}" '
            f'title="{html.escape(tip, quote=True)}" '
            f'data-missing="{"true" if missing else "false"}">'
            f"{art_html}"
            f'<div class="meta">{"".join(meta_parts)}</div>'
            f'<button type="button" class="ck" title="Accept as final" '
            f'aria-label="Accept {html.escape(icon_id, quote=True)} as final"{ck_disabled}>\u2713</button>'
            f'<button type="button" class="nt" title="Notes">\u270e</button>'
            f"</div>"
        )

    tab_chips = "".join(
        f'<button type="button" class="chip" data-tab="{html.escape(t, quote=True)}">{html.escape(t.title())}</button>'
        for t in tabs_seen
    )
    warnings = (
        f"Unassigned commands ({len(data['unassigned'])}): {', '.join(data['unassigned'])}" if data["unassigned"] else ""
    )

    state_obj = {
        "final": sorted(valid),
        "notes": rv["notes"],
        "serving": serving,
        "rev": art_rev(),
        "palette": palette_state(),
        "hashes": hashes,
    }
    state_json = json.dumps(state_obj, ensure_ascii=False).replace("<", "\\u003c")

    review_dir = TOOLS / "review"
    template = (review_dir / "index.html").read_text(encoding="utf-8")
    css = (review_dir / "review.css").read_text(encoding="utf-8")
    js = (review_dir / "review.js").read_text(encoding="utf-8")
    pal_css = icon_palette.palette_css(palette) + "\n" + icon_palette.review_css(palette, live=True)
    guide_href = "/guide" if serving else f"{out_name}.guide.html"

    page = (
        template.replace("@@CSS@@", css)
        .replace("@@PALETTE_CSS@@", pal_css)
        .replace("@@TABS@@", tab_chips)
        .replace("@@GUIDE@@", html.escape(guide_href, quote=True))
        .replace("@@SUMMARY@@", html.escape(data["summary"]))
        .replace("@@WARNINGS@@", html.escape(warnings))
        .replace("@@CARDS@@", "\n".join(cards_html))
        .replace("@@JS@@", js)
        .replace("@@STATE@@", state_json)
    )
    return page


def build_guide() -> str:
    """Build the HTML style guide page from `author/bases.py` and `design/references.toml`."""
    author_dir = str(TOOLS / "author")
    if author_dir not in sys.path:
        sys.path.insert(0, author_dir)
    import bases

    palette = _load_palette()
    aliases = _load_aliases()
    masters: dict[str, Path] = {}
    svg_root = DESIGN / "svg"
    if svg_root.is_dir():
        for svg_path in sorted(svg_root.glob("*/*.svg")):
            if svg_path.parent.name != "small":
                masters[svg_path.stem] = svg_path

    sections: list[str] = []

    base_cards: list[str] = []
    for title, raw_svg in bases.examples().items():
        slug = re.sub(r"[^a-zA-Z0-9]+", "-", title.lower()).strip("-")
        light_svg = icon_palette.themed(raw_svg, palette, "light", namespace=f"guide-base-{slug}-light")
        base_cards.append(f'<article><h3>{html.escape(title)}</h3><div class="pair"><span class="light">{light_svg}</span></div></article>')
    sections.append(
        "<section><h2>Canonical bases</h2><p>Standard isometric projections and base solids.</p>"
        f'<div class="examples">{"".join(base_cards)}</div></section>'
    )

    refs_path = DESIGN / "references.toml"
    if refs_path.is_file():
        refs = tomllib.loads(refs_path.read_text(encoding="utf-8"))
        for cat_key, spec in refs.get("category", {}).items():
            label = spec.get("label", cat_key.replace("_", " ").title())
            rule = spec.get("rule", "")
            label_dashed = re.sub(r"[^a-zA-Z0-9]+", "-", label.lower()).strip("-")
            cards: list[str] = []
            for name in spec.get("icons", []):
                master, accent = icon_palette.resolve(palette, aliases, name)
                svg_path = masters.get(master)
                raw = svg_path.read_text(encoding="utf-8") if svg_path and svg_path.is_file() else _MISSING_SVG
                light_svg = icon_palette.themed(raw, palette, "light", accent, namespace=f"guide-{label_dashed}-{name}-light")
                dark_svg = icon_palette.themed(raw, palette, "dark", accent, namespace=f"guide-{label_dashed}-{name}-dark")
                cards.append(
                    f"<article><h3>{html.escape(name)}</h3>"
                    f'<div class="pair"><span class="light">{light_svg}</span><span class="dark">{dark_svg}</span></div>'
                    "</article>"
                )
            sections.append(
                f"<section><h2>{html.escape(label)}</h2><p>{html.escape(rule)}</p>"
                f'<div class="examples">{"".join(cards)}</div></section>'
            )

    template = (TOOLS / "review" / "guide.html").read_text(encoding="utf-8")
    return template.replace("@@EXAMPLES@@", "\n".join(sections))


def _merge_and_save_review(body: dict) -> None:
    base = body.get("base")
    if not isinstance(base, dict):
        raise ValueError("missing base snapshot")
    inc_final_raw = body.get("final", [])
    inc_notes_raw = body.get("notes", {})
    base_final_raw = base.get("final", [])
    base_notes_raw = base.get("notes", {})
    if not (
        isinstance(inc_final_raw, list)
        and isinstance(base_final_raw, list)
        and isinstance(inc_notes_raw, dict)
        and isinstance(base_notes_raw, dict)
    ):
        raise ValueError("invalid review payload structure")

    inc_final = {str(x) for x in inc_final_raw}
    base_final = {str(x) for x in base_final_raw}
    added = inc_final - base_final
    removed = base_final - inc_final

    if added:
        if body.get("rev") != art_rev():
            raise ValueError("artwork changed since page load; rescan before accepting")
        scanned = scan()
        status_by_id = {r["id"]: r["status"] for r in scanned["rows"]}
        for icon_id in sorted(added):
            if status_by_id.get(icon_id, "placeholder") == "placeholder":
                raise ValueError(f"cannot accept missing or placeholder icon '{icon_id}'")

    disk = review_state.load()
    merged_final: dict[str, str] = {}
    for icon_id in (set(disk["final"]) | added) - removed:
        merged_final[icon_id] = "" if icon_id in added else disk["final"].get(icon_id, "")

    merged_notes = dict(disk["notes"])
    all_note_keys = set(base_notes_raw) | set(inc_notes_raw)
    for key in all_note_keys:
        old_val = base_notes_raw.get(key, "")
        new_val = inc_notes_raw.get(key, "")
        if old_val != new_val:
            if isinstance(new_val, str) and new_val.strip():
                merged_notes[str(key)] = new_val
            else:
                merged_notes.pop(str(key), None)

    review_state.save(merged_final, merged_notes)


def _write_export_inbox() -> dict:
    r = review_state.load()
    al = review_state.aliases()
    valid = review_state.valid_final(r)
    protected = {review_state.master_of(i, al) for i in valid}
    todo = sorted(i for i in r["notes"] if i not in valid and review_state.master_of(i, al) not in protected)

    res: dict = {"ok": True, "sent": len(todo)}
    if todo:
        inbox = ROOT / "target" / "codex-icon-review" / "inbox"
        inbox.mkdir(parents=True, exist_ok=True)
        request_id = uuid.uuid4().hex
        payload = {
            "version": 1,
            "id": request_id,
            "created_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "notes": {i: r["notes"][i] for i in todo},
        }
        dest = inbox / f"{request_id}.json"
        tmp = inbox / f"{request_id}.json.tmp"
        try:
            tmp.write_text(json.dumps(payload, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
            os.replace(tmp, dest)
        except Exception:
            if tmp.exists():
                tmp.unlink()
            raise
        res["request_id"] = request_id
    return res


class Handler(BaseHTTPRequestHandler):
    """Loopback HTTP request handler for the live icon review web app."""

    def log_message(self, format: str, *args: object) -> None:
        return

    def _send(self, code: int, content_type: str, body: bytes) -> None:
        self.send_response(code)
        self.send_header("Content-Type", content_type)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _send_json(self, code: int, obj: dict) -> None:
        self._send(code, "application/json; charset=utf-8", json.dumps(obj, ensure_ascii=False).encode("utf-8"))

    def _read_json(self) -> dict:
        raw_len = self.headers.get("Content-Length")
        try:
            length = int(raw_len) if raw_len is not None else 0
        except ValueError as exc:
            raise ValueError("invalid Content-Length") from exc
        if length <= 0 or length > _MAX_BODY:
            raise ValueError("request body empty or too large")
        raw = self.rfile.read(length)
        data = json.loads(raw.decode("utf-8"))
        if not isinstance(data, dict):
            raise ValueError("JSON body must be an object")
        return data

    def do_GET(self) -> None:
        path = self.path.split("?", 1)[0]
        if path in ("/", "/index.html"):
            self._send(200, "text/html; charset=utf-8", build_page(True).encode("utf-8"))
        elif path == "/guide":
            self._send(200, "text/html; charset=utf-8", build_guide().encode("utf-8"))
        elif path == "/api/review":
            with review_state.LOCK:
                rv = review_state.load()
                valid = review_state.valid_final(rv)
            self._send_json(200, {"final": sorted(valid), "notes": rv["notes"], "rev": art_rev()})
        elif path == "/api/palette":
            with review_state.LOCK:
                state = palette_state()
            self._send_json(200, state)
        else:
            self._send(404, "text/plain; charset=utf-8", b"not found")

    def do_POST(self) -> None:
        path = self.path.split("?", 1)[0]
        if path not in ("/api/review", "/api/export", "/api/palette"):
            self._send(404, "text/plain; charset=utf-8", b"not found")
            return
        try:
            body = self._read_json()
            with review_state.LOCK:
                if path == "/api/palette":
                    base_rev = body.get("revision")
                    changes = body.get("changes")
                    if not isinstance(base_rev, str):
                        raise ValueError("missing palette revision")
                    icon_palette.save_colours(DESIGN / "palette.toml", base_rev, changes)
                    st = palette_state()
                    self._send_json(200, {"ok": True, "revision": st["revision"], "tokens": st["tokens"]})
                elif path == "/api/review":
                    _merge_and_save_review(body)
                    self._send_json(200, {"ok": True})
                else:
                    _merge_and_save_review(body)
                    self._send_json(200, _write_export_inbox())
        except Exception as exc:
            self._send_json(400, {"ok": False, "error": str(exc)})


def _write_csv(data: dict) -> None:
    out_path = ROOT / "target" / "icon-inventory.csv"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    lines = ["icon,status,master,accent,commands,example_command,used_by_ui\n"]
    for row in data["rows"]:
        if row["id"] == "placeholder":
            continue
        master = "" if row["status"] == "placeholder" else row["master"]
        example = row["commands"][0] if row["commands"] else ""
        used_by_ui = ";".join(row["ui"])
        lines.append(
            f'{row["id"]},{row["status"]},{master},{row["accent"]},{len(row["commands"])},{example},"{used_by_ui}"\n'
        )
    out_path.write_text("".join(lines), encoding="utf-8", newline="\n")
    print(f"wrote {out_path.relative_to(ROOT).as_posix()}")


def _print_notes(data: dict) -> None:
    rv = review_state.load()
    valid = review_state.valid_final(rv)
    by_id = {r["id"]: r for r in data["rows"]}
    print(data["summary"])
    work_count = 0
    for icon_id in sorted(rv["notes"]):
        if icon_id in valid:
            continue
        work_count += 1
        row = by_id.get(icon_id)
        master = row["master"] if row else review_state.master_of(icon_id, data["aliases"])
        accent = row["accent"] if row else ""
        acc_part = f", {accent} accent" if accent else ""
        indented = rv["notes"][icon_id].replace("\n", "\n  ")
        print(f"\n{icon_id}  (master {master}{acc_part})\n  {indented}")
    total = sum(1 for r in data["rows"] if r["id"] != "placeholder")
    print(f"\n{work_count} icon(s) with notes to work on; {len(valid)} final of {total}.")


def main(argv: list[str] | None = None) -> int:
    global SERVER_REV
    args = list(sys.argv[1:] if argv is None else argv)

    if "--resolve" in args:
        idx = args.index("--resolve") + 1
        ids: list[str] = []
        while idx < len(args) and not args[idx].startswith("--"):
            ids.append(args[idx])
            idx += 1
        cleared = review_state.resolve(ids)
        print(f"cleared notes: {' '.join(cleared) if cleared else 'none'}")
        return 0

    if "--check" in args:
        data = scan()
        print(data["summary"])
        missing_any = any(r["status"] == "placeholder" for r in data["rows"] if r["id"] != "placeholder")
        return 1 if (data["unassigned"] or missing_any) else 0

    if "--notes" in args:
        _print_notes(scan())
        return 0

    want_csv = "--csv" in args
    want_summary = "--summary" in args
    want_serve = "--serve" in args

    if want_summary and not want_csv and not want_serve:
        print(scan()["summary"])
        return 0

    if want_csv:
        data = scan()
        if want_summary:
            print(data["summary"])
        _write_csv(data)
        if want_summary and not want_serve:
            return 0

    if want_serve:
        SERVER_REV = uuid.uuid4().hex
        port = 8770
        sidx = args.index("--serve")
        if sidx + 1 < len(args) and args[sidx + 1].isdigit():
            port = int(args[sidx + 1])
        rv = review_state.load()
        review_state.save(rv["final"], rv["notes"])
        server = ThreadingHTTPServer(("127.0.0.1", port), Handler)  # NOSONAR: loopback-only dev preview
        rel_review = Path(review_state.REVIEW).relative_to(ROOT).as_posix()
        print(f"review page: http://127.0.0.1:{port}  (saves {rel_review}; Ctrl-C to stop)", flush=True)  # NOSONAR: loopback-only dev preview
        try:
            server.serve_forever()  # NOSONAR: loopback-only dev preview
        except KeyboardInterrupt:
            pass
        finally:
            server.server_close()
        return 0

    out_path = ROOT / "target" / "icon-status.html"
    if "--out" in args:
        oidx = args.index("--out")
        if oidx + 1 < len(args):
            out_path = Path(args[oidx + 1]).resolve()
    out_path.parent.mkdir(parents=True, exist_ok=True)
    html_text = build_page(False, out_name=out_path.name)
    out_path.write_text(html_text, encoding="utf-8", newline="\n")

    if (DESIGN / "references.toml").is_file():
        guide_path = Path(f"{out_path}.guide.html")
        guide_html = build_guide().replace('href="/"', f'href="{html.escape(out_path.name, quote=True)}"')
        guide_path.write_text(guide_html, encoding="utf-8", newline="\n")

    kb = max(1, (len(html_text.encode("utf-8")) + 1023) // 1024)
    try:
        shown_path = out_path.relative_to(ROOT).as_posix()
    except ValueError:
        shown_path = str(out_path)
    print(f"wrote {shown_path} ({kb} KB)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
