"""Each Rust copy of a Python value type's method, held to the Python that
it copies (decisions/layout_library.md, "A value type's data may be in
both languages, ..."): every one that an extension's `mirrored!` lists,
core_extension.rs's and placement_extension.rs's, against Python's, exhaustively where the answer depends on how the
coordinates are ordered, and at the ends of 64 bits and at random large
values where it is arithmetic; and every method of a Rust type marked as a
copy of a Python value type's data, in any of the repository's Rust that
the extensions build from, listed there by its crate's and module's
path.

ParityTest's named methods select a method, family and half-open range of
outer rectangles, e.g. --test_arg=ParityTest.test_geometry__Rect__union__large_0016_0032.
The structural tests run once across the shards, apart from these units.
"""

from __future__ import annotations

import functools
import itertools
import math
import os
import random
import re
import tempfile
import unittest
from collections import Counter
from collections.abc import Callable, Iterator
from fractions import Fraction
from pathlib import Path
from typing import Any, NamedTuple, cast

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.abutment import reach
from ledare.layout.cell import Edge, Shape
from ledare.layout.connectivity import Cornered, facing_gap
from ledare.layout.devices import mos, passives
from ledare.layout.devices.mos import Dimensions, Group
from ledare.layout.geometry import Rect, Transform
from ledare.layout.relaxed_rules import _shape_key
from ledare.layout.rows import _placement
from ledare.layout.rows.declarations import Taps, Transistors
from ledare.layout.rows.facing import Facing
from ledare.layout.rows.native import (
    CapacitorUnits,
    Instances,
    MosRow,
    NativeContact,
    NativeRing,
    Resistors,
    TapDistance,
)
from ledare.layout.rows.placed import AtLeast, Gap
from ledare.layout.spacing import Obstacle
from ledare.layout.statements import (
    Alike,
    AllowUnrelatedConductors,
    Cleared,
    CutChoices,
    LeastEnclosures,
    LeastEndCaps,
    LeastSpaces,
    LeastWidths,
    NoEndPads,
    NoMatchedEnclosures,
    NoNotchFill,
    Ordered,
    SameMetal,
    Shielded,
    Sided,
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
    spaced,
    widened,
)
from ledare.layout.taps.taps import Furthest
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from tools.python import sharded_unittest

# The methods of the marked types that make a value of its data alone,
# without logic of Python's: no copy, and so no test.
DATA = {
    "geometry::Rect::new",
    "devices::Shape::new",
    "devices::passives::Terminal::new",
    "rows::checking::Problem::new",
}

# The traits that a type derives whose methods are logic of Python's, and
# the method of each: a dataclass's order. Equality and hashing of the
# data are the data's.
DERIVED = {"PartialOrd": "partial_cmp", "Ord": "cmp"}

# The mark of a Rust type that copies a Python value type's data, a doc
# line among its attributes where it is defined: "Mirrored: `<the Python
# type>`."
MARK = re.compile(r"///\s*Mirrored: `([\w.]+)`\.")

# An item with its attributes and doc lines, which may stand between
# them in any order: its kind and its name.
ITEM = re.compile(
    r"((?:[ \t]*(?:#\[[^\]]*\]|//[^\n]*)\s*\n)*)"
    r"[ \t]*(?:pub(?:\([^)]*\))?\s+)?(struct|enum)\s+(\w+)"
)

_LOW, _HIGH = -(2**63), 2**63 - 1


def _rects(coordinates: list[int]) -> list[Rect]:
    """Every rectangle with corners among `coordinates`."""
    spans = list(itertools.combinations(sorted(set(coordinates)), 2))
    return [Rect(x0, y0, x1, y1) for (x0, x1) in spans for (y0, y1) in spans]


# Every rectangle in 0..3: each order of two rectangles' edges, ties too.
SMALL = _rects([0, 1, 2, 3])
# Edges at the ends of 64 bits and of a float's 53.
EDGES = [_LOW, _LOW + 1, -(2**53) - 1, -1, 0, 1, 2**53 + 1, _HIGH - 1, _HIGH]
LARGE = _rects(EDGES)


def _random(count: int) -> list[Rect]:
    rng = random.Random(6)
    found = []
    for _ in range(count):
        x0, y0 = rng.randrange(_LOW, _HIGH), rng.randrange(_LOW, _HIGH)
        x1, y1 = rng.randrange(x0 + 1, _HIGH + 1), rng.randrange(y0 + 1, _HIGH + 1)
        found.append(Rect(x0, y0, x1, y1))
    return found


RANDOM = _random(300)

# Named families retain the original generator order. A unit slices only the
# outer rectangles, before constructing any pair or derived case.
FAMILIES = {"small": SMALL, "large": LARGE, "random": RANDOM[:60]}

# Comparison-only methods need every edge order, plus conversion sentinels,
# rather than every LARGE pair. Each four-coordinate corpus repeats all SMALL
# patterns: ties, containment, separation and both axes, at adjacent endpoints
# around float precision, signed conversion and the full i64 subtraction span.
# See mirrored_comparison_test.py and the layout-library comparison decision.
COMPARISON_COORDINATES = {
    "negative_i64": [_LOW, _LOW + 1, _LOW + 2, _LOW + 3],
    "negative_float": [-(2**53) - 2, -(2**53) - 1, -(2**53), -(2**53) + 1],
    "positive_float": [2**53 - 1, 2**53, 2**53 + 1, 2**53 + 2],
    "positive_i64": [_HIGH - 3, _HIGH - 2, _HIGH - 1, _HIGH],
    "signed": [-2, -1, 0, 1],
    "wide": [_LOW, _LOW + 1, _HIGH - 1, _HIGH],
}
COMPARISON_FAMILIES = {
    "small": SMALL,
    **{name: _rects(coords) for name, coords in COMPARISON_COORDINATES.items()},
}
TOUCHING_FAMILIES = {**COMPARISON_FAMILIES, "random": RANDOM[:60]}


def _comparison_pairs(
    family: str | None = None, start: int = 0, stop: int | None = None
) -> Iterator[tuple[Rect, Rect]]:
    for name, rects in COMPARISON_FAMILIES.items():
        if family is None or family == name:
            yield from itertools.product(rects[start:stop], rects)


def _touching_pairs(
    family: str | None = None, start: int = 0, stop: int | None = None
) -> Iterator[tuple[Rect, Rect]]:
    # touches subtracts in i128; retain its original random arithmetic cases.
    for name, rects in TOUCHING_FAMILIES.items():
        if family is None or family == name:
            yield from itertools.product(rects[start:stop], rects)


def _families(family: str | None) -> Iterator[tuple[str, list[Rect]]]:
    if family is None:
        yield from FAMILIES.items()
    else:
        yield family, FAMILIES[family]


def _pairs(
    family: str | None = None, start: int = 0, stop: int | None = None
) -> Iterator[tuple[Rect, Rect]]:
    for _, rects in _families(family):
        yield from itertools.product(rects[start:stop], rects)


def _ones() -> Iterator[tuple[Rect]]:
    for rect in (*SMALL, *LARGE, *RANDOM):
        yield (rect,)
    # Lengths in nm that a float of um holds or rounds, both ways.
    rng = random.Random(7)
    for _ in range(2000):
        x0 = rng.randrange(_LOW, _HIGH - 1)
        yield (Rect(x0, -x0 // 2 - 1, x0 + 1, -x0 // 2),)


def _facing_gaps(
    family: str | None = None, start: int = 0, stop: int | None = None
) -> Iterator[tuple[Rect, Rect, int]]:
    """Two rectangles and a space: each order of two small ones' edges
    with each space about their gaps, and large and random ones with
    spaces at the ends of 64 bits and between."""
    for name, rects in _families(family):
        spaces = range(-1, 5) if name == "small" else (_LOW, 0, 1, 2**53 + 2, _HIGH)
        for a, b in itertools.product(rects[start:stop], rects):
            for space in spaces:
                yield a, b, space


def _reaches() -> Iterator[tuple[Rect, Edge]]:
    sides: tuple[Edge, ...] = ("top", "bottom", "left", "right")
    for rect in (*SMALL, *LARGE, *RANDOM):
        for side in sides:
            yield rect, side


def _facing_gap(a: Rect, b: Rect, space: int, found: Any) -> None:
    """None where they don't face under the space; a panic where the extent
    across passes 64 bits."""
    expected = facing_gap(a, b, space)
    if expected is None:
        _equal(found, None)
    elif not _fits(expected.across):
        _panicked(found)
    else:
        _equal(found, (expected.gap, _corners(expected.strip), expected.across))


def _sides() -> Iterator[tuple[int, int, int, int]]:
    """Four ints, of a rectangle or of none: each order of four in -1..2,
    ties too, and at the ends of 64 bits."""
    for values in (list(range(-1, 3)), EDGES[::2]):
        for a, b, c, d in itertools.product(values, repeat=4):
            yield a, b, c, d


def _empties() -> Iterator[tuple[int, int, int, int]]:
    """The sides of rectangles that Python's `Rect` refuses."""
    for x0, y0, x1, y1 in _sides():
        if not (x0 < x1 and y0 < y1):
            yield x0, y0, x1, y1


def _moves() -> Iterator[tuple[Rect, int, int]]:
    for rect in SMALL:
        for dx, dy in itertools.product(range(-3, 4), repeat=2):
            yield rect, dx, dy
    for rect in LARGE[::7]:
        for dx, dy in itertools.product((_LOW, -1, 0, 1, _HIGH), repeat=2):
            yield rect, dx, dy


# A placement's eight ways: each turn, unmirrored and mirrored.
_ORIENTATIONS = [
    (rotation, mirror) for rotation in (0, 90, 180, 270) for mirror in (False, True)
]


def _transforms() -> Iterator[tuple[Transform, Rect]]:
    """A transform and a rectangle: every small rectangle in each of the
    eight ways, moved a little; and large ones, moved to the ends of 64
    bits, where an answer passes them or stays within them."""
    for (rotation, mirror), rect in itertools.product(_ORIENTATIONS, SMALL):
        for x, y in ((0, 0), (3, -2), (-5, 7)):
            yield Transform(x, y, rotation, mirror), rect
    for (rotation, mirror), rect in itertools.product(_ORIENTATIONS, LARGE[::9]):
        for x, y in ((0, 0), (_LOW, _HIGH), (1, -1), (_HIGH, _LOW)):
            yield Transform(x, y, rotation, mirror), rect


def _transform_moves() -> Iterator[tuple[Transform, int, int]]:
    for rotation, mirror in _ORIENTATIONS:
        for x, y in ((0, 0), (_HIGH, _LOW), (5, -3)):
            for dx, dy in itertools.product((_LOW, -1, 0, 1, _HIGH), repeat=2):
                yield Transform(x, y, rotation, mirror), dx, dy


def _transformed(transform: Transform, rect: Rect, found: Any) -> None:
    corners = _corners(transform.rect(rect))
    if _fits(*corners):
        _equal(found, corners)
    else:
        _panicked(found)


def _transform_moved(transform: Transform, dx: int, dy: int, found: Any) -> None:
    x, y = transform.x + dx, transform.y + dy
    if _fits(x, y):
        moved = Transform(x, y, transform.rotation, transform.mirror)
        _equal(found, (moved.x, moved.y, moved.rotation, moved.mirror))
    else:
        _panicked(found)


def _boundings() -> Iterator[tuple[list[Rect]]]:
    yield ([],)
    for count in (1, 2, 3):
        for rects in itertools.islice(itertools.combinations(SMALL, count), 2000):
            yield (list(rects),)
    yield (LARGE[:20],)


def _obstacles(
    family: str | None = None, start: int = 0, stop: int | None = None
) -> Iterator[tuple[Obstacle, Rect, int]]:
    for name, rects in _families(family):
        if name == "small":
            for rect, other in itertools.product(rects[start:stop], rects):
                for space, plate in itertools.product(range(3), (False, True)):
                    obstacle = Obstacle(Shape("m1", rect), space, not plate, plate)
                    for least in range(3):
                        yield obstacle, other, least
        elif name == "large":
            for rect, other in itertools.product(rects[start:stop], rects):
                for space in (0, 2**31, _HIGH):
                    yield Obstacle(Shape("m1", rect), space, True), other, space


def _shapes() -> Iterator[tuple[Shape, Shape]]:
    shapes = [
        Shape(layer, rect, net, relaxed_strip=strip)
        for layer in ("m1", "m2", "µ")
        for rect in SMALL[::5]
        for net in ("", "a", "b")
        for strip in (False, True)
    ]
    yield from itertools.product(shapes, shapes)


def _lengths() -> Iterator[tuple[int]]:
    for nm in (0, 1, 250, 2**63 - 1, -1, -250, -(2**63), 7, -7, 1000, -1000):
        yield (nm,)


def _gaps() -> Iterator[tuple[Gap]]:
    for nm in (0, 1, 5, 250, 1000, 2**62, 2**63 - 1, -1, -250, -(2**63)):
        yield (nm,)
        if nm >= 0:
            yield (AtLeast(nm),)


def _tap_fields(t: TapDistance) -> tuple[Any, ...]:
    far = t.furthest
    return (far.distance, far.x, far.y, far.tolerance, t.limit, list(t.taps))


def _ring_fields(r: NativeRing) -> tuple[Any, ...]:
    return (
        (_corners(r.columns[0]), _corners(r.columns[1])),
        [(s.layer, _corners(s.rect), s.net) for s in r.shapes],
    )


def _native_contacts() -> Iterator[tuple[NativeContact]]:
    shape = Shape("m1", Rect(0, 0, 1, 1))
    for name in (
        "a",
        "pair.vss.sd.0",
        "µ",
        "",
        "row.rail",
        "native.x",
        "a.b.c",
        " ",
        "M1.d.sd.12",
        "loads.R1.a",
        "x" * 300,
    ):
        yield (NativeContact(name, shape, Rect(0, 0, 1, 1), "sd", None),)


def _tap_distances() -> Iterator[tuple[TapDistance]]:
    for distance, x, y, tolerance in (
        (0.0, 0.0, 0.0, 5.0),
        (3000.125, 1.5, -2.25, 5.0),
        (1e10, 1e15, -1e15, 0.0),
        (0.3, 0.1, 0.2, 0.125),
        (12345.678901, -6789.123456, 98765.4321, 5.0),
        (float("inf"), 0.0, 0.0, 5.0),
    ):
        for taps in (("t",), ("below", "above")):
            for limit in (0, 6000, 15000, 123456, 20001):
                found = Furthest(distance, x, y, tolerance)
                yield (TapDistance(found, limit, taps),)


def _moved_distances() -> Iterator[tuple[TapDistance, int, int]]:
    for (found,), (dx, dy) in itertools.product(
        _tap_distances(), ((0, 0), (5, -7), (2**53 + 1, -(2**53) - 1), (-1000, 3))
    ):
        yield found, dx, dy


def _rings() -> Iterator[tuple[NativeRing, int, int]]:
    for left, right in itertools.islice(itertools.product(SMALL, SMALL), 0, None, 7):
        shapes = (Shape("m1", left, "vss"), Shape("tap", right, "vss"))
        ring = NativeRing(
            "r", "vss", "ptap", ("top", "bottom"), ("a",), (left, right), shapes
        )
        for dx, dy in ((0, 0), (3, -2), (-5, 7)):
            yield ring, dx, dy


def _facings(
    family: str | None = None, start: int = 0, stop: int | None = None
) -> Iterator[tuple[Facing]]:
    edges = (("", 0), ("", 0))
    for (a, b), space in itertools.product(_pairs(family, start, stop), (0, 1, 2)):
        yield (Facing(a, b, space, edges, edges),)


def _groups() -> Iterator[tuple[Group, int]]:
    for fingers, flipped in itertools.product(range(5), (False, True)):
        mosfet = circuit_pb2.Mosfet(d="d", g="g", s="s", b="b")
        group = Group("M1", mosfet, fingers, flipped)
        for index in range(-fingers - 3, fingers + 3):
            yield group, index


def _each_group() -> Iterator[tuple[Group]]:
    for group, index in _groups():
        if index == 0:
            yield (group,)
    # Enough cases, each group twice.
    for group, index in _groups():
        if index == 1:
            yield (group,)


def _turned() -> Iterator[tuple[Group]]:
    """Groups of every field's values that a copy of the whole group
    keeps: fingers, turning, dummy and matched, of MOSFETs of either
    polarity."""
    for polarity in (circuit_pb2.NMOS, circuit_pb2.PMOS):
        mosfet = circuit_pb2.Mosfet(
            d="d",
            g="g",
            s="s",
            b="b",
            cell="nfet",
            device_class="core",
            polarity=polarity,
            finger_width_nm=1000,
            length_nm=150,
        )
        flags = (False, True)
        for fingers in range(3):
            for flipped, dummy, matched in itertools.product(flags, flags, flags):
                yield (Group("M1", mosfet, fingers, flipped, dummy, matched),)


def _group_fields(g: Group) -> tuple[Any, ...]:
    """A group's fields as the copies give them."""
    m = g.mosfet
    return (
        g.device,
        (m.d, m.g, m.s, m.b),
        (m.cell, m.device_class, m.polarity, g.width, g.length),
        (g.fingers, g.flipped, g.dummy, g.matched),
    )


def _strap_widths() -> Iterator[tuple[Dimensions, str]]:
    """Each PDK's rows' pitches, and every conductor of it, with and
    without a strap, and a layer that it hasn't, whose KeyError's words
    the copy gives."""
    for name in ("gf180mcuD", "sky130A"):
        tech = Tech(pdk_lib.load(name))
        dimensions = mos.dimensions(tech, 500)
        for layer in (*tech.conductors, "poly", "nowhere"):
            yield dimensions, layer


def _built() -> Iterator[tuple[mos.Row]]:
    """Rows of every order of their diffusion's and their butted taps'
    edges, of none, one or two taps, and at the ends of 64 bits."""
    for active in SMALL:
        for count in range(3):
            for butts in itertools.islice(
                itertools.combinations(SMALL[::4], count), 40
            ):
                yield (mos.Row([], [], 0, 1, active, "nmos", butts=list(butts)),)
    for active, butt in itertools.product(LARGE[::5], LARGE[::7]):
        yield (mos.Row([], [], 0, 1, active, "pmos", butts=[butt]),)


def _drawings() -> Iterator[tuple[passives.Drawing]]:
    """Drawings of the rectangles that `_boundings` bounds, none among
    them."""
    for (rects,) in _boundings():
        yield (passives.Drawing([Shape("m1", r) for r in rects], [], False, 0),)


def _planned() -> Iterator[tuple[MosRow]]:
    """Planned rows of no group, one and two, of bulks of every name."""
    for count in range(3):
        for nets in itertools.product(("vss", "vdd", "µ", ""), repeat=count):
            groups = [
                Group(f"M{k}", circuit_pb2.Mosfet(d="d", g="g", s="s", b=b), 1)
                for k, b in enumerate(nets)
            ]
            yield (MosRow(None, groups, False),)


def _bulk(row: MosRow, found: Any) -> None:
    """The bulk, None where Python raises its IndexError."""
    try:
        expected: str | None = row.bulk
    except IndexError:
        expected = None
    _equal(found, expected)


# Devices' names, of a row's string or not, as the rows name them.
_NAMES = ["M1", "M2", "µ", "a b", "", "M'1"]


def _transistors() -> Iterator[tuple[Transistors]]:
    for count in range(4):
        for left in itertools.product(_NAMES[:4], repeat=count):
            for right in (None, (), left[::-1], ("M9",)):
                yield (Transistors(left, right, sd="up", source=None),)


def _resistors() -> Iterator[tuple[Resistors]]:
    for count in range(1, 4):
        for left in itertools.permutations(_NAMES, count):
            yield (Resistors(left, None, "r"),)
            right = tuple(f"{name}'" for name in left)
            yield (Resistors(left, right, "r", flipped=left[:1]),)


def _capacitor_units() -> Iterator[tuple[CapacitorUnits]]:
    for count in range(1, 4):
        for places in itertools.product([*_NAMES[:4], "-"], repeat=count):
            if all(p == "-" for p in places):
                continue
            yield (CapacitorUnits(places, "u", "down"),)


def _instances() -> Iterator[tuple[Instances]]:
    for count in range(1, 4):
        for left in itertools.permutations(_NAMES, count):
            yield (Instances(left, None, "r"),)
            right = tuple(f"{name}'" for name in left)
            yield (Instances(left, right, "r", mirrored=left[:1]),)
            yield (Instances(left, None, "r", turned=((left[-1], 90),)),)


def _nets() -> Iterator[tuple[str]]:
    for net in (*_NAMES, "vss", "vdd", 'v"dd', "\x85", "名", "a\\b"):
        yield (net,)


def _taps_fields(net: str, found: Any) -> None:
    taps = Taps(net, source=None)
    _equal(
        found,
        (
            taps.name,
            taps.net,
            repr(taps.rail_width),
            repr(taps.contact_rows),
            repr(taps.width),
            taps.ring,
            taps.around,
            taps.source,
        ),
    )


def _cornereds() -> Iterator[tuple[Cornered, Cornered]]:
    """Pairs of meetings of either kind, at points whose distances tie as
    floats where their squares don't, at one point and at the ends of 64
    bits: every order of their fields."""
    far = 1 << 26
    points = [
        ((0, 0), (0, 0)),
        ((0, 0), (3, 4)),
        ((3, 4), (6, 8)),
        ((0, 0), (far, 0)),
        ((0, 0), (far, 1)),
        ((-1, 0), (far, 0)),
        ((_LOW, 0), (_HIGH, 0)),
    ]
    meetings = [
        Cornered(kind, math.sqrt((ax - bx) ** 2 + (ay - by) ** 2), (ax, ay), (bx, by))
        for kind in ("space", "width")
        for (ax, ay), (bx, by) in points
    ]
    yield from itertools.product(meetings, meetings)


# Names as a block may write them: plain, quoted, spaced, of other scripts,
# with a backslash.
_WORDS = ["a", "vss", "M1", 'x"y', "it's", "a b", "µ", "\\n", "名", "q\\"]


def _typed(kind: type) -> Iterator[tuple[Stated]]:
    """Statements of `kind` that their checks pass, of every field's
    form: one name or more, each sort of word, and the optional fields
    given and not."""
    w, pairs = _WORDS, list(itertools.combinations(_WORDS, 2))
    made: list[Stated]
    if kind is Shielded:
        made = [Shielded(a, b) for a, b in pairs]
    elif kind is Cleared:
        made = [Cleared(tuple(w[: k + 1])) for k in range(len(w))]
        made.append(Cleared(tuple(reversed(w))))
    elif kind is Alike:
        made = [Alike(((a, b), (b, a)), why) for (a, b), why in zip(pairs, w * 5)]
    elif kind is Spaced:
        made = [spaced(a, (b, "z"), k + 2) for k, (a, b) in enumerate(pairs)]
    elif kind is Widened:
        made = [
            widened((a, b), 100 * k + 1, ("m3",) * (k % 2))
            for k, (a, b) in enumerate(pairs)
        ]
    elif kind is SameMetal:
        made = [
            SameMetal((a, b), ("none", "equal")[k % 2])
            for k, (a, b) in enumerate(pairs)
        ]
    elif kind is SingleCuts:
        made = [SingleCuts((a,), b, (b,) * (k % 2)) for k, (a, b) in enumerate(pairs)]
    elif kind is TwoCuts:
        made = [TwoCuts((a, b), "xy"[k % 2]) for k, (a, b) in enumerate(pairs)]
    elif kind is CutChoices:
        made = [CutChoices(m) for m in ("auto", "heuristic") for _ in range(6)]
    elif kind is NoMatchedEnclosures:
        made = [
            NoMatchedEnclosures((a,) * (k % 2), b) for k, (a, b) in enumerate(pairs)
        ]
    elif kind is AllowUnrelatedConductors:
        made = [AllowUnrelatedConductors((a, b), b) for a, b in pairs]
    elif kind is Ordered:
        relations = ("left of", "right of", "below", "above")
        made = [
            Ordered(a, b, relations[k % 4], ("m2",) * (k % 3))
            for k, (a, b) in enumerate(pairs)
        ]
    elif kind is Sided:
        relations = ("left of", "right of", "below", "above")
        made = [
            Sided(a, b, relations[k % 4], w[k % len(w)], (None, 0, 3)[k % 3])
            for k, (a, b) in enumerate(pairs)
        ]
    else:
        relaxations = (
            LeastWidths,
            NoEndPads,
            NoNotchFill,
            LeastEndCaps,
            LeastEnclosures,
            LeastSpaces,
        )
        made = [
            relaxation((a,) * (k % 2), ("m2", "m3")[: k % 3], b)
            for relaxation in relaxations
            for k, (a, b) in enumerate(pairs[:8])
        ]
    for statement in made:
        yield (statement,)


def _as_written() -> Iterator[tuple[Any]]:
    """Statements of every kind, typed and of values that their kinds
    can't hold: floats, bools, None, ints past 64 bits, strs and lists
    where tuples are, words outside their sets, gaps of other arities."""
    for kind in (
        Shielded,
        Cleared,
        Alike,
        Spaced,
        Widened,
        SameMetal,
        Ordered,
        Sided,
    ):
        yield from itertools.islice(_typed(kind), 3)
    for value in (2.5, True, False, None, 2**63, -(2**63) - 1, 0, "2", (2,)):
        yield (Spaced(("a",), ("b",), cast(int, value)),)
        yield (Widened(("a",), cast(int, value)),)
    for nets in ("ab", ["a", "b"], (), (1, "a"), ("",), 5, None):
        yield (Spaced(cast(Any, nets), ("z",), 2),)
        yield (Widened(cast(Any, nets), 600, ("m2",)),)
        yield (Cleared(cast(Any, nets)),)
        yield (SingleCuts(cast(Any, nets), "why", cast(Any, nets)),)
    for word in ("some", "", None, 3, "None"):
        yield (SameMetal(("M1", "M2"), cast(str, word)),)
        yield (TwoCuts(("v",), cast(str, word)),)
        yield (CutChoices(cast(str, word)),)
        yield (Ordered("a", "b", cast(str, word), cast(Any, (word,))),)
        yield (Sided("a", "b", cast(str, word), cast(str, word)),)
    for value in (2.5, True, -1, 2**63, "2", (1,), 0):
        yield (Sided("a", "b", "left of", "m2", cast(Any, value)),)
        yield (Shielded(cast(str, word), "vss"),)
    for gap in (("a",), ("a", 1), "ab", ["a", "b"], ("a", "b", "c")):
        yield (Alike(cast(Any, (gap, ("c", "d"))), "why"),)
        yield (LeastSpaces(cast(Any, gap), cast(Any, gap), cast(str, gap)),)


def _texts(statement: Any, found: Any) -> None:
    """The statement's text, or the words of the TypeError that Python
    raises writing it."""
    try:
        expected: tuple[str | None, str | None] = (str(statement), None)
    except TypeError as error:
        expected = (None, str(error))
    _equal(tuple(found), expected)


def _spacings() -> Iterator[tuple[list[str], list[str], int]]:
    for a, b in itertools.product(itertools.combinations(_WORDS[:5], 2), repeat=2):
        yield list(a), list(b), 2
    yield ["b", "a", "b"], ["a"], 3
    yield ["z"], ["a", "a"], 2**63 - 1


def _spaced_sides(a: list[str], b: list[str], times: int, found: Any) -> None:
    s = spaced(a, b, times)
    _equal(tuple(found), (list(s.a), list(s.b), s.times))


def _widths() -> Iterator[tuple[list[str], int, list[str]]]:
    for k, nets in enumerate(itertools.combinations(_WORDS, 3)):
        layers = [["m3", "m2", "m3"], [], ["m4"]][k % 3]
        yield list(nets), 100 * k + 1, layers


def _widened_sides(nets: list[str], nm: int, layers: list[str], found: Any) -> None:
    w = widened(nets, nm, layers)
    _equal(tuple(found), (list(w.nets), w.nm, list(w.layers)))


def _covers() -> Iterator[tuple[LeastSpaces, str, str, str]]:
    for nets, layers in itertools.product(((), ("a",), ("a", "b")), ((), ("m2",))):
        statement = LeastSpaces(nets, layers, "why")
        for a, b, layer in itertools.product(("a", "b", "c"), ("b", "c"), ("m2", "m3")):
            yield statement, a, b, layer


def _sign(a: Any, b: Any) -> int:
    return (a > b) - (a < b)


def _corners(rect: Rect) -> tuple[int, int, int, int]:
    return rect.x0, rect.y0, rect.x1, rect.y1


def _fits(*values: int) -> bool:
    return all(_LOW <= value <= _HIGH for value in values)


def _answer(compute: Callable[[], Any]) -> tuple[Any, str | None]:
    """Python's answer, as the Rust gives its own (`Answer`): the value
    and no words, or none and the words of its ValueError or IndexError,
    or its KeyError's key."""
    try:
        return compute(), None
    except KeyError as error:
        # Its key, which the extension raises it of (str writes its repr).
        return None, error.args[0]
    except (ValueError, IndexError) as error:
        return None, str(error)


def _equal(found: Any, expected: Any) -> None:
    assert found == expected, (found, expected)


def _panicked(found: Any) -> None:
    """The Rust's answer where Python's int passes 64 bits: a panic."""
    assert isinstance(found, BaseException), found


def _int(found: Any, expected: int) -> None:
    """A copy that panics where Python's int passes 64 bits."""
    _equal(found, expected) if _fits(expected) else _panicked(found)


def _checked_int(found: Any, expected: int) -> None:
    """A copy that is None where Python's int passes 64 bits."""
    _equal(found, expected if _fits(expected) else None)


def _squared(rect: Rect, other: Rect, found: Any) -> None:
    exact = rect.squared_distance(other)
    if found is None:
        assert exact >= 2**128, (rect, other, exact)
    else:
        _equal(found, exact)


def _distance(rect: Rect, other: Rect, found: Any) -> None:
    """None where the square passes 2^128, as `squared_distance`."""
    if rect.squared_distance(other) >= 2**128:
        _equal(found, None)
    else:
        _equal(found, rect.distance(other))


def _diagonal(rect: Rect, found: Any) -> None:
    """The diagonal as taps.py computed it before its port; a panic where
    the width or the height passes 64 bits, as `width`'s."""
    if _fits(rect.width, rect.height):
        _equal(found, math.sqrt(rect.width * rect.width + rect.height * rect.height))
    else:
        _panicked(found)


def _holds_middle(rect: Rect, other: Rect, found: Any) -> None:
    """Whether `rect` holds `other`'s middle, exactly; taps.py compared
    the float middle, the same wherever the float holds it."""
    x, y = Fraction(other.x0 + other.x1, 2), Fraction(other.y0 + other.y1, 2)
    _equal(found, rect.x0 <= x <= rect.x1 and rect.y0 <= y <= rect.y1)
    if all(abs(v) <= 2**52 for v in (*_corners(rect), *_corners(other))):
        fx, fy = (other.x0 + other.x1) / 2, (other.y0 + other.y1) / 2
        _equal(found, rect.x0 <= fx <= rect.x1 and rect.y0 <= fy <= rect.y1)


def _moved(rect: Rect, dx: int, dy: int, found: Any) -> None:
    if _fits(rect.x0 + dx, rect.y0 + dy, rect.x1 + dx, rect.y1 + dy):
        _equal(found, _corners(rect.moved(dx, dy)))
    else:
        _panicked(found)


def _grown(rect: Rect, x: int, y: int, found: Any) -> None:
    if _fits(rect.x0 - x, rect.y0 - y, rect.x1 + x, rect.y1 + y):
        _equal(found, _answer(lambda: _corners(rect.grown(x, y))))
    else:
        _panicked(found)


def _post_init(x0: int, y0: int, x1: int, y1: int, found: Any) -> None:
    """The words of the error of an empty `Rect` of these sides, which
    `__post_init__` raises of a `Rect` made without it."""
    rect = object.__new__(Rect)
    for name, value in zip(("x0", "y0", "x1", "y1"), (x0, y0, x1, y1), strict=True):
        object.__setattr__(rect, name, value)
    _equal(found, _answer(rect.__post_init__)[1])


def _centered(x: int, y: int, w: int, h: int, found: Any) -> None:
    x0, y0 = x - w // 2, y - h // 2
    if _fits(x0, y0, x0 + w, y0 + h):
        _equal(found, _answer(lambda: _corners(Rect.centered(x, y, w, h))))
    else:
        _panicked(found)


def _bounding(rects: list[Rect], found: Any) -> None:
    """None where Python raises, for no rectangles."""
    _equal(
        (found, None) if found is not None else (None, "no rectangles to bound"),
        _answer(lambda: _corners(Rect.bounding(rects))),
    )


# Each copy, by its type and method in `mirrored!`: the Python that it
# copies, its cases, and a check of the Rust's answer on them (or the
# exception it raised, a panic past 64 bits).
CaseGenerator = Callable[..., Iterator[tuple[Any, ...]]]

CASES: dict[str, tuple[str, CaseGenerator, Callable[..., None]]] = {
    "geometry::Rect::checked": (
        "Rect.__init__",
        _sides,
        lambda *a: _equal(a[4], _answer(lambda: _corners(Rect(*a[:4])))),
    ),
    "geometry::Empty::Display::fmt": ("Rect.__post_init__", _empties, _post_init),
    "geometry::Rect::centered": ("Rect.centered", _sides, _centered),
    "geometry::Rect::bounding": ("Rect.bounding", _boundings, _bounding),
    "geometry::Rect::width": ("Rect.width", _ones, lambda a, f: _int(f, a.width)),
    "geometry::Rect::height": ("Rect.height", _ones, lambda a, f: _int(f, a.height)),
    "geometry::Rect::checked_width": (
        "Rect.width",
        _ones,
        lambda a, f: _checked_int(f, a.width),
    ),
    "geometry::Rect::checked_height": (
        "Rect.height",
        _ones,
        lambda a, f: _checked_int(f, a.height),
    ),
    "geometry::Rect::area": ("Rect.area", _ones, lambda a, f: _int(f, a.area)),
    "geometry::Rect::cx": ("Rect.cx", _ones, lambda a, f: _equal(f, a.cx)),
    "geometry::Rect::cy": ("Rect.cy", _ones, lambda a, f: _equal(f, a.cy)),
    "geometry::Rect::moved": ("Rect.moved", _moves, _moved),
    "geometry::Rect::grown": ("Rect.grown", _moves, _grown),
    "geometry::Rect::overlaps": (
        "Rect.overlaps",
        _comparison_pairs,
        lambda a, b, f: _equal(f, a.overlaps(b)),
    ),
    "geometry::Rect::touches": (
        "Rect.touches",
        _touching_pairs,
        lambda a, b, f: _equal(f, a.touches(b)),
    ),
    "geometry::Rect::contains": (
        "Rect.contains",
        _comparison_pairs,
        lambda a, b, f: _equal(f, a.contains(b)),
    ),
    "geometry::Rect::union": (
        "Rect.union",
        _pairs,
        lambda a, b, f: _equal(f, _corners(a.union(b))),
    ),
    "geometry::Rect::squared_distance": ("Rect.squared_distance", _pairs, _squared),
    "geometry::Rect::distance": ("Rect.distance", _pairs, _distance),
    "geometry::Rect::facing_gap": (
        "connectivity.facing_gap",
        _facing_gaps,
        _facing_gap,
    ),
    "geometry::Rect::reach": (
        "abutment.reach",
        _reaches,
        lambda a, side, f: _equal(f, reach(a, side)),
    ),
    "geometry::Rect::meets": (
        "taps.py's window: x0 <= other.x1 and ...",
        _comparison_pairs,
        lambda a, b, f: _equal(
            f, a.x0 <= b.x1 and b.x0 <= a.x1 and a.y0 <= b.y1 and b.y0 <= a.y1
        ),
    ),
    "geometry::Rect::floats": (
        "float(Rect.x0), ...",
        _ones,
        lambda a, f: _equal(tuple(f), tuple(float(v) for v in _corners(a))),
    ),
    "geometry::Rect::middle": (
        "(Rect.x0 + Rect.x1) / 2, ...",
        _ones,
        lambda a, f: _equal(tuple(f), ((a.x0 + a.x1) / 2, (a.y0 + a.y1) / 2)),
    ),
    "geometry::Rect::diagonal": (
        "math.sqrt(Rect.width ** 2 + Rect.height ** 2)",
        _ones,
        _diagonal,
    ),
    "geometry::Rect::holds_middle": (
        "taps.py's region: x0 <= (other.x0 + other.x1) / 2 <= x1, ...",
        _pairs,
        _holds_middle,
    ),
    "geometry::Rect::Display::fmt": (
        "Rect.__str__",
        _ones,
        lambda a, f: _equal(f, str(a)),
    ),
    "geometry::Rect::Ord::cmp": (
        "Rect.__lt__",
        _comparison_pairs,
        lambda a, b, f: _equal(f, _sign(a, b)),
    ),
    "geometry::Rect::PartialOrd::partial_cmp": (
        "Rect.__le__",
        _comparison_pairs,
        lambda a, b, f: _equal(f, _sign(a, b)),
    ),
    "geometry::Transform::rect": ("Transform.rect", _transforms, _transformed),
    "geometry::Transform::moved": (
        "Instance.move: Transform(t.x + dx, t.y + dy, ...)",
        _transform_moves,
        _transform_moved,
    ),
    "spacing::Obstacle::clears": (
        "Obstacle.clears",
        _obstacles,
        lambda o, r, s, f: _equal(f, o.clears(r, s)),
    ),
    "joined::Shape::key_order": (
        "relaxed_rules._shape_key",
        _shapes,
        lambda a, b, f: _equal(f, _sign(_shape_key(a), _shape_key(b))),
    ),
    "devices::mos::Group::region": (
        "Group.regions",
        _groups,
        lambda g, i, f: _equal(f, _answer(lambda: g.regions[i])),
    ),
    "devices::mos::Group::first": (
        "Group.regions[0]",
        _each_group,
        lambda g, f: _equal(f, _answer(lambda: g.regions[0])),
    ),
    "devices::mos::Group::last": (
        "Group.regions[-1]",
        _each_group,
        lambda g, f: _equal(f, _answer(lambda: g.regions[-1])),
    ),
    "devices::mos::Group::flip": (
        "Group.flip",
        _turned,
        lambda g, f: _equal(f, _group_fields(g.flip())),
    ),
    "devices::mos::Row::extent": (
        "Row.extent",
        _built,
        lambda r, f: _equal(f, _corners(r.extent)),
    ),
    "devices::passives::Drawing::bbox": (
        "Drawing.bbox",
        _drawings,
        lambda d, f: _equal(tuple(f), _answer(lambda: _corners(d.bbox))),
    ),
    "rows::planning::MosRow::bulk": ("MosRow.bulk", _planned, _bulk),
    "devices::mos::Dimensions::strap_width": (
        "Dimensions.strap_widths",
        _strap_widths,
        lambda d, layer, f: _equal(f, _answer(lambda: d.strap_widths[layer])),
    ),
    "rows::declarations::Transistors::names": (
        "Transistors.left + (Transistors.right or ())",
        _transistors,
        lambda t, f: _equal(f, list(t.left + (t.right or ()))),
    ),
    "rows::declarations::Resistors::names": (
        "Resistors.names",
        _resistors,
        lambda r, f: _equal(f, list(r.names)),
    ),
    "rows::declarations::Instances::names": (
        "Instances.names",
        _instances,
        lambda r, f: _equal(f, list(r.names)),
    ),
    "rows::declarations::CapacitorUnits::names": (
        "CapacitorUnits.names",
        _capacitor_units,
        lambda r, f: _equal(f, list(r.names)),
    ),
    "rows::declarations::Taps::on": ("Taps(net, source=None)", _nets, _taps_fields),
    "rows::native::Contact::obstacle": (
        "NativeContact.obstacle",
        _native_contacts,
        lambda c, f: _equal(f, c.obstacle),
    ),
    "rows::native::TapDistance::moved": (
        "TapDistance.moved",
        _moved_distances,
        lambda t, dx, dy, f: _equal(tuple(f), _tap_fields(t.moved(dx, dy))),
    ),
    "rows::native::TapDistance::describe": (
        "TapDistance.describe",
        _tap_distances,
        lambda t, f: _equal(f, t.describe()),
    ),
    "rows::native::Ring::moved": (
        "NativeRing.moved",
        _rings,
        lambda r, dx, dy, f: _equal(tuple(f), _ring_fields(r.moved(dx, dy))),
    ),
    "rows::placed::Gap::at_least": (
        "AtLeast(nm)",
        _lengths,
        lambda nm, f: _equal(tuple(f), _answer(lambda: repr(AtLeast(nm)))),
    ),
    "rows::placed::Gap::Display::fmt": (
        "repr(gap), AtLeast.__repr__",
        _gaps,
        lambda g, f: _equal(f, repr(g)),
    ),
    "rows::facing::Facing::need": (
        "Facing.need",
        _facings,
        lambda a, f: _int(f, a.need),
    ),
    "cornered::Cornered::PartialEq::eq": (
        "Cornered.__eq__",
        _cornereds,
        lambda a, b, f: _equal(f, a == b),
    ),
    "cornered::Cornered::Ord::cmp": (
        "Cornered.__lt__",
        _cornereds,
        lambda a, b, f: _equal(f, _sign(a, b)),
    ),
    "cornered::Cornered::PartialOrd::partial_cmp": (
        "Cornered.__le__",
        _cornereds,
        lambda a, b, f: _equal(f, _sign(a, b)),
    ),
    "statements::Written::text": ("Stated.__str__, of any values", _as_written, _texts),
    "statements::Spaced::sorted": ("statements.spaced", _spacings, _spaced_sides),
    "statements::Widened::sorted": ("statements.widened", _widths, _widened_sides),
    "statements::Relaxation::covers": (
        "LeastSpaces.covers",
        _covers,
        lambda s, a, b, layer, f: _equal(f, s.covers(a, b, layer)),
    ),
    **{
        f"statements::{name}::Display::fmt": (
            python,
            functools.partial(_typed, kind),
            lambda s, f: _equal(f, str(s)),
        )
        for name, python, kind in (
            ("Shielded", "Shielded.__str__", Shielded),
            ("Cleared", "Cleared.__str__", Cleared),
            ("Alike", "Alike.__str__", Alike),
            ("Spaced", "Spaced.__str__", Spaced),
            ("Widened", "Widened.__str__", Widened),
            ("SameMetal", "SameMetal.__str__", SameMetal),
            ("SingleCuts", "SingleCuts.__str__", SingleCuts),
            ("TwoCuts", "TwoCuts.__str__", TwoCuts),
            ("CutChoices", "CutChoices.__str__", CutChoices),
            (
                "Relaxation",
                "LeastWidths.__str__, ..., LeastSpaces.__str__",
                LeastSpaces,
            ),
            ("NoMatchedEnclosures", "NoMatchedEnclosures.__str__", NoMatchedEnclosures),
            ("Ordered", "Ordered.__str__", Ordered),
            ("Sided", "Sided.__str__", Sided),
            (
                "AllowUnrelatedConductors",
                "AllowUnrelatedConductors.__str__",
                AllowUnrelatedConductors,
            ),
        )
    },
    "rows::facing::Facing::faces": (
        "Facing.faces",
        _facings,
        lambda a, f: _equal(f, a.faces()),
    ),
}

# The extensions that list copies: the core's, and the rows' placement's,
# whose crates the core doesn't link.
EXTENSIONS = (_core, _placement)


def _copies() -> list[tuple[str, str]]:
    """Each copy that an extension lists: its path and the Python that it
    copies."""
    return [copy for extension in EXTENSIONS for copy in extension._testing_copies()]


# The extension that lists each copy, by its path.
_LISTING = {
    path: extension
    for extension in EXTENSIONS
    for path, _ in extension._testing_copies()
}


# Per-method visit inventory (75 methods, 30,537,131 calls). Six comparison
# methods replace LARGE pairs with complete order/conversion corpora; touches
# retains its original random pairs. Every other path retains its old count.
VISITS = {
    "geometry::Rect::checked": 881,
    "geometry::Empty::Display::fmt": 745,
    "geometry::Rect::centered": 881,
    "geometry::Rect::bounding": 2_668,
    "geometry::Rect::width": 3_632,
    "geometry::Rect::height": 3_632,
    "geometry::Rect::checked_width": 3_632,
    "geometry::Rect::checked_height": 3_632,
    "geometry::Rect::area": 3_632,
    "geometry::Rect::cx": 3_632,
    "geometry::Rect::cy": 3_632,
    "geometry::Rect::moved": 6_414,
    "geometry::Rect::grown": 6_414,
    "geometry::Rect::overlaps": 9_072,
    "geometry::Rect::touches": 12_672,
    "geometry::Rect::contains": 9_072,
    "geometry::Rect::union": 1_684_512,
    "geometry::Rect::squared_distance": 1_684_512,
    "geometry::Rect::distance": 1_684_512,
    "geometry::Rect::facing_gap": 8_423_856,
    "geometry::Rect::reach": 6_528,
    "geometry::Rect::meets": 9_072,
    "geometry::Rect::floats": 3_632,
    "geometry::Rect::middle": 3_632,
    "geometry::Rect::diagonal": 3_632,
    "geometry::Rect::holds_middle": 1_684_512,
    "geometry::Rect::Display::fmt": 3_632,
    "geometry::Rect::Ord::cmp": 9_072,
    "geometry::Rect::PartialOrd::partial_cmp": 9_072,
    "geometry::Transform::rect": 5_472,
    "geometry::Transform::moved": 600,
    "spacing::Obstacle::clears": 5_062_176,
    "joined::Shape::key_order": 20_736,
    "devices::mos::Group::region": 100,
    "devices::mos::Group::first": 20,
    "devices::mos::Group::last": 20,
    "rows::placed::Gap::at_least": 11,
    "rows::placed::Gap::Display::fmt": 17,
    "rows::facing::Facing::need": 5_053_536,
    "rows::facing::Facing::faces": 5_053_536,
    "devices::mos::Dimensions::strap_width": 15,
    "cornered::Cornered::PartialEq::eq": 196,
    "cornered::Cornered::Ord::cmp": 196,
    "cornered::Cornered::PartialOrd::partial_cmp": 196,
    "statements::Written::text": 119,
    "statements::Spaced::sorted": 102,
    "statements::Widened::sorted": 120,
    "statements::Relaxation::covers": 72,
    "statements::Shielded::Display::fmt": 45,
    "statements::Cleared::Display::fmt": 11,
    "statements::Alike::Display::fmt": 45,
    "statements::Spaced::Display::fmt": 45,
    "statements::Widened::Display::fmt": 45,
    "statements::SameMetal::Display::fmt": 45,
    "statements::SingleCuts::Display::fmt": 45,
    "statements::TwoCuts::Display::fmt": 45,
    "statements::CutChoices::Display::fmt": 12,
    "statements::Relaxation::Display::fmt": 48,
    "statements::NoMatchedEnclosures::Display::fmt": 45,
    "statements::Ordered::Display::fmt": 45,
    "statements::Sided::Display::fmt": 45,
    "statements::AllowUnrelatedConductors::Display::fmt": 45,
    "devices::mos::Row::extent": 50_016,
    "devices::passives::Drawing::bbox": 2_668,
    "rows::native::Contact::obstacle": 11,
    "rows::native::TapDistance::moved": 240,
    "rows::native::TapDistance::describe": 60,
    "rows::native::Ring::moved": 558,
    "rows::planning::MosRow::bulk": 21,
    "rows::declarations::Transistors::names": 340,
    "rows::declarations::Resistors::names": 312,
    "rows::declarations::Instances::names": 468,
    "rows::declarations::CapacitorUnits::names": 152,
    "rows::declarations::Taps::on": 12,
    "devices::mos::Group::flip": 48,
}


# Each family's cases per pair; all other generators remain whole. Sixteen
# large outer rectangles give 20,736 pairs, 103,680 facing gaps or 62,208
# obstacle/facing cases. This is independent of the number of Bazel shards.
OUTER_SLICE = 16
_PER_PAIR: dict[CaseGenerator, dict[str, int]] = {
    _pairs: {"small": 1, "large": 1, "random": 1},
    _comparison_pairs: dict.fromkeys(COMPARISON_FAMILIES, 1),
    _touching_pairs: dict.fromkeys(TOUCHING_FAMILIES, 1),
    _facing_gaps: {"small": 6, "large": 5, "random": 5},
    _obstacles: {"small": 18, "large": 3},
    _facings: {"small": 3, "large": 3, "random": 3},
}


class Unit(NamedTuple):
    """One method and family, with a half-open range of outer rectangles.

    A whole generator has family `whole` and no outer range. Its count is
    pinned by VISITS; sliced counts follow from the rectangles and the family's
    multiplicity. Each running unit checks how many cases it actually visits.
    """

    path: str
    family: str
    start: int
    stop: int
    count: int

    @property
    def name(self) -> str:
        path = self.path.replace("::", "__")
        return f"test_{path}__{self.family}_{self.start:04d}_{self.stop:04d}"

    def cases(self) -> Iterator[tuple[Any, ...]]:
        factory = CASES[self.path][1]
        if self.family == "whole":
            return factory()
        return factory(self.family, self.start, self.stop)


def _units() -> tuple[Unit, ...]:
    """Describe the complete inventory without generating unassigned cases."""
    listed = {path for path, _ in _copies()}
    assert listed == set(CASES) == set(VISITS), (
        "mirrored registry/case/count inventory differs",
        listed ^ set(CASES),
        set(CASES) ^ set(VISITS),
    )
    units = []
    for path, (_, factory, _) in sorted(CASES.items()):
        if factory not in _PER_PAIR:
            units.append(Unit(path, "whole", 0, 0, VISITS[path]))
            continue
        for family, per_pair in _PER_PAIR[factory].items():
            families = (
                COMPARISON_FAMILIES
                if factory is _comparison_pairs
                else TOUCHING_FAMILIES
                if factory is _touching_pairs
                else FAMILIES
            )
            size = len(families[family])
            for start in range(0, size, OUTER_SLICE):
                stop = min(start + OUTER_SLICE, size)
                units.append(
                    Unit(path, family, start, stop, (stop - start) * size * per_pair)
                )
    return tuple(units)


def _call(path: str, args: tuple[Any, ...]) -> Any:
    """The copy's answer, or the exception that it raised, a panic too,
    which is a BaseException."""
    try:
        return _LISTING[path]._testing_call(path, *args)
    except Exception as error:
        return error
    except BaseException as error:
        if isinstance(error, (KeyboardInterrupt, SystemExit)):
            raise
        return error


def _module(path: Path, sources: set[Path]) -> str:
    """The Rust module of source `path`, by where it is: a directory that
    holds a crate's root named for it, as devices/devices.rs, holds its
    modules, each a file; any other file is a crate of its own."""
    root = path.parent / f"{path.parent.name}.rs"
    if root in sources and path != root:
        return f"{path.parent.name}::{path.stem}"
    return path.stem


# A raw string's opening, a byte string's and a C string's too: its
# hashes.
_RAW = re.compile(r'(?:b|c)?r(#*)"')

# A char literal, a byte's too: one char or an escape between quotes, where
# a lifetime or a label (`'a`) has no closing quote.
_CHAR = re.compile(r"'(?:\\(?:u\{[0-9a-fA-F_]*\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'")


def _stripped(text: str, *, line_comments: bool) -> str:
    """`text` as the scan reads it: its block comments, nested, dropped,
    and each string's and char's literal emptied, raw and byte ones too, so
    that no word or bracket in them is read; its line comments kept where
    `line_comments` (doc lines hold the marks), else dropped. A quote in a
    comment opens no string."""
    out: list[str] = []
    at, end = 0, len(text)
    while at < end:
        c = text[at]
        raw = _RAW.match(text, at)
        if text.startswith("//", at):
            stop = text.find("\n", at)
            stop = end if stop < 0 else stop
            if line_comments:
                out.append(text[at:stop])
            at = stop
        elif text.startswith("/*", at):
            depth = 0
            while at < end:
                if text.startswith("/*", at):
                    depth, at = depth + 1, at + 2
                elif text.startswith("*/", at):
                    depth, at = depth - 1, at + 2
                    if not depth:
                        break
                else:
                    at += 1
            out.append(" ")
        elif raw and not (at and (text[at - 1].isalnum() or text[at - 1] == "_")):
            close = '"' + raw.group(1)
            stop = text.find(close, raw.end())
            at = end if stop < 0 else stop + len(close)
            out.append('""')
        elif c == '"':
            at += 1
            while at < end and text[at] != '"':
                at += 2 if text[at] == "\\" else 1
            at += 1
            out.append('""')
        elif c == "'" and (char := _CHAR.match(text, at)):
            at = char.end()
            out.append("''")
        else:
            out.append(c)
            at += 1
    return "".join(out)


def _arrow(text: str, at: int) -> bool:
    """Whether the `>` at `at` is an arrow's, `->`, which closes nothing."""
    return at > 0 and text[at - 1] == "-"


def _closing(text: str, start: int, opening: str, closing: str) -> int:
    """The index just past the bracket that closes the one at `start`; of
    angle brackets, `->` is an arrow, not a `>`."""
    depth, at = 0, start
    while True:
        if text[at] == opening:
            depth += 1
        elif text[at] == closing and not (closing == ">" and _arrow(text, at)):
            depth -= 1
        at += 1
        if not depth:
            return at


def _last(path: str) -> str:
    """A type's or a trait's name, of its path, without its generics."""
    return re.sub(r"<.*", "", path).split("::")[-1].strip()


def _written(path: str) -> str:
    """A type or a trait as written, without its paths' prefixes, its
    lifetimes and its whitespace: `&'a mut geometry::Rect` is `&mut Rect`,
    `Obstacle<'a>` is `Obstacle`, and `PartialEq<geometry::Rect>` is
    `PartialEq<Rect>`."""
    path = re.sub(r"\b\w+::", "", path)
    path = re.sub(r"'\w+\s*,?", "", path)
    path = re.sub(r"\s+", " ", path)
    path = re.sub(r"\s*([<>(),&])\s*", r"\1", path).replace(",>", ">")
    return re.sub(r"<>", "", path).strip()


class Impl(NamedTuple):
    """An impl block: its self type's name, read through `&` and `&mut`,
    the self type and the trait as written (`_written`), the trait "" for
    a type's own, and the functions that it holds."""

    name: str
    own: str
    trait: str
    functions: frozenset[str]

    def prefix(self, module: str) -> str:
        """Its functions' paths' prefix: the type's, and the trait's name
        for a trait's (`geometry::Rect::Display::`); where the self type
        isn't the type's name alone, or the trait has arguments, both as
        written (`geometry::Rect::<&Rect as Compute>::`), which no path of
        `mirrored!` can name, so that a second implementation of a
        function's name has a key of its own, and fails."""
        if self.own == self.name and "<" not in self.trait:
            return f"{module}::{self.name}::" + (
                f"{self.trait}::" if self.trait else ""
            )
        form = f"{self.own} as {self.trait}" if self.trait else self.own
        return f"{module}::{self.name}::<{form}>::"


def _impls(source: str) -> list[Impl]:
    """Every impl block of `source`, at any depth, a macro's too, and
    every `impl Trait` of an argument or a result, whose name is a
    trait's, of no marked type."""
    found = []
    for match in re.finditer(r"\bimpl\b", source):
        at = match.end()
        while source[at].isspace():
            at += 1
        if source[at] == "<":
            at = _closing(source, at, "<", ">")
        brace = source.index("{", at)
        header = re.split(r"\bwhere\b", source[at:brace])[0].strip()
        # The trait, where the header has ` for ` outside its generics.
        depth, split = 0, None
        for k, c in enumerate(header):
            if c == "<":
                depth += 1
            elif c == ">" and not _arrow(header, k):
                depth -= 1
            if not depth and header.startswith(" for ", k):
                split = k
                break
        trait, own = (
            ("", header) if split is None else (header[:split], header[split + 5 :])
        )
        name = _last(re.sub(r"^&\s*(?:'\w+\s+)?(?:mut\s+)?", "", own.strip()))
        end = _closing(source, brace, "{", "}")
        body = source[brace:end]
        functions = frozenset(re.findall(r"\bfn\s+(\w+)", body))
        found.append(Impl(name, _written(own), _written(trait), functions))
    return found


def _derived(attributes: str) -> set[str]:
    """The methods of the logic's traits that `attributes` derive, by
    trait, `Trait::method`."""
    found = set()
    for derive in re.findall(r"#\[derive\(([^)]*)\)\]", attributes):
        for trait in derive.split(","):
            if trait.strip() in DERIVED:
                found.add(f"{trait.strip()}::{DERIVED[trait.strip()]}")
    return found


def _sources() -> list[Path]:
    """The Rust that the extensions build from, which the test's data
    gives it: the repository's own, wherever it is."""
    root = Path(__file__).parents[2]
    return sorted(root.glob("**/*.rs"))


class Scan(NamedTuple):
    """What the scan found: each method of a marked type by its path, the
    trait's too for a trait's (`devices::mos::Group::region`,
    `geometry::Rect::Display::fmt`), and what it refuses: a marked
    name's impl outside the file that marks it, and a macro that writes an
    impl of one."""

    copies: set[str]
    refused: list[str]


def _scan(sources: list[Path]) -> Scan:
    known = set(sources)
    texts = {path: path.read_text() for path in sources}
    # Each marked type, by the file that marks it, its doc lines read.
    marked: dict[Path, dict[str, str]] = {}
    for path, text in texts.items():
        for item in ITEM.finditer(_stripped(text, line_comments=True)):
            if MARK.search(item.group(1)):
                marked.setdefault(path, {})[item.group(3)] = item.group(1)
    names = {name for found in marked.values() for name in found}
    copies: set[str] = set()
    refused: list[str] = []
    for path, text in texts.items():
        module = _module(path, known)
        own = marked.get(path, {})
        # The code without its comments and literals, whose words may say
        # "impl".
        code = _stripped(text, line_comments=False)
        for name, attributes in own.items():
            copies |= {f"{module}::{name}::{m}" for m in _derived(attributes)}
        macros = [
            (m.start(), _closing(code, code.index("{", m.end()), "{", "}"))
            for m in re.finditer(r"\bmacro_rules!\s*\w+\s*", code)
        ]
        for macro_start, macro_end in macros:
            for block in _impls(code[macro_start:macro_end]):
                if block.name in names:
                    refused.append(
                        f"{path.name}: a macro writes an impl of {block.name}"
                    )
        for block in _impls(code):
            if block.name not in names:
                continue
            if block.name not in own:
                refused.append(
                    f"{path.name}: an impl of {block.name}, marked elsewhere"
                )
                continue
            prefix = block.prefix(module)
            copies |= {prefix + function for function in block.functions}
    return Scan(copies, refused)


@functools.cache
def _extension_scan() -> Scan:
    """Scan the immutable runfiles once per process; fixture scans stay fresh."""
    return _scan(_sources())


class MirroredTest(unittest.TestCase):
    def test_a_testing_call_raises_its_panic_without_printing_it(self) -> None:
        # Rust writes to fd 2, beyond contextlib.redirect_stderr. Capture one
        # call to hold the extension's entry point to its quiet panic hook.
        with tempfile.TemporaryFile() as output:
            saved = os.dup(2)
            try:
                os.dup2(output.fileno(), 2)
                found = _call("geometry::Rect::width", (Rect(_LOW, 0, _HIGH, 1),))
            finally:
                os.dup2(saved, 2)
                os.close(saved)
            output.seek(0)
            self.assertEqual(output.read(), b"")
        self.assertEqual(type(found).__name__, "PanicException")
        self.assertEqual(str(found), "a length past 64 bits")

    def test_testing_dispatch_preserves_paths_and_errors(self) -> None:
        for extension in EXTENSIONS:
            for path, _ in extension._testing_copies():
                with self.subTest(path=path):
                    # An exact registered path reaches argument extraction;
                    # this covers trait methods and both ends of each registry.
                    with self.assertRaisesRegex(ValueError, "expected tuple of length"):
                        extension._testing_call(path)
                    for unknown in (path + "::missing", path.replace("::", " :: ", 1)):
                        with self.assertRaises(ValueError) as raised:
                            extension._testing_call(unknown, object())
                        self.assertEqual(str(raised.exception), f"no copy {unknown}")
            for unknown in ("", "µ missing"):
                with self.assertRaises(ValueError) as raised:
                    extension._testing_call(unknown)
                self.assertEqual(str(raised.exception), f"no copy {unknown}")

        with self.assertRaises(TypeError):
            _core._testing_call("geometry::Rect::checked", 0, 0, 1, object())
        with self.assertRaises(TypeError):
            _placement._testing_call("rows::declarations::Taps::on", object())

    def test_no_copy_is_listed_by_both_extensions(self) -> None:
        self.assertEqual(len(_copies()), len(_LISTING))

    def test_each_copy_has_its_cases_and_each_case_a_copy(self) -> None:
        listed = {path for path, _ in _copies()}
        self.assertEqual(listed, set(CASES))
        for path, python in _copies():
            self.assertEqual(python, CASES[path][0], path)

    def test_units_cover_the_declared_visit_inventory(self) -> None:
        counts: Counter[str] = Counter()
        for unit in UNITS:
            counts[unit.path] += unit.count
        self.assertEqual(dict(counts), VISITS)
        self.assertEqual(sum(counts.values()), 30_537_131)
        self.assertEqual(len(counts), 75)

    def test_each_method_of_a_marked_type_is_a_listed_copy(self) -> None:
        """A method of a Rust type marked as a Python value type's copy,
        by its crate's and module's path, and its trait's, that isn't
        listed in `mirrored!` with its cases, fails here; and so does an
        impl of a marked name that the scan doesn't read."""
        sources = _sources()
        self.assertIn("geometry.rs", {p.name for p in sources})
        self.assertIn("placement_extension.rs", {p.name for p in sources})
        scan = _extension_scan()
        self.assertEqual(scan.refused, [])
        listed = {path for path, _ in _copies()}
        self.assertEqual(scan.copies - DATA, listed)

    def test_a_marked_type_is_found_in_every_crate_of_the_extension(self) -> None:
        copies = _extension_scan().copies
        for found in (
            "geometry::Rect::",
            "devices::mos::Group::",
            "joined::Shape::",
            "rows::declarations::Transistors::",
        ):
            self.assertTrue(any(c.startswith(found) for c in copies), found)

    def test_the_scan_reads_every_way_of_declaring_a_method(self) -> None:
        """Each way of declaring a method of a marked type that the scan
        reads, and those that it refuses, as the decision lists them; with
        the gaps that review found closed: a string's brackets among the
        attributes, `->` in generics, an impl in a comment or a string, and
        a second implementation of a name, for a reference to the type or
        of another argument of its trait."""
        directory = Path(tempfile.mkdtemp())
        (directory / "geometry.rs").write_text(r"""
            /// A rectangle.
            #[derive(Clone, Copy, PartialEq, Eq, Hash)]
            /// Mirrored: `ledare.layout.geometry.Rect`.
            #[doc = "Coordinates in [nm]."]
            #[derive(PartialOrd)]
            #[allow(dead_code)]
            pub struct Rect { x0: i64 }
            impl Rect { pub fn new() {} fn inner(&self) { if x { } } }
            impl Rect { fn brace(&self) -> char { '}' } fn after(&self) {} }
            impl fmt::Display for Rect { fn fmt(&self) {} }
            impl<T> From<T> for geometry::Rect where T: Into<i64> { fn from(t: T) {} }
            impl<'a> PartialEq<Rect> for &'a mut Rect { fn eq(&self) {} }
            impl<F: Fn() -> i64> Run<F> for Rect { fn run(&self) {} }
            impl Compute for Rect { fn compute(&self) {} }
            impl Compute for &Rect { fn compute(&self) {} }
            impl Scale<i64> for Rect { fn scale(&self) {} }
            impl Scale<f64> for Rect { fn scale(&self) {} }
            impl RectLike { fn not_this(&self) {} }
            impl From<Rect> for Other { fn not_this_either(r: Rect) {} }
        """)
        (directory / "other.rs").write_text(r"""
            impl Rect { fn elsewhere(&self) {} }
            macro_rules! made { () => { impl Clone for &Rect { fn clone(&self) {} } } }
            impl<T> Trait<fn() -> T> for Rect { fn extra() {} }
            /* impl Rect { fn commented() {} } /* nested */ impl Rect {} */
            // impl Rect { fn line() {} } "an unclosed quote
            const S: &str = "impl Rect { fn quoted() {} } \" }";
            const R: &str = r#"impl Rect { fn raw() {} } "# ";"#;
            const C: char = '{';
        """)
        scan = _scan(sorted(directory.glob("*.rs")))
        self.assertEqual(
            scan.copies,
            {
                "geometry::Rect::new",
                "geometry::Rect::inner",
                "geometry::Rect::brace",
                "geometry::Rect::after",
                "geometry::Rect::Display::fmt",
                "geometry::Rect::<Rect as From<T>>::from",
                "geometry::Rect::<&mut Rect as PartialEq<Rect>>::eq",
                "geometry::Rect::<Rect as Run<F>>::run",
                "geometry::Rect::Compute::compute",
                "geometry::Rect::<&Rect as Compute>::compute",
                "geometry::Rect::<Rect as Scale<i64>>::scale",
                "geometry::Rect::<Rect as Scale<f64>>::scale",
                "geometry::Rect::PartialOrd::partial_cmp",
            },
        )
        self.assertEqual(
            scan.refused,
            [
                "other.rs: a macro writes an impl of Rect",
                "other.rs: an impl of Rect, marked elsewhere",
                "other.rs: an impl of Rect, marked elsewhere",
                "other.rs: an impl of Rect, marked elsewhere",
            ],
        )

    def test_the_scan_reads_no_comment_nor_literal(self) -> None:
        """Comments, nested, and every kind of literal are emptied, and a
        lifetime is kept; a line comment only where asked for."""
        source = (
            'a /* b /* c */ d */ e // f "g\n'
            "h \"i \\\" j\" k r#\"l \" m\"# n '{' o '\\'' p &'a q b'x' br\"s\" t"
        )
        self.assertEqual(
            _stripped(source, line_comments=False).split(),
            ["a", "e", "h", '""', "k", '""', "n", "''", "o", "''", "p", "&'a", "q"]
            + ["b''", '""', "t"],
        )
        self.assertIn('// f "g', _stripped(source, line_comments=True))

    def test_a_path_is_its_crates_and_modules(self) -> None:
        sources = {
            Path("a/devices/devices.rs"),
            Path("a/devices/mos.rs"),
            Path("a/geometry.rs"),
        }
        self.assertEqual(_module(Path("a/devices/mos.rs"), sources), "devices::mos")
        self.assertEqual(_module(Path("a/devices/devices.rs"), sources), "devices")
        self.assertEqual(_module(Path("a/geometry.rs"), sources), "geometry")


class ParityTest(unittest.TestCase):
    def check_unit(self, unit: Unit) -> None:
        check = CASES[unit.path][2]
        count = 0
        for args in unit.cases():
            try:
                check(*args, _call(unit.path, args))
            except Exception as error:
                error.add_note(
                    f"{unit.path}, {unit.family}, outer [{unit.start}:{unit.stop}), case {count}: {args!r}"
                )
                raise
            count += 1
        self.assertEqual(count, unit.count, unit)


def _unit_test(unit: Unit) -> Callable[[ParityTest], None]:
    def test(self: ParityTest) -> None:
        self.check_unit(unit)

    return test


UNITS = _units()
for _unit in UNITS:
    assert not hasattr(ParityTest, _unit.name), f"duplicate parity unit {_unit.name}"
    setattr(ParityTest, _unit.name, _unit_test(_unit))


if __name__ == "__main__":
    sharded_unittest.main(by_test=True)
