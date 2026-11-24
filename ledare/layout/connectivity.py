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

`check`, `well_nets` and `floating` are the crate `connectivity`
(finish/connectivity.rs), which this module calls through
ledare.layout._core (proposals/layout_in_rust.md, step 3). They take
exactly what they state: `shapes` `Shape`s, `exports` and `pins` `Pin`s,
and `placed` this module's `PlacedPin`s, each of a str instance and port, a
`Pin` and a bool, each of its class itself, not a subclass or another
object with its attributes, and anything else is a TypeError that names
its type. Names are valid Unicode text, as every netlist's are: a lone
surrogate is a UnicodeEncodeError. The rules are those of the descriptor
that `tech` was made from, as `Tech` reads every rule in Rust.
"""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Callable, Collection, Iterable, Sequence
from dataclasses import dataclass
from functools import partial
from itertools import pairwise
from typing import NamedTuple

from ledare.layout import _core
from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect, Transform, covered
from ledare.layout.indexing import Index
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


def _where(shape: Shape) -> str:
    return f"{shape.layer} {shape.rect}"


def check(
    shapes: Iterable[Shape], tech: Tech, exports: Sequence[Pin] = ()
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


def notches(shapes: Iterable[Shape], tech: Tech) -> list[Problem]:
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
    shapes: Iterable[Shape],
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
    before."""
    by_layer: dict[str, list[Shape]] = defaultdict(list)
    conductors = set(tech.conductors)
    for shape in shapes:
        if shape.layer in conductors:
            by_layer[shape.layer].append(shape)
    problems: list[NotchSite] = []
    for layer in tech.conductors:
        on = by_layer.get(layer)
        space = tech.layer(layer).min_space_nm
        if not on or not space:
            continue
        index = Index()
        for i, shape in enumerate(on):
            index.add(i, shape.rect)
        width = tech.layer(layer).min_width_nm
        drawn = partial(_drawn, [shape.rect for shape in on], index)
        nets: dict[str, list[Rect]] = defaultdict(list)
        for i, a in enumerate(on):
            if not a.net or (among is not None and (layer, a.net) not in among):
                continue
            nets[a.net].append(a.rect)
            for j in sorted(index.near(a.rect.grown(space))):
                b = on[j]
                if j <= i or b.net != a.net:
                    continue
                found = facing_gap(a.rect, b.rect, space)
                if found is None or drawn(found.strip):
                    continue
                problems.append(
                    NotchSite(
                        Problem(
                            "notch",
                            f"{a.net} leaves a gap narrower than {layer}'s space, "
                            f"{space / 1000:g} um: {_where(a)} and {_where(b)} "
                            f"face each other {found.gap / 1000:g} um apart, and "
                            f"the metal between them, {found.strip}, isn't all "
                            "drawn, which DRC finds as a notch or a space",
                        ),
                        layer,
                        a.net,
                        shapes=(a, b),
                    )
                )
        for net, rects in sorted(nets.items()):
            for meeting in cornered(rects, width, space):
                rule, least = (
                    ("least width", width)
                    if meeting.kind == "width"
                    else ("space", space)
                )
                problems.append(
                    NotchSite(
                        Problem(
                            "notch",
                            f"{net}'s {layer} meets itself corner to corner "
                            f"{meeting.distance / 1000:.3f} um apart, under "
                            f"{layer}'s {rule}, {least / 1000:g} um, at "
                            f"({_um(meeting.first)}) and ({_um(meeting.second)}) "
                            f"um, which DRC finds as a {meeting.kind}",
                        ),
                        layer,
                        net,
                        points=(meeting.first, meeting.second),
                    )
                )
    return problems


def narrow(
    shapes: Iterable[Shape], metal: Iterable[Shape], tech: Tech
) -> list[Problem]:
    """The shapes of ``shapes`` on a conductor (`Tech.conductors`) that
    stand narrower along x or along y than their layer's least width, where
    the union of the metal of their net on their layer (``metal``) doesn't
    hold them within a band of that width along that axis, on every line
    along it through them (`_held`): a width that DRC finds. A fill
    between two shapes of one net is as narrow along its gap as the gap,
    but the two hold it in a band as wide as they are, and a shape split
    from a wider one is as wide as their union (decisions/routing.md,
    "The lowering fills the gap between two shapes of one net ..."). Only
    the lines along x or y through a shape are read, not a neck that two
    wider shapes make where they overlap: DRC checks those."""
    conductors = set(tech.conductors)
    by: dict[tuple[str, str], list[Rect]] = defaultdict(list)
    for shape in metal:
        if shape.layer in conductors:
            by[shape.layer, shape.net].append(shape.rect)
    problems: list[Problem] = []
    for shape in shapes:
        if shape.layer not in conductors:
            continue
        least = tech.layer(shape.layer).min_width_nm
        r = shape.rect
        mine = by.get((shape.layer, shape.net), [])
        for axis, extent in (("x", r.width), ("y", r.height)):
            if extent >= least or _held(r, mine, axis, least):
                continue
            problems.append(
                Problem(
                    "narrow",
                    f"{shape.net} has {_where(shape)} {extent / 1000:g} um "
                    f"{'wide' if axis == 'x' else 'tall'}, under "
                    f"{shape.layer}'s least width, {least / 1000:g} um, and "
                    "the metal of its net holds it in no band as wide "
                    f"along {axis}, which DRC finds",
                )
            )
            break
    return problems


def unspaced(
    shapes: Iterable[Shape],
    metal: Iterable[Shape],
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
    shape of ``shapes``."""
    metals = set(tech.conductors)
    step = 2000
    bins: dict[tuple[str, int, int], list[Shape]] = defaultdict(list)
    for shape in metal:
        if shape.layer in metals and shape.net:
            r = shape.rect
            for i in range(r.x0 // step, r.x1 // step + 1):
                for j in range(r.y0 // step, r.y1 // step + 1):
                    bins[(shape.layer, i, j)].append(shape)
    problems: list[Problem] = []
    seen: set[tuple[int, int]] = set()
    for shape in shapes:
        layer, r = shape.layer, shape.rect
        if layer not in metals or not shape.net:
            continue
        relaxed = tech.relaxed_space(layer) or 0
        reach = max(tech.space(layer), tech.wide_space(layer, 1 << 40), relaxed)
        near: dict[int, Shape] = {}
        for i in range((r.x0 - reach) // step, (r.x1 + reach) // step + 1):
            for j in range((r.y0 - reach) // step, (r.y1 + reach) // step + 1):
                for other in bins.get((layer, i, j), ()):
                    if other.net != shape.net:
                        near[id(other)] = other
        for key, other in sorted(near.items(), key=lambda item: item[1].rect):
            pair = (min(id(shape), key), max(id(shape), key))
            if pair in seen:
                continue
            seen.add(pair)
            o = other.rect
            dx = max(o.x0 - r.x1, r.x0 - o.x1, 0)
            dy = max(o.y0 - r.y1, r.y0 - o.y1, 0)
            if not dx and not dy:
                continue
            need = max(
                tech.space(layer),
                tech.wide_space(layer, min(r.width, r.height)),
                tech.wide_space(layer, min(o.width, o.height)),
            )
            if relaxed and not (least and least(shape.net, other.net, layer)):
                need = max(need, relaxed)
            if dx * dx + dy * dy < need * need:
                apart = math.sqrt(dx * dx + dy * dy)
                problems.append(
                    Problem(
                        "unspaced",
                        f"{shape.net}'s {_where(shape)} and {other.net}'s "
                        f"{_where(other)} stand {apart / 1000:.3f} um apart, "
                        f"under the {need / 1000:g} um at which the layout "
                        "draws two nets' metal apart there",
                    )
                )
    return problems


def _held(r: Rect, metal: Sequence[Rect], axis: str, least: int) -> bool:
    """Whether the union of ``metal`` holds ``r`` within a band ``least``
    wide along ``axis``, on every line along it through ``r``: on each, the
    metal covers a stretch at least that long that holds ``r``'s."""
    if axis == "y":
        r, metal = _flipped(r), [_flipped(m) for m in metal]
    reach = Rect(r.x1 - least, r.y0, r.x0 + least, r.y1)
    near = [m for m in metal if m.overlaps(reach)]
    xs = sorted(
        {e for m in near for e in (m.x0, m.x1) if reach.x0 < e < reach.x1}
        | {reach.x0, reach.x1}
    )
    ys = sorted(
        {e for m in near for e in (m.y0, m.y1) if r.y0 < e < r.y1} | {r.y0, r.y1}
    )
    # Between two of `ys`, the metal is the same on every line along x, so
    # one stretch holds for all of them; and between two of `xs`, a slab is
    # covered all or not at all.
    for y0, y1 in pairwise(ys):

        def full(x0: int, x1: int, y0: int = y0, y1: int = y1) -> bool:
            slab = Rect(x0, y0, x1, y1)
            return covered(slab, [m for m in near if m.overlaps(slab)])

        left = r.x0
        for x in reversed([x for x in xs if x < r.x0]):
            if not full(x, left):
                break
            left = x
        right = r.x1
        for x in [x for x in xs if x > r.x1]:
            if not full(right, x):
                break
            right = x
        if right - left < least:
            return False
    return True


def _flipped(r: Rect) -> Rect:
    """``r`` mirrored about the line x = y, its x and y swapped."""
    return Rect(r.y0, r.x0, r.y1, r.x1)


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


def _drawn(rects: Sequence[Rect], index: Index, region: Rect) -> bool:
    """Whether ``rects``, which ``index`` holds by their places, cover
    ``region``."""
    near = [rects[k] for k in sorted(index.near(region))]
    return covered(region, [r for r in near if r.overlaps(region)])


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
    (cornered.rs) finds them, through ledare.layout._core: KLayout's
    checks copied, which cornered_rust_test holds to KLayout's answers,
    recorded (testdata/cornered.txtpb), and cornered_answers_test holds
    the record to KLayout. Refused where KLayout, which `finish` ran
    before, refused, in its class and words and in its order: a side past
    its 32 bits, and then a width or a space that it doesn't read as an
    unsigned 32-bit int."""
    return [
        Cornered(kind, distance, first, second)
        for kind, distance, first, second in _core.cornered(rects, width, space)
    ]


def _um(point: tuple[int, int]) -> str:
    """``point`` in um."""
    return f"{point[0] / 1000:g}, {point[1] / 1000:g}"
