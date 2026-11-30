# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Shapes of one net that meet at a corner, on a routing conductor, which
DRC's space and width rules, with a euclidean metric on the merged layer,
find or don't: for the crate `connectivity`'s `notch_sites`
(finish/connectivity_tests.rs), and for the PDKs' decks (corner_check_test). Each case is drawn from the layer's least
space ``s`` and least width ``w``, its shapes ``6 w + 4 s`` across, so that
no other rule reads them:

- CORNER: two shapes joined into one polygon through two more, their
  corners half the space apart both ways, 0.71 of it corner to corner,
  with nothing between them: a notch.
- CORNER_COVERED: as CORNER, with the net's metal over the room between
  the corners: none.
- CORNER_IN_LINE: as CORNER, the corners half the space apart along x and
  in line along y: a notch.
- CORNER_FAR: as CORNER, the corners three quarters of the space apart both
  ways, 1.06 of it: none.
- CORNER_TOUCH: as CORNER, the corners touching at a point: a width and a
  space.
- NECK: two shapes overlapping at a corner, by half the width across and a
  quarter of it up, a junction 0.56 of the width: a width.
- NECK_HELD: as NECK, with the net's metal in the notch at one concave
  corner: none.
- NECK_MOVED: as NECK, with the net's metal, the width across, over one
  concave corner by a grid step, which moves that corner a grid step along
  each of the two shapes' edges, where the junction stays narrower than the
  width: a width. A check of pairs of shapes misses it, each pair's own
  junction held by the third shape.
- NECK_WIDE: two shapes overlapping at a corner by the width both ways, a
  junction 1.41 of it: none.
"""

from __future__ import annotations

from collections.abc import Callable

from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech

NET = "a"


def _side(s: int, w: int) -> int:
    return 6 * w + 4 * s


def _step(n: int) -> int:
    """``n`` rounded down to a 5 nm grid step."""
    return n // 5 * 5


def _corner(s: int, w: int, dx: int, dy: int) -> list[Rect]:
    """A at the origin and B up and right of it, their corners ``dx`` and
    ``dy`` apart, joined through C above both and D left of A."""
    side = _side(s, w)
    a = Rect(0, 0, side, side)
    b = Rect(side + dx, side + dy, 2 * side + dx, 2 * side + dy)
    c = Rect(0, 2 * side + dy, 2 * side + dx, 3 * side + dy)
    d = Rect(-side, 0, 0, 3 * side + dy)
    return [a, b, c, d]


def corner(s: int, w: int) -> list[Rect]:
    return _corner(s, w, _step(s // 2), _step(s // 2))


def corner_covered(s: int, w: int) -> list[Rect]:
    side, gap = _side(s, w), _step(s // 2)
    return [*corner(s, w), Rect(side - w, side - w, side + gap + w, side + gap + w)]


def corner_in_line(s: int, w: int) -> list[Rect]:
    return _corner(s, w, _step(s // 2), 0)


def corner_far(s: int, w: int) -> list[Rect]:
    return _corner(s, w, _step(3 * s // 4), _step(3 * s // 4))


def corner_touch(s: int, w: int) -> list[Rect]:
    return _corner(s, w, 0, 0)


def _overlapping(s: int, w: int, across: int, up: int) -> list[Rect]:
    """A at the origin and B up and right of it, overlapping it at its
    corner by ``across`` and ``up``."""
    side = _side(s, w)
    return [
        Rect(0, 0, side, side),
        Rect(side - across, side - up, 2 * side - across, 2 * side - up),
    ]


def neck(s: int, w: int) -> list[Rect]:
    return _overlapping(s, w, _step(w // 2), _step(w // 4))


def neck_held(s: int, w: int) -> list[Rect]:
    side, across, up = _side(s, w), _step(w // 2), _step(w // 4)
    # In the notch above A, left of B, at its concave corner.
    held = Rect(side - across - w, side - up, side - across, side + w)
    return [*neck(s, w), held]


def neck_moved(s: int, w: int) -> list[Rect]:
    side, across = _side(s, w), _step(w // 2)
    # Over the concave corner where B's left edge meets A's top, by 5 nm.
    corner = (side - across, side)
    moved = Rect(corner[0] + 5 - w, corner[1] + 5 - w, corner[0] + 5, corner[1] + 5)
    return [*neck(s, w), moved]


def neck_wide(s: int, w: int) -> list[Rect]:
    return _overlapping(s, w, w, w)


# Each case, and the rules, by kind, that DRC finds it under on its layer.
CASES: dict[str, tuple[Callable[[int, int], list[Rect]], frozenset[str]]] = {
    "corner": (corner, frozenset({"space"})),
    "corner_covered": (corner_covered, frozenset()),
    "corner_in_line": (corner_in_line, frozenset({"space"})),
    "corner_far": (corner_far, frozenset()),
    "corner_touch": (corner_touch, frozenset({"width", "space"})),
    "neck": (neck, frozenset({"width"})),
    "neck_held": (neck_held, frozenset()),
    "neck_moved": (neck_moved, frozenset({"width"})),
    "neck_wide": (neck_wide, frozenset()),
}


def shapes(tech: Tech, name: str, layer: str, x: int = 0) -> list[Shape]:
    """Case ``name``'s shapes on ``layer``, of net ``NET``, moved ``x``
    along x."""
    draw, _ = CASES[name]
    return [
        Shape(layer, r.moved(x, 0), NET)
        for r in draw(tech.space(layer), tech.width(layer))
    ]
