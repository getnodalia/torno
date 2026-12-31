# SPDX-License-Identifier: MIT OR Apache-2.0
"""Thread-safe persistence and SHA-256 verification for icon review acceptance and notes."""

from __future__ import annotations

import json
import os
import re
import threading
import tomllib
import uuid
from collections.abc import Collection, Iterable
from hashlib import sha256
from pathlib import Path

LOCK = threading.RLock()
D = str(Path(__file__).resolve().parent.parent)
REVIEW = str(Path(D) / "review.json")

_ID_RE = re.compile(r"^[a-z][a-z0-9_]*$")


def aliases() -> dict:
    """Load the `[alias]` table from `design/aliases.toml`."""
    path = Path(D) / "aliases.toml"
    if not path.is_file():
        return {}
    return tomllib.loads(path.read_text(encoding="utf-8")).get("alias", {})


def master_of(icon_id: str, al: dict | None = None) -> str:
    """Resolve an icon ID to its underlying SVG master stem."""
    table = aliases() if al is None else al
    entry = table.get(icon_id, icon_id)
    if isinstance(entry, dict):
        return str(entry.get("master", icon_id))
    return str(entry)


def lf(data: bytes) -> bytes:
    """Normalize CRLF line endings to LF so hashes match across operating systems."""
    return data.replace(b"\r\n", b"\n")


def _master_files(master: str, design: str | None = None) -> list[Path]:
    root = Path(D if design is None else design)
    svg_root = root / "svg"
    if not svg_root.is_dir():
        return []
    matches = sorted(svg_root.glob(f"*/{master}.svg"), key=lambda p: p.relative_to(root).as_posix())
    return [p for p in matches if p.is_file()]


def master_hash(master: str, design: str | None = None) -> str:
    """Hash all SVG files for `master` (including `small/` when present) with LF normalization."""
    root = Path(D if design is None else design)
    digest = sha256()
    for file_path in _master_files(master, str(root)):
        rel = file_path.relative_to(root).as_posix()
        digest.update(rel.encode("utf-8"))
        digest.update(lf(file_path.read_bytes()))
    return digest.hexdigest()


def load() -> dict:
    """Load `review.json` into normalized `{'final': dict, 'notes': dict}` form."""
    path = Path(REVIEW)
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return {"final": {}, "notes": {}}

    raw_final = raw.get("final", {})
    if isinstance(raw_final, list):
        final = {str(item): "" for item in raw_final}
    elif isinstance(raw_final, dict):
        final = {str(k): str(v) if isinstance(v, str) else "" for k, v in raw_final.items()}
    else:
        final = {}

    raw_notes = raw.get("notes", {})
    notes: dict[str, str] = {}
    if isinstance(raw_notes, dict):
        for k, v in raw_notes.items():
            if isinstance(v, str) and v.strip():
                notes[str(k)] = v

    return {"final": final, "notes": notes}


def valid_final(state: dict | None = None) -> dict[str, str]:
    """Return only those `final` entries whose master exists and matches its recorded hash."""
    current = load() if state is None else state
    al = aliases()
    valid: dict[str, str] = {}
    for icon_id, recorded in current.get("final", {}).items():
        if not recorded:
            continue
        master = master_of(icon_id, al)
        if not _master_files(master):
            continue
        if recorded == master_hash(master):
            valid[icon_id] = recorded
    return valid


def save(final: dict[str, str], notes: dict[str, str]) -> None:
    """Atomically write normalized `final` hashes and non-blank `notes` to `review.json`."""
    with LOCK:
        al = aliases()
        clean_final: dict[str, str] = {}
        for icon_id in sorted(final):
            if not isinstance(icon_id, str) or not _ID_RE.match(icon_id):
                continue
            digest = final[icon_id]
            if not digest:
                digest = master_hash(master_of(icon_id, al))
            clean_final[icon_id] = digest

        clean_notes: dict[str, str] = {}
        for icon_id in sorted(notes):
            if not isinstance(icon_id, str) or not _ID_RE.match(icon_id):
                continue
            note = notes[icon_id]
            if isinstance(note, str) and note.strip():
                clean_notes[icon_id] = note

        payload = {"version": 1, "final": clean_final, "notes": clean_notes}
        serialized = json.dumps(payload, indent=1, ensure_ascii=False) + "\n"

        target = Path(REVIEW)
        tmp = target.parent / f"{target.name}.{uuid.uuid4().hex}.tmp"
        try:
            tmp.write_text(serialized, encoding="utf-8", newline="\n")
            os.replace(tmp, target)
        except Exception:
            if tmp.exists():
                tmp.unlink()
            raise


def resolve(masters_or_ids: Iterable[str]) -> list[str]:
    """Remove notes matching any icon or master in `masters_or_ids` and return cleared IDs."""
    done = set(masters_or_ids)
    with LOCK:
        state = load()
        al = aliases()
        notes = dict(state["notes"])
        cleared = sorted(icon_id for icon_id in notes if icon_id in done or master_of(icon_id, al) in done)
        if cleared:
            for icon_id in cleared:
                notes.pop(icon_id, None)
            save(state["final"], notes)
        return cleared


def resolve_export(request: dict, written: Collection[str]) -> list[str]:
    """Clear exported notes only when their master was rewritten, unprotected, and text unchanged."""
    written_set = set(written)
    with LOCK:
        state = load()
        al = aliases()
        protected = {master_of(icon_id, al) for icon_id in valid_final(state)}
        notes = dict(state["notes"])
        cleared: list[str] = []

        for icon_id, expected_note in request.get("notes", {}).items():
            master = master_of(icon_id, al)
            if master in written_set and master not in protected and notes.get(icon_id) == expected_note:
                notes.pop(icon_id, None)
                cleared.append(icon_id)

        cleared.sort()
        if cleared:
            save(state["final"], notes)
        return cleared
