# SPDX-License-Identifier: MIT OR Apache-2.0
"""Canonical isometric base shapes (grey cube, grey slab) and action arrow helpers."""

from __future__ import annotations

import math
from lib import A3, AW, GAP, Icon, Iso, P1, P2, P3, poly, pts

GREY: tuple[str, str, str] = (P1, P2, P3)
CUBE_MIN: int = -12
CUBE_MAX: int = 12
CUBE_HEIGHT: int = 24


def cube_projection(size: float = 54) -> Iso:
    """Return the canonical isometric projection fitting the `[-12, 12]^2 x [0, 24]` cube."""
    corners = [
        (x, y, z)
        for x in (CUBE_MIN, CUBE_MAX)
        for y in (CUBE_MIN, CUBE_MAX)
        for z in (0, CUBE_HEIGHT)
    ]
    return Iso().fit(corners, maxw=size, maxh=size)


def grey_cube(icon: Icon, size: float = 54) -> Iso:
    """Draw the canonical grey cube onto `icon` and return its projection."""
    proj = cube_projection(size)
    proj.box(icon, CUBE_MIN, CUBE_MIN, 0, CUBE_MAX, CUBE_MAX, CUBE_HEIGHT, cols=GREY)
    return proj


def grey_slab(icon: Icon, size: float = 52) -> Iso:
    """Draw the canonical flat grey slab `[-15, 15]^2 x [0, 4]` onto `icon` and return its projection."""
    corners = [(x, y, z) for x in (-15, 15) for y in (-15, 15) for z in (0, 4)]
    proj = Iso().fit(corners, maxw=size, maxh=size)
    proj.box(icon, -15, -15, 0, 15, 15, 4, cols=GREY)
    return proj


def arrow(
    icon: Icon,
    start: tuple[float, float],
    tip: tuple[float, float],
    colour: str = A3,
    length: float = 9,
    width: float = 9,
    gap: float = 0,
) -> None:
    """Draw a straight action arrow from `start` to `tip`, with optional knockout halo."""
    dx = tip[0] - start[0]
    dy = tip[1] - start[1]
    dist = math.hypot(dx, dy)
    if dist <= length:
        raise ValueError(f"arrow distance ({dist:.2f}) must exceed head length ({length})")

    ux, uy = dx / dist, dy / dist
    px, py = -uy, ux

    base_x = tip[0] - ux * length
    base_y = tip[1] - uy * length
    shaft_end = (base_x + ux, base_y + uy)
    half_w = width * 0.5
    head_pts = [
        tip,
        (base_x + px * half_w, base_y + py * half_w),
        (base_x - px * half_w, base_y - py * half_w),
    ]
    shaft_d = pts([start, shaft_end])
    head_d = poly(head_pts, close=True)

    if gap:
        icon.stroke(shaft_d, GAP, AW + 2.0 * gap)
        icon.stroke(head_d, GAP, 2.0 * gap, fill=GAP)

    icon.stroke(shaft_d, colour, AW)
    icon.fill(head_d, colour)


def as_svg(icon: Icon) -> str:
    """Serialize `icon` to a compact single-line 64x64 SVG string."""
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><title>{icon.title}</title>{"".join(icon.els)}</svg>'


def examples() -> dict[str, str]:
    """Return canonical base SVG examples for the review style guide."""
    cube = Icon("grey_cube", "Canonical grey cube")
    grey_cube(cube)
    slab = Icon("grey_slab", "Canonical grey slab")
    grey_slab(slab)
    return {"Grey cube": as_svg(cube), "Grey slab": as_svg(slab)}
