# SPDX-License-Identifier: MIT OR Apache-2.0
"""SVG authoring primitives, 30-degree isometric projection, and bounding-box helpers for 64x64 icons."""

from __future__ import annotations

import math
import re
import tomllib
from collections.abc import Iterable, Sequence
from pathlib import Path

_DESIGN = Path(__file__).resolve().parent.parent.parent
OUT = str(_DESIGN / "svg" / "model")
PALETTE: dict = tomllib.loads((_DESIGN / "palette.toml").read_text(encoding="utf-8"))


def source(role: str) -> str:
    """Return the master SVG source hex colour for a semantic role."""
    spec = PALETTE["roles"][role]
    return spec.get("source", spec["light"])


INK: str = source("ink")
GAP: str = source("gap")
GUIDE: str = source("guide")
P1: str = source("passive-1")
P2: str = source("passive-2")
P3: str = source("passive-3")
A1: str = source("active-1")
A2: str = source("active-2")
A3: str = source("active-3")

OW: float = float(PALETTE["strokes"]["geometry"])
AW: float = float(PALETTE["strokes"]["action"])
NW: float = float(PALETTE["strokes"]["navigation"])
R3: float = math.sqrt(3.0)

_ACTIVE_SOURCES: tuple[str, ...] = (GAP, A1, A2, A3)
_TOKEN_RE = re.compile(r"[MLCQAZ]|-?(?:\d+(?:\.\d+)?|\.\d+)")
_PATH_D_ATTR_RE = re.compile(r'\bd="([^"]+)"')
_CX_RE = re.compile(r'\bcx="([^"]+)"')
_CY_RE = re.compile(r'\bcy="([^"]+)"')
_R_RE = re.compile(r'\br="([^"]+)"')
_STROKE_W_RE = re.compile(r'\bstroke-width="([^"]+)"')


def f(v: float) -> str:
    """Format a coordinate to at most 2 decimal places without trailing zeros or '-0'."""
    s = f"{float(v):.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("", "-0") else s


def pts(ps: Iterable[tuple[float, float]]) -> str:
    """Build an open `M x y L x y ...` SVG path string from 2D points."""
    parts: list[str] = []
    for idx, (x, y) in enumerate(ps):
        cmd = "M" if idx == 0 else "L"
        parts.append(f"{cmd}{f(x)} {f(y)}")
    return "".join(parts)


def poly(ps: Iterable[tuple[float, float]], close: bool = True) -> str:
    """Build a polygon path string, optionally closed with `Z`."""
    d = pts(ps)
    return f"{d}Z" if close and d else d


def ell(cx: float, cy: float, rx: float, ry: float | None = None) -> str:
    """Build a closed ellipse path centered at `(cx, cy)` using two 180-degree arcs."""
    ry_val = rx if ry is None else ry
    return (
        f"M{f(cx - rx)} {f(cy)}"
        f"A{f(rx)} {f(ry_val)} 0 1 0 {f(cx + rx)} {f(cy)}"
        f"A{f(rx)} {f(ry_val)} 0 1 0 {f(cx - rx)} {f(cy)}Z"
    )


def arcpts(cx: float, cy: float, rx: float, ry: float, t0: float, t1: float) -> str:
    """Build an open elliptical arc path from angle `t0` to `t1` degrees (0=right, 90=down)."""
    a0 = math.radians(t0)
    a1 = math.radians(t1)
    x0 = cx + rx * math.cos(a0)
    y0 = cy + ry * math.sin(a0)
    x1 = cx + rx * math.cos(a1)
    y1 = cy + ry * math.sin(a1)
    large = 1 if abs(t1 - t0) > 180.0 else 0
    sweep = 1 if t1 > t0 else 0
    return f"M{f(x0)} {f(y0)}A{f(rx)} {f(ry)} 0 {large} {sweep} {f(x1)} {f(y1)}"


ellarc = arcpts


def arcto(rx: float, ry: float, x: float, y: float, large: int = 0, sweep: int = 1) -> str:
    """Return a zero-rotation SVG `A` command segment."""
    return f"A{f(rx)} {f(ry)} 0 {int(large)} {int(sweep)} {f(x)} {f(y)}"


def rrect(x0: float, y0: float, x1: float, y1: float, r: float) -> str:
    """Build a closed rounded-rectangle path."""
    rr = max(0.0, min(float(r), abs(x1 - x0) * 0.5, abs(y1 - y0) * 0.5))
    return (
        f"M{f(x0 + rr)} {f(y0)}"
        f"L{f(x1 - rr)} {f(y0)}"
        f"{arcto(rr, rr, x1, y0 + rr, 0, 1)}"
        f"L{f(x1)} {f(y1 - rr)}"
        f"{arcto(rr, rr, x1 - rr, y1, 0, 1)}"
        f"L{f(x0 + rr)} {f(y1)}"
        f"{arcto(rr, rr, x0, y1 - rr, 0, 1)}"
        f"L{f(x0)} {f(y0 + rr)}"
        f"{arcto(rr, rr, x0 + rr, y0, 0, 1)}Z"
    )


def _sample_svg_arc(
    x0: float, y0: float, rx: float, ry: float, large: int, sweep: int, x1: float, y1: float, n: int
) -> list[tuple[float, float]]:
    if abs(rx) < 1e-9 or abs(ry) < 1e-9 or (math.isclose(x0, x1) and math.isclose(y0, y1)):
        return [(x0, y0), (x1, y1)]
    rx = abs(rx)
    ry = abs(ry)
    dx2 = (x0 - x1) * 0.5
    dy2 = (y0 - y1) * 0.5
    lam = (dx2 * dx2) / (rx * rx) + (dy2 * dy2) / (ry * ry)
    if lam > 1.0:
        s = math.sqrt(lam)
        rx *= s
        ry *= s
    num = max(0.0, rx * rx * ry * ry - rx * rx * dy2 * dy2 - ry * ry * dx2 * dx2)
    den = rx * rx * dy2 * dy2 + ry * ry * dx2 * dx2
    coef = math.sqrt(num / den) if den > 1e-12 else 0.0
    if large == sweep:
        coef = -coef
    cxp = coef * (rx * dy2 / ry)
    cyp = coef * (-ry * dx2 / rx)
    cx = cxp + (x0 + x1) * 0.5
    cy = cyp + (y0 + y1) * 0.5

    def vec_angle(ux: float, uy: float, vx: float, vy: float) -> float:
        dot = ux * vx + uy * vy
        mag = math.hypot(ux, uy) * math.hypot(vx, vy)
        if mag <= 1e-12:
            return 0.0
        ang = math.acos(max(-1.0, min(1.0, dot / mag)))
        return -ang if (ux * vy - uy * vx) < 0.0 else ang

    ux = (dx2 - cxp) / rx
    uy = (dy2 - cyp) / ry
    vx = (-dx2 - cxp) / rx
    vy = (-dy2 - cyp) / ry
    theta1 = vec_angle(1.0, 0.0, ux, uy)
    dtheta = vec_angle(ux, uy, vx, vy)
    if sweep == 0 and dtheta > 0.0:
        dtheta -= 2.0 * math.pi
    elif sweep == 1 and dtheta < 0.0:
        dtheta += 2.0 * math.pi

    out: list[tuple[float, float]] = []
    steps = max(1, int(n))
    for i in range(steps + 1):
        t = theta1 + dtheta * (i / steps)
        out.append((cx + rx * math.cos(t), cy + ry * math.sin(t)))
    return out


def arc_samples(d: str, n: int = 24) -> list[tuple[float, float]]:
    """Sample `n + 1` points along every zero-rotation elliptical `A` segment in path `d`."""
    tokens = _TOKEN_RE.findall(d)
    samples: list[tuple[float, float]] = []
    cx = cy = sx = sy = 0.0
    i = 0
    cmd = ""
    while i < len(tokens):
        tok = tokens[i]
        if tok in "MLCQAZ":
            cmd = tok
            i += 1
            if cmd == "Z":
                cx, cy = sx, sy
            continue
        if cmd == "M":
            cx, cy = float(tokens[i]), float(tokens[i + 1])
            sx, sy = cx, cy
            cmd = "L"
            i += 2
        elif cmd == "L":
            cx, cy = float(tokens[i]), float(tokens[i + 1])
            i += 2
        elif cmd == "Q":
            cx, cy = float(tokens[i + 2]), float(tokens[i + 3])
            i += 4
        elif cmd == "C":
            cx, cy = float(tokens[i + 4]), float(tokens[i + 5])
            i += 6
        elif cmd == "A":
            rx = float(tokens[i])
            ry = float(tokens[i + 1])
            large = int(float(tokens[i + 3]))
            sweep = int(float(tokens[i + 4]))
            nx = float(tokens[i + 5])
            ny = float(tokens[i + 6])
            samples.extend(_sample_svg_arc(cx, cy, rx, ry, large, sweep, nx, ny, n))
            cx, cy = nx, ny
            i += 7
        else:
            i += 1
    return samples


def _path_points(d: str) -> list[tuple[float, float]]:
    tokens = _TOKEN_RE.findall(d)
    out: list[tuple[float, float]] = []
    i = 0
    cmd = ""
    while i < len(tokens):
        tok = tokens[i]
        if tok in "MLCQAZ":
            cmd = tok
            i += 1
            continue
        if cmd in ("M", "L"):
            out.append((float(tokens[i]), float(tokens[i + 1])))
            if cmd == "M":
                cmd = "L"
            i += 2
        elif cmd == "Q":
            out.append((float(tokens[i]), float(tokens[i + 1])))
            out.append((float(tokens[i + 2]), float(tokens[i + 3])))
            i += 4
        elif cmd == "C":
            out.append((float(tokens[i]), float(tokens[i + 1])))
            out.append((float(tokens[i + 2]), float(tokens[i + 3])))
            out.append((float(tokens[i + 4]), float(tokens[i + 5])))
            i += 6
        elif cmd == "A":
            out.append((float(tokens[i + 5]), float(tokens[i + 6])))
            i += 7
        else:
            i += 1
    out.extend(arc_samples(d))
    return out


def _translate_path(d: str, dx: float, dy: float) -> str:
    tokens = _TOKEN_RE.findall(d)
    out: list[str] = []
    i = 0
    cmd = ""
    while i < len(tokens):
        tok = tokens[i]
        if tok in "MLCQAZ":
            cmd = tok
            if cmd == "Z":
                out.append("Z")
            i += 1
            continue
        if cmd == "M":
            out.append(f"M{f(float(tokens[i]) + dx)} {f(float(tokens[i + 1]) + dy)}")
            cmd = "L"
            i += 2
        elif cmd == "L":
            out.append(f"L{f(float(tokens[i]) + dx)} {f(float(tokens[i + 1]) + dy)}")
            i += 2
        elif cmd == "Q":
            out.append(
                f"Q{f(float(tokens[i]) + dx)} {f(float(tokens[i + 1]) + dy)} "
                f"{f(float(tokens[i + 2]) + dx)} {f(float(tokens[i + 3]) + dy)}"
            )
            i += 4
        elif cmd == "C":
            out.append(
                f"C{f(float(tokens[i]) + dx)} {f(float(tokens[i + 1]) + dy)} "
                f"{f(float(tokens[i + 2]) + dx)} {f(float(tokens[i + 3]) + dy)} "
                f"{f(float(tokens[i + 4]) + dx)} {f(float(tokens[i + 5]) + dy)}"
            )
            i += 6
        elif cmd == "A":
            out.append(
                f"A{f(float(tokens[i]))} {f(float(tokens[i + 1]))} {f(float(tokens[i + 2]))} "
                f"{int(float(tokens[i + 3]))} {int(float(tokens[i + 4]))} "
                f"{f(float(tokens[i + 5]) + dx)} {f(float(tokens[i + 6]) + dy)}"
            )
            i += 7
        else:
            i += 1
    return "".join(out)


class Icon:
    """Fluent builder for a 64x64 master SVG icon."""

    def __init__(self, name: str, title: str | None = None) -> None:
        self.name = name
        self.title = name.replace("_", " ").title() if title is None else title
        self.els: list[str] = []
        self.fam = "model"

    def fill(self, d: str, c: str, rule: str | bool | None = None) -> Icon:
        extra = ' fill-rule="evenodd"' if rule else ""
        self.els.append(f'<path d="{d}" fill="{c}"{extra}/>')
        return self

    def stroke(
        self,
        d: str,
        c: str = INK,
        w: float = OW,
        fill: str | None = None,
        rule: str | bool | None = None,
        dash: str | None = None,
    ) -> Icon:
        colour = GUIDE if (dash and c not in _ACTIVE_SOURCES) else c
        fill_attr = fill if fill is not None else "none"
        attrs = [
            f'd="{d}"',
            f'fill="{fill_attr}"',
            f'stroke="{colour}"',
            f'stroke-width="{f(w)}"',
            'stroke-linejoin="round"',
            'stroke-linecap="round"',
        ]
        if dash:
            attrs.append(f'stroke-dasharray="{dash}"')
        if rule:
            attrs.append('fill-rule="evenodd"')
        self.els.append(f"<path {' '.join(attrs)}/>")
        return self

    def dot(self, x: float, y: float, r: float, c: str) -> Icon:
        self.els.append(f'<circle cx="{f(x)}" cy="{f(y)}" r="{f(r)}" fill="{c}"/>')
        return self

    def ring(self, x: float, y: float, r: float, c: str = INK, w: float = OW, fill: str | None = None) -> Icon:
        fill_attr = fill if fill is not None else "none"
        self.els.append(
            f'<circle cx="{f(x)}" cy="{f(y)}" r="{f(r)}" fill="{fill_attr}" stroke="{c}" '
            f'stroke-width="{f(w)}" stroke-linejoin="round" stroke-linecap="round"/>'
        )
        return self

    def clip_begin(self, cid: str, d: str) -> Icon:
        self.els.append(f'<defs><clipPath id="{cid}"><path d="{d}" fill="none"/></clipPath></defs>')
        self.els.append(f'<g clip-path="url(#{cid})">')
        return self

    def clip_end(self) -> Icon:
        self.els.append("</g>")
        return self

    def recenter(self) -> Icon:
        xs: list[float] = []
        ys: list[float] = []
        for el in self.els:
            pad = 0.0
            sw_match = _STROKE_W_RE.search(el)
            if sw_match:
                pad = float(sw_match.group(1)) * 0.5
            d_match = _PATH_D_ATTR_RE.search(el)
            if d_match:
                for x, y in _path_points(d_match.group(1)):
                    xs.extend((x - pad, x + pad))
                    ys.extend((y - pad, y + pad))
            if "<circle" in el:
                cx_m, cy_m, r_m = _CX_RE.search(el), _CY_RE.search(el), _R_RE.search(el)
                if cx_m and cy_m and r_m:
                    cx, cy, r = float(cx_m.group(1)), float(cy_m.group(1)), float(r_m.group(1))
                    span = r + pad
                    xs.extend((cx - span, cx + span))
                    ys.extend((cy - span, cy + span))

        if not xs or not ys:
            return self

        dx = 32.0 - (min(xs) + max(xs)) * 0.5
        dy = 32.0 - (min(ys) + max(ys)) * 0.5
        shifted: list[str] = []
        for el in self.els:
            el = _PATH_D_ATTR_RE.sub(lambda m: f'd="{_translate_path(m.group(1), dx, dy)}"', el)
            el = re.sub(
                r'(<circle\b[^>]*\bcx=")([^"]+)("[^>]*\bcy=")([^"]+)(")',
                lambda m: f'{m.group(1)}{f(float(m.group(2)) + dx)}{m.group(3)}{f(float(m.group(4)) + dy)}{m.group(5)}',
                el,
            )
            shifted.append(el)
        self.els = shifted
        return self

    def write(self, fam: str = "model") -> None:
        self.fam = fam
        dest = _DESIGN / "svg" / fam / f"{self.name}.svg"
        dest.parent.mkdir(parents=True, exist_ok=True)
        lines = [
            '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">',
            f"  <title>{self.title}</title>",
            *(f"  {el}" for el in self.els),
            "</svg>",
            "",
        ]
        dest.write_text("\n".join(lines), encoding="utf-8", newline="\n")


def cylinder(
    ic: Icon,
    X: float,
    Y: float,
    rx: float,
    h: float,
    cols: tuple[str, str, str] = (P1, P2, P3),
    w: float = OW,
    top: bool = True,
    ry: float | None = None,
    sh: float = 0.35,
) -> None:
    """Draw a vertical isometric cylinder with shaded side and optional top cap."""
    ry_val = rx / R3 if ry is None else ry
    body = (
        f"M{f(X - rx)} {f(Y)}"
        f"L{f(X - rx)} {f(Y + h)}"
        f"{arcto(rx, ry_val, X + rx, Y + h, 0, 0)}"
        f"L{f(X + rx)} {f(Y)}"
        f"{arcto(rx, ry_val, X - rx, Y, 0, 1)}Z"
    )
    ic.fill(body, cols[1])

    sx = X + sh * rx
    s_ang = math.acos(max(-1.0, min(1.0, sh)))
    sy_off = ry_val * math.sin(s_ang)
    shade = (
        f"M{f(sx)} {f(Y + sy_off)}"
        f"L{f(sx)} {f(Y + h + sy_off)}"
        f"{arcto(rx, ry_val, X + rx, Y + h, 0, 0)}"
        f"L{f(X + rx)} {f(Y)}"
        f"{arcto(rx, ry_val, sx, Y + sy_off, 0, 1)}Z"
    )
    ic.fill(shade, cols[2])
    ic.stroke(body, INK, w)
    if top:
        ic.stroke(ell(X, Y, rx, ry_val), INK, w, fill=cols[0])


def clip_poly(
    subject: Sequence[tuple[float, float]], clip: Sequence[tuple[float, float]]
) -> list[tuple[float, float]]:
    """Clip polygon `subject` against convex polygon `clip` using Sutherland-Hodgman."""
    if len(subject) < 3 or len(clip) < 3:
        return []
    area2 = 0.0
    m = len(clip)
    for idx in range(m):
        x1, y1 = clip[idx]
        x2, y2 = clip[(idx + 1) % m]
        area2 += x1 * y2 - x2 * y1
    orient = 1.0 if area2 >= 0.0 else -1.0

    def inside(pt: tuple[float, float], a: tuple[float, float], b: tuple[float, float]) -> bool:
        return orient * ((b[0] - a[0]) * (pt[1] - a[1]) - (b[1] - a[1]) * (pt[0] - a[0])) >= -1e-9

    def intersect(
        p1: tuple[float, float], p2: tuple[float, float], a: tuple[float, float], b: tuple[float, float]
    ) -> tuple[float, float]:
        dx1, dy1 = p2[0] - p1[0], p2[1] - p1[1]
        dx2, dy2 = b[0] - a[0], b[1] - a[1]
        den = dx1 * dy2 - dy1 * dx2
        if abs(den) < 1e-12:
            return p2
        t = ((a[0] - p1[0]) * dy2 - (a[1] - p1[1]) * dx2) / den
        return (p1[0] + t * dx1, p1[1] + t * dy1)

    output = list(subject)
    for idx in range(m):
        edge_a = clip[idx]
        edge_b = clip[(idx + 1) % m]
        inp = output
        output = []
        if not inp:
            break
        prev = inp[-1]
        for curr in inp:
            if inside(curr, edge_a, edge_b):
                if not inside(prev, edge_a, edge_b):
                    output.append(intersect(prev, curr, edge_a, edge_b))
                output.append(curr)
            elif inside(prev, edge_a, edge_b):
                output.append(intersect(prev, curr, edge_a, edge_b))
            prev = curr
    return output


class Iso:
    """30-degree isometric projection (x right-down, y left-down, z straight up)."""

    def __init__(self, k: float = 1.0, ox: float = 32.0, oy: float = 32.0) -> None:
        self.k = float(k)
        self.ox = float(ox)
        self.oy = float(oy)

    def p(self, x: float, y: float, z: float = 0.0) -> tuple[float, float]:
        px = self.ox + (x - y) * (R3 * 0.5) * self.k
        py = self.oy + (x + y) * 0.5 * self.k - z * self.k
        return (px, py)

    def fit(self, pts3d: Sequence[tuple[float, float, float]], maxw: float = 56.0, maxh: float = 56.0) -> Iso:
        unit = Iso(1.0, 0.0, 0.0)
        projected = [unit.p(x, y, z) for x, y, z in pts3d]
        xs = [pt[0] for pt in projected]
        ys = [pt[1] for pt in projected]
        span_x = max(xs) - min(xs)
        span_y = max(ys) - min(ys)
        scale_x = maxw / span_x if span_x > 1e-9 else float("inf")
        scale_y = maxh / span_y if span_y > 1e-9 else float("inf")
        k = min(scale_x, scale_y)
        if not math.isfinite(k):
            k = 1.0
        cx = (min(xs) + max(xs)) * 0.5 * k
        cy = (min(ys) + max(ys)) * 0.5 * k
        return Iso(k, 32.0 - cx, 32.0 - cy)

    def poly(self, *ps: tuple[float, float, float]) -> str:
        return poly([self.p(x, y, z) for x, y, z in ps], close=True)

    def ellipse_r(self, r: float) -> tuple[float, float]:
        s = self.k * r * math.sqrt(2.0)
        return (R3 * 0.5 * s, 0.5 * s)

    def box(
        self,
        ic: Icon,
        x0: float,
        y0: float,
        z0: float,
        x1: float,
        y1: float,
        z1: float,
        cols: tuple[str, str, str] = (P1, P2, P3),
        w: float = OW,
        detail: bool = True,
        ink: str = INK,
    ) -> None:
        left_face = self.poly((x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1))
        right_face = self.poly((x1, y0, z0), (x1, y1, z0), (x1, y1, z1), (x1, y0, z1))
        top_face = self.poly((x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1))
        ic.fill(left_face, cols[1])
        ic.fill(right_face, cols[2])
        ic.fill(top_face, cols[0])

        silhouette = self.poly(
            (x0, y0, z1),
            (x1, y0, z1),
            (x1, y0, z0),
            (x1, y1, z0),
            (x0, y1, z0),
            (x0, y1, z1),
        )
        ic.stroke(silhouette, ink, w)
        if detail:
            corner = self.p(x1, y1, z1)
            ic.stroke(pts([self.p(x0, y1, z1), corner, self.p(x1, y0, z1)]), ink, w)
            ic.stroke(pts([corner, self.p(x1, y1, z0)]), ink, w)

    def extrude(
        self,
        ic: Icon,
        rings: Sequence[Sequence[tuple[float, float]]],
        z0: float,
        z1: float,
        cols: tuple[str, str, str] = (P1, P2, P3),
        w: float = OW,
    ) -> None:
        def signed_area(ring: Sequence[tuple[float, float]]) -> float:
            total = 0.0
            n = len(ring)
            for idx in range(n):
                x1, y1 = ring[idx]
                x2, y2 = ring[(idx + 1) % n]
                total += x1 * y2 - x2 * y1
            return 0.5 * total

        walls: list[tuple[float, str, str]] = []
        for r_idx, ring in enumerate(rings):
            n = len(ring)
            if n < 3:
                continue
            ccw = signed_area(ring) > 0.0
            is_hole = r_idx > 0
            flip = -1.0 if is_hole else 1.0
            for idx in range(n):
                ax, ay = ring[idx]
                bx, by = ring[(idx + 1) % n]
                dx, dy = bx - ax, by - ay
                length = math.hypot(dx, dy)
                if length < 1e-9:
                    continue
                # Outward normal for CCW outer ring is (dy, -dx); invert for CW or holes
                nx, ny = (dy / length, -dx / length) if ccw else (-dy / length, dx / length)
                nx *= flip
                ny *= flip
                if nx > 0.5 or ny > 0.5:
                    depth = (ax + bx) * 0.5 + (ay + by) * 0.5
                    wall_col = cols[2] if nx >= ny else cols[1]
                    wall_d = self.poly((ax, ay, z0), (bx, by, z0), (bx, by, z1), (ax, ay, z1))
                    walls.append((depth, wall_d, wall_col))

        walls.sort(key=lambda item: item[0])
        for _, wall_d, wall_col in walls:
            ic.stroke(wall_d, INK, w, fill=wall_col)

        top_parts = [self.poly(*((x, y, z1) for x, y in ring)) for ring in rings if len(ring) >= 3]
        if top_parts:
            ic.stroke("".join(top_parts), INK, w, fill=cols[0], rule=True)
