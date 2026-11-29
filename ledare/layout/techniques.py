# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The gates that a statement of the same metal reads of a cell's drawings
(`drawn_gates`), which //ledare/tests/script_layout_test:subcells_test
holds a subcell's gates to; and, re-exported, the statements and the pure
functions on them that callers import from here, which statements.py holds.

The checks of the techniques that a cell's rows state, made from the drawn
cell, are the crate `techniques` (finish/techniques.rs, stated_metal.rs,
matched_gates.rs, dummy_switches.rs and rings.rs), which `finish` runs on
every cell that has rows. `drawn_gates` is its `matched_gates`', through
ledare.layout._core (proposals/done/layout_in_rust.md, step 3). It takes
exactly what it states: `drawings` a list or a tuple of lists or tuples of
`Shape`s or cells' `Shapes`, `statement` exactly a `SameMetal`, read by its
fields, its members exactly a tuple of strs and its coverage a str, and
`mosfets` a dict of str to circuit_pb2 `Mosfet`s; anything else is a
TypeError that names its type. For each drawing in its turn, as the
Python's `gates` read it, its shapes' names are read as text, a name that
isn't valid Unicode refused, and then the statement's own check, as the
statements' typed record reads it, is asked; the crate's
`statements::gates_at` then finds the gates among the shapes, their names
Rust's strings. A member is any str, compared alone. It gives the very
`Rect`s of its drawings' shapes.
"""

from __future__ import annotations

from collections.abc import Sequence

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.cell import Shape, Shapes
from ledare.layout.geometry import Rect
from ledare.layout.statements import (
    COVERAGES,
    EQUAL_METAL,
    RELAXATIONS,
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
    allowed_unrelated,
    given_layers,
    no_end_pad_vias,
    no_matched_enclosure_devices,
    relaxation_scope,
    single_cut_nets,
    spaced,
    stated_problem,
    two_cut_vias,
    widened,
)

# `drawn_gates`, and the statements and the pure functions on them that
# callers import from here, which statements.py holds.
__all__ = [
    "drawn_gates",
    "COVERAGES",
    "EQUAL_METAL",
    "RELAXATIONS",
    "Alike",
    "AllowUnrelatedConductors",
    "Cleared",
    "CutChoices",
    "LeastEnclosures",
    "LeastEndCaps",
    "LeastSpaces",
    "LeastWidths",
    "NoEndPads",
    "NoMatchedEnclosures",
    "NoNotchFill",
    "Ordered",
    "SameMetal",
    "Shielded",
    "Sided",
    "SingleCuts",
    "Spaced",
    "Stated",
    "TwoCuts",
    "Widened",
    "allowed_unrelated",
    "given_layers",
    "no_matched_enclosure_devices",
    "no_end_pad_vias",
    "relaxation_scope",
    "single_cut_nets",
    "spaced",
    "stated_problem",
    "two_cut_vias",
    "widened",
]


def drawn_gates(
    drawings: Sequence[list[Shape] | tuple[Shape, ...] | Shapes],
    statement: SameMetal,
    mosfets: dict[str, circuit_pb2.Mosfet],
) -> dict[str, list[Rect]]:
    """The gates of `statement`'s members, by member, in the statement's
    order: each drawing's of `drawings` (`statements::gates_at`, among
    that drawing's own
    shapes alone, as its fingers are drawn whole by the drawing that draws
    them), in their order, so that a finger is recognised by the drawing
    that drew it, never from another's shapes."""
    return _core.techniques_drawn_gates(drawings, statement, mosfets)
