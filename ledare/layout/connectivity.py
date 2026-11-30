# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that a layout's shapes connect as their nets say, the crate
`connectivity`'s (finish/connectivity.rs), which `finish` runs on every cell
in the drawing program; and the corner meetings that the crate `cornered`
finds, as golden/cornered_answers.py gives KLayout's answers.

Nothing of the layout's own calls these functions. They stay as test
support (deletion F): three live soundness tests check drawings through
them, a hand-drawn cell before it is extracted (check_test.py, `check`) and
what a lowering drew (draw/drawers_test.py and
framework_tests/private/proof_soundness_test.py, `narrow` and `unspaced`),
which no live Rust path reaches from a Python test's cells. What they find
is the crate's own tests' (finish/connectivity_tests.rs).

Every shape on a conductor belongs to a net. Shapes on one layer that touch
are connected, and a cut (contact or via) connects the conductors it
overlaps. `check` finds shorts (connected shapes of different nets) and
opens (a net in pieces), with the nets' names and where they are. It knows
nothing of devices: on diffusion, a shape without a net is a transistor's
channel, and connects nothing. Taps tie the n-well they are in, or the
substrate, to their net, so each n-well and the substrate must have taps of
one net.

`narrow` and `unspaced` find what `finish` doesn't read, of shapes that a
drawer made: metal narrower than its layer's least width, and metal nearer
another net's than the layout draws two nets' metal apart.

They call the crate through ledare.layout._core, and take exactly what they
state: `shapes` and `metal` `Shape`s and `exports` `Pin`s, each of its class
itself, not a subclass or another object with its attributes, and anything
else is a TypeError that names its type; `narrow`'s and `unspaced`'s
`shapes` and `metal` are exactly a list or a tuple, read whole before any
question of a caller's is asked. Names are valid Unicode text, as every
netlist's are: a lone surrogate is a UnicodeEncodeError. `unspaced` asks its
`least` by its truth and its call, as the Python did, giving it equal strs,
not the shapes' own objects. The rules are those of the descriptor that
`tech` was made from, as `Tech` reads every rule in Rust.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Iterable
from dataclasses import dataclass
from typing import NamedTuple

from ledare.layout import _core
from ledare.layout.cell import Pin, Shape
from ledare.layout.tech import Tech

# Ledare's n-well, the same on every PDK, which the n-taps in it tie to
# their net: the well that `finish` gives that net (the crate
# `connectivity`'s `well_nets`), and that the checks that read a well's net,
# as the high-voltage wells', count.
NWELL = "nwell"


@dataclass(frozen=True)
class Problem:
    """A short, an open, a stray shape, a narrow shape or two nets' metal too
    near, described for a person."""

    # "short", "open", "shape", "narrow" or "unspaced"
    kind: str
    message: str


def check(
    shapes: Iterable[Shape], tech: Tech, exports: Collection[Pin] = ()
) -> list[Problem]:
    """The shorts, opens and unconnected cuts among `shapes`. A net in
    pieces is no open where each piece overlaps a pin of the net among
    `exports` on a shape of its own net and layer: a subcell's own drawing's
    pins, which its placer joins, whose own connectivity is strict
    (stick_format.md, "Subcells"). A short names the first pair of its
    nets' shapes that the check joins: each conductor, in the shapes'
    order, with the later ones of its layer that touch it, and then each
    cut, in the shapes' order, with the conductors that it overlaps on the
    layers that it joins, in the rules' order of those layers; on each
    layer, the candidates in the shapes' order (the crate `connectivity`'s
    `check`)."""
    return [
        Problem(kind, message)
        for kind, message in _core.connectivity_check(tech._core, shapes, exports)
    ]


def narrow(
    shapes: list[Shape] | tuple[Shape, ...],
    metal: list[Shape] | tuple[Shape, ...],
    tech: Tech,
) -> list[Problem]:
    """The shapes of ``shapes`` on a conductor (`Tech.conductors`) that
    stand narrower along x or along y than their layer's least width, where
    the union of the metal of their net on their layer (``metal``) doesn't
    hold them within a band of that width along that axis, on every line
    along it through them (the crate's `held`): a width that DRC finds. A fill
    between two shapes of one net is as narrow along its gap as the gap,
    but the two hold it in a band as wide as they are, and a shape split
    from a wider one is as wide as their union (decisions/routing.md,
    "The lowering fills the gap between two shapes of one net ..."). Only
    the lines along x or y through a shape are read, not a neck that two
    wider shapes make where they overlap: DRC checks those. The crate
    `connectivity`'s `narrow`."""
    return [
        Problem(kind, message)
        for kind, message in _core.connectivity_narrow(tech._core, shapes, metal)
    ]


def unspaced(
    shapes: list[Shape] | tuple[Shape, ...],
    metal: list[Shape] | tuple[Shape, ...],
    tech: Tech,
    least: Callable[[str, str, str], bool] | None = None,
) -> list[Problem]:
    """The shapes of ``shapes`` on a routing conductor (`Tech.conductors`,
    sky130A's li among them) that stand nearer a shape of another net of
    ``metal``, on their layer, than the layout draws two nets' metal apart:
    the PDK's least space, or its wide metal's, and on a metal Ledare's
    relaxed space (`Tech.relaxed_space`), where no statement lets
    the two nets stand at the least there (``least``, by the two nets and
    the layer, as a `least_spaces` statement covers them), measured as DRC
    measures a space, corner to corner (decisions/layout_library.md, "The
    layout draws two nets' metal at Ledare's relaxed space, ..."). Shapes
    that touch, a short, are `check`'s. Each pair once, by its first
    shape of ``shapes``, the others near it in their rectangles' order.
    ``least`` is asked as `least and least(a, b, layer)` of each pair that
    doesn't touch on a layer with a relaxed space, before its distance is
    measured, in that order. The crate `connectivity`'s `unspaced`, which
    tells shapes apart by their objects, as `id` does."""
    return [
        Problem(kind, message)
        for kind, message in _core.connectivity_unspaced(
            tech._core, shapes, metal, least
        )
    ]


class Cornered(NamedTuple):
    """Where one net's merged metal on a layer meets itself corner to corner
    under a rule, as the crate `cornered` (model/cornered.rs) finds it, the
    geometry of the PDKs' decks' width and space checks: the rule's kind,
    "width" inside the metal or "space" outside it, the distance, and the
    two corners, its nearest points, the same point where the metal touches
    itself at a corner. golden/cornered_answers.py gives KLayout's answers
    as these, which mirrored_test.py holds the crate's order and equality
    to."""

    kind: str
    distance: float
    first: tuple[int, int]
    second: tuple[int, int]
