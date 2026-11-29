# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that a layout's shapes connect as their nets say.

Every shape on a conductor belongs to a net. Shapes on one layer that touch
are connected, and a cut (contact or via) connects the conductors it
overlaps. `check` finds shorts (connected shapes of different nets) and
opens (a net in pieces) in milliseconds, with the nets' names and where they
are, before DRC and LVS run. It knows nothing of devices: on diffusion, a
shape without a net is a transistor's channel, and connects nothing. Taps
tie the n-well they are in, or the substrate, to their net, so each n-well
and the substrate must have taps of one net; `well_nets` gives each n-well
the net of its taps, which `Layout.finish` puts on it.

`floating` finds the floating conductors of a cell: the pieces of a net
that reach no device's terminal and no pin of the cell, which connect
nothing (decisions/verification.md, "No conductor floats").

`notches` finds where one net's metal leaves a notch or a gap narrower
than its layer's space, which DRC's space rule finds whatever the nets
(decisions/layout_library.md, "Every shape has a net, ...").

`narrow` and `unspaced` find what `finish` doesn't read, of shapes that a
drawer made: metal narrower than its layer's least width, and metal nearer
another net's than the layout draws two nets' metal apart.

`check`, `well_nets`, `floating`, `notch_sites`, `narrow` and `unspaced`
are the crate `connectivity` (finish/connectivity.rs), which this module
calls through ledare.layout._core (proposals/layout_in_rust.md, step 3).
They take exactly what they state: `shapes` and `metal` `Shape`s, `exports`
and `pins` `Pin`s, and `placed` this module's `PlacedPin`s, each of a str
instance and port, a `Pin` and a bool, each of its class itself, not a
subclass or another object with its attributes, and anything else is a
TypeError that names its type; the facing gaps' `shapes` and `metal` are
exactly a list or a tuple, or a cell's `Shapes`, read whole before any
question of a caller's is asked, not a generator's, whose reading the
questions could interleave with. Names are valid Unicode text, as every netlist's are: a lone
surrogate is a UnicodeEncodeError. What the Python asked of a caller's own
value, the crate asks by the same operations, in the same order:
`notch_sites`' `among` by `in`, `unspaced`'s `least` by its truth and its
call. A question and a result are given equal strs, not the shapes' own
objects, as a str's identity is no one's to keep. The rules are those of
the descriptor that `tech` was made from, as `Tech` reads every rule in
Rust.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Iterable, Sequence
from dataclasses import dataclass
from typing import NamedTuple

from ledare.layout import _core
from ledare.layout.cell import Pin, Shape, Shapes
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech

# Ledare's n-well, the same on every PDK, which the n-taps in it tie to
# their net: the well that `finish` gives that net (`well_nets`), and that
# the checks that read a well's net, as the high-voltage wells', count.
NWELL = "nwell"


@dataclass(frozen=True)
class Problem:
    """A short, an open, a stray shape or a floating piece of a net,
    described for a person."""

    # "short", "open", "shape", "floating", "notch", "narrow" or "unspaced"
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


def well_nets(shapes: Iterable[Shape]) -> dict[Rect, str]:
    """The net of each n-well of `shapes`, by its rectangle, which `finish`
    gives it: that of the n-taps in its region, the n-wells that touch it in
    turn, as `check` ties them. None where no tap ties it, or where taps of
    two nets do, which `check` finds a short (the crate `connectivity`'s
    `well_nets`)."""
    return _core.connectivity_well_nets(shapes)


@dataclass(frozen=True)
class PlacedPin:
    """A pin of a cell placed in the cell that `floating` checks, where it
    is there: instance `instance`'s ("X1", or "X1/X2" a level down) of its
    port `port`, its net (`pin.net`) named as the checked cell names it;
    `elsewhere` if the placed cell was drawn elsewhere (`Cell.external`),
    which stands for what that cell holds."""

    instance: str
    port: str
    pin: Pin
    elsewhere: bool = False

    def transformed(self, transform: Transform) -> PlacedPin:
        return PlacedPin(
            self.instance, self.port, self.pin.transformed(transform), self.elsewhere
        )


def floating(
    shapes: Iterable[Shape],
    tech: Tech,
    pins: Iterable[Pin],
    placed: Iterable[PlacedPin] = (),
) -> list[Problem]:
    """The floating conductors among `shapes`, those of a cell whose pins
    are `pins`: each piece of a net's shapes, as `check` joins them but
    within the net, that reaches no device's terminal and no pin. A
    terminal is a gate (poly over a channel), a source or drain (diffusion
    with a net), a tap, a resistor's head (its layer touching the
    resistor's body) or a capacitor's plate (its top plate over metal of
    its bottom plate's layer, or that metal under it); a pin reaches the
    shapes of its net on its layer that it overlaps. Such a piece connects
    nothing, and collects charge in processing with nothing to drain it.

    Of the pins of the cells placed in it, `placed`, those of cells drawn
    elsewhere end a piece, as they stand for what those cells hold; the
    others don't, as a child's piece that only its pin ends reaches nothing
    in the child, but a problem names those that a floating piece holds.
    The problems by their words (the crate `connectivity`'s `floating`).
    The terminals are those of the rules of the descriptor that `tech` was
    made from, as every rule that `Tech` reads in Rust is: a change to
    `tech.rules` after reaches none of them, as nothing makes one."""
    return [
        Problem(kind, message)
        for kind, message in _core.connectivity_floating(
            tech._core, shapes, pins, placed
        )
    ]


def notches(
    shapes: list[Shape] | tuple[Shape, ...] | Shapes, tech: Tech
) -> list[Problem]:
    """What `notch_sites` finds of ``shapes``, each as a problem."""
    return [site.problem for site in notch_sites(shapes, tech)]


class NotchSite(NamedTuple):
    """A notch, a gap or a corner meeting that `notch_sites` finds: the
    problem, its layer and net, and where it is, the two shapes that face
    each other across a gap (``shapes``), or the two corners at which the
    net's merged metal meets itself (``points``, the same point where it
    touches itself at a corner)."""

    problem: Problem
    layer: str
    net: str
    shapes: tuple[Shape, ...] = ()
    points: tuple[tuple[int, int], ...] = ()


def notch_sites(
    shapes: list[Shape] | tuple[Shape, ...] | Shapes,
    tech: Tech,
    among: Collection[tuple[str, str]] | None = None,
) -> list[NotchSite]:
    """The notches and gaps that one net's metal leaves narrower than its
    layer's space, on the conductors that cuts join above diffusion and
    poly (`Tech.conductors`): two shapes of one net there that face each
    other along x or along y across a gap under the space, within a common
    extent across it that what is drawn on the layer doesn't all cover.
    DRC's space rule finds it whatever the nets: a notch where the layer
    joins the two elsewhere, a space between them where it doesn't. The
    routing's lowering fills such a gap where its proof takes the two as
    one conductor (decisions/routing.md, "The lowering fills the
    gap between two shapes of one net ..."), so that one here is what no
    fill closed. And where one net's merged metal on the layer meets
    itself corner to corner nearer than the space outside it or the least
    width inside it, a corner gap, a neck or a corner touched at a point,
    as DRC's space and width rules, with a euclidean metric on the merged
    layer, find it (`cornered`). Not the wide metal's space: DRC checks
    that. With ``among``, only those of the nets that it names, each by
    its layer and net, what is drawn on the layer covering a gap as
    before. The crate `connectivity`'s `notch_sites`, which asks
    ``among``, where given, by Python's ``in``, as each of the nets'
    shapes is met."""
    return [
        NotchSite(Problem("notch", message), layer, net, pair, points)
        for message, layer, net, pair, points in _core.connectivity_notch_sites(
            tech._core, shapes, among
        )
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


class Facing(NamedTuple):
    """Two rectangles that face each other along x or along y across a gap
    (`facing_gap`): how far apart, the strip between their facing edges
    within their common extent across them, and that extent."""

    gap: int
    strip: Rect
    across: int


def facing_gap(a: Rect, b: Rect, space: int) -> Facing | None:
    """How far apart `a` and `b` face each other along x or along y, under
    `space`, the strip between their facing edges within their common
    extent across them, and that extent; None where they don't so face
    (geometry.rs's `Rect::facing_gap`, through `_core`, which the routing
    lowering reads too)."""
    found = _core.facing_gap(a, b, space)
    return None if found is None else Facing(*found)


class Cornered(NamedTuple):
    """Where one net's merged metal on a layer meets itself corner to corner
    under a rule (`cornered`): the rule's kind, "width" inside the metal or
    "space" outside it, the distance, and the two corners, its nearest
    points, the same point where the metal touches itself at a corner."""

    kind: str
    distance: float
    first: tuple[int, int]
    second: tuple[int, int]


def cornered(rects: Sequence[Rect], width: int, space: int) -> list[Cornered]:
    """Where the merged metal of ``rects``, one net's on a layer, meets
    itself corner to corner nearer than ``width`` inside it or ``space``
    outside it, as the PDKs' decks find it: their width and space checks,
    with a euclidean metric, on the merged layer, whose edge pairs whose
    projections on each other don't overlap are these, at a corner gap, a
    neck between two concave corners, or a corner that the metal touches at
    a point (decisions/layout_library.md, "Every shape has a net, ..."); a
    pair that faces across a strip is `notches`' facing gap or a width that
    `narrow` reads. In Python's order, each once. The crate `cornered`
    (cornered.rs) finds them, through ledare.layout._core: the checks'
    geometry in exact arithmetic, which cornered_rust_test holds to
    KLayout's answers, recorded (testdata/cornered.txtpb), but on the cases
    where KLayout's arithmetic parts from the exact, which it names; and
    cornered_answers_test holds the record to KLayout. Refused where KLayout, which `finish` ran
    before, refused, in its class and words and in its order: a side past
    its 32 bits, and then a width or a space that it doesn't read as an
    unsigned 32-bit int."""
    return [
        Cornered(kind, distance, first, second)
        for kind, distance, first, second in _core.cornered(rects, width, space)
    ]
