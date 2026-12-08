# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each Rust copy of a Python value type's method, held to the Python that
it copies (decisions/layout_library.md, "A value type's data may be in
both languages, ..."): every one that the extension's `mirrored!` lists,
core_extension.rs's, against Python's,
exhaustively where the answer depends on how the coordinates are ordered,
and at the ends of 64 bits and at random large values where it is
arithmetic; and every method of a Rust type marked as a copy of a Python
value type's data, in any of the repository's Rust that the extensions
build from, listed there by its crate's and module's path. `Rect`,
`Transform`, `Shape` and `Pin` are the extension's own types, the Rust's
alone, which no copy mirrors (geometry.rs).

ParityTest's named methods select a method, family and half-open range of
outer rectangles, e.g.
--test_arg=ParityTest.test_rows__facing__Facing__need__large_0016_0032.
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
from pathlib import Path
from typing import Any, NamedTuple, cast

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.connectivity import Cornered
from ledare.layout.devices import mos
from ledare.layout.devices.mos import Dimensions, Group
from ledare.layout.geometry import Rect
from ledare.layout.rows.facing import Facing
from ledare.layout.rows.placed import AtLeast, Gap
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
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from third_party.python import sharded_unittest

# The methods of the marked types that make a value of its data alone,
# without logic of Python's: no copy, and so no test.
DATA = {
    "devices::Shape::new",
    "devices::passives::Terminal::new",
    "rows::checking::Problem::new",
    "statements::Written::kind",
    "statements::Written::values",
}

# The methods of the marked types whose Python went while the Rust kept
# them, the Rust's alone: no copy, each tested in its crate
# (devices_tests.rs, planning_tests.rs, placed_tests.rs and spacing_tests.rs,
# of the cases that their copies had here; devices_tests.rs's and
# native_tests.rs's `mirrored_cases` of those recorded from the Python before
# it went, where the rows' placement's registry went with them).
RUST_ONLY = {
    "devices::mos::Group::flip",
    "devices::mos::Group::owner",
    "devices::mos::Row::extent",
    "devices::passives::Drawing::bbox",
    "rows::declarations::CapacitorUnits::names",
    "rows::declarations::Instances::names",
    "rows::declarations::Resistors::names",
    "rows::declarations::Taps::on",
    "rows::declarations::Transistors::names",
    "rows::facing::Facing::faces",
    "rows::native::Contact::obstacle",
    "rows::native::Ring::moved",
    "rows::native::TapDistance::describe",
    "rows::native::TapDistance::moved",
    "rows::planning::MosRow::bulk",
    "spacing::Obstacle::clears",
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


def _lengths() -> Iterator[tuple[int]]:
    for nm in (0, 1, 250, 2**63 - 1, -1, -250, -(2**63), 7, -7, 1000, -1000):
        yield (nm,)


def _gaps() -> Iterator[tuple[Gap]]:
    for nm in (0, 1, 5, 250, 1000, 2**62, 2**63 - 1, -1, -250, -(2**63)):
        yield (nm,)
        if nm >= 0:
            yield (AtLeast(nm),)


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


def _strap_widths() -> Iterator[tuple[Dimensions, str]]:
    """Each PDK's rows' pitches, and every conductor of it, with and
    without a strap, and a layer that it hasn't, whose KeyError's words
    the copy gives."""
    for name in ("gf180mcuD", "sky130A"):
        tech = Tech(pdk_testing.load(name))
        dimensions = mos.dimensions(tech, 500)
        for layer in (*tech.conductors, "poly", "nowhere"):
            yield dimensions, layer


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


# Each copy, by its type and method in `mirrored!`: the Python that it
# copies, its cases, and a check of the Rust's answer on them (or the
# exception it raised, a panic past 64 bits).
CaseGenerator = Callable[..., Iterator[tuple[Any, ...]]]

CASES: dict[str, tuple[str, CaseGenerator, Callable[..., None]]] = {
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
    "devices::mos::Dimensions::strap_width": (
        "Dimensions.strap_widths",
        _strap_widths,
        lambda d, layer, f: _equal(f, _answer(lambda: d.strap_widths[layer])),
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
}

# The extensions that list copies: the core's alone, since the rows'
# placement's copies went with their Python (proposals/cpython_shaped_helpers.md,
# step 5).
EXTENSIONS = (_core,)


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


# Per-method visit inventory (28 methods, 5,055,286 calls). Every path
# retains its count from before `Rect`'s and `Transform`'s copies went, with
# the types (proposals/done/layout_in_rust.md, step 2), and from before
# `Obstacle.clears`' Python went (deletion F).
VISITS = {
    "devices::mos::Group::region": 100,
    "devices::mos::Group::first": 20,
    "devices::mos::Group::last": 20,
    "rows::placed::Gap::at_least": 11,
    "rows::placed::Gap::Display::fmt": 17,
    "rows::facing::Facing::need": 5_053_536,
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
}


# Each family's cases per pair; all other generators remain whole. Sixteen
# large outer rectangles give 62,208 facing cases. This is independent of
# the number of Bazel shards.
OUTER_SLICE = 16
_PER_PAIR: dict[CaseGenerator, dict[str, int]] = {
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
            size = len(FAMILIES[family])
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
                edges = (("", 0), ("", 0))
                wide = Facing(
                    Rect(0, 0, _HIGH, 1), Rect(0, 0, 1, 1), _HIGH, edges, edges
                )
                found = _call("rows::facing::Facing::need", (wide,))
            finally:
                os.dup2(saved, 2)
                os.close(saved)
            output.seek(0)
            self.assertEqual(output.read(), b"")
        self.assertEqual(type(found).__name__, "PanicException")
        self.assertEqual(
            str(found), "a need within 64 bits: TryFromIntError(PosOverflow)"
        )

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
            _core._testing_call("rows::placed::Gap::at_least", object())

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
        self.assertEqual(sum(counts.values()), 5_055_286)
        self.assertEqual(len(counts), 28)

    def test_each_method_of_a_marked_type_is_a_listed_copy(self) -> None:
        """A method of a Rust type marked as a Python value type's copy,
        by its crate's and module's path, and its trait's, that isn't
        listed in `mirrored!` with its cases, fails here; and so does an
        impl of a marked name that the scan doesn't read."""
        sources = _sources()
        self.assertIn("geometry.rs", {p.name for p in sources})
        scan = _extension_scan()
        self.assertEqual(scan.refused, [])
        listed = {path for path, _ in _copies()}
        self.assertEqual(scan.copies - DATA - RUST_ONLY, listed)
        # An exemption names a method that the scan finds, and that no copy
        # lists, so that a stale one can't wave a later method through.
        self.assertEqual(DATA - scan.copies, set())
        self.assertEqual(RUST_ONLY - scan.copies, set())
        self.assertEqual((DATA | RUST_ONLY) & listed, set())

    def test_a_marked_type_is_found_in_every_crate_of_the_extension(self) -> None:
        copies = _extension_scan().copies
        for found in (
            "spacing::Obstacle::",
            "devices::mos::Group::",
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
