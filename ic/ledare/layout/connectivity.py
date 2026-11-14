"""Checks that a layout's shapes connect as their nets say.

Every shape on a conductor belongs to a net. Shapes on one layer that touch
are connected, and a cut (contact or via) connects the conductors it
overlaps. `check` finds shorts (connected shapes of different nets) and
opens (a net in pieces) in milliseconds, with the nets' names and where they
are, before DRC and LVS run. It knows nothing of devices: on diffusion, a
shape without a net is a transistor's channel, and connects nothing. Taps
tie the n-well they are in, or the substrate, to their net, so each n-well
and the substrate must have taps of one net.

`floating` finds the floating conductors of a cell: the pieces of a net
that reach no device's terminal and no pin of the cell, which connect
nothing (decisions/verification.md, "No conductor floats").

`notches` finds where one net's metal leaves a notch or a gap narrower
than its layer's space, which DRC's space rule finds whatever the nets
(decisions/layout_library.md, "Every shape has a net, ...").

`narrow` and `unspaced` find what `finish` doesn't read, of shapes that a
drawer made: metal narrower than its layer's least width, and metal nearer
another net's than the layout draws two nets' metal apart.
"""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Callable, Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from functools import partial
from itertools import pairwise
from typing import NamedTuple

import klayout.db as kdb

from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect, Transform, covered, regions
from ic.ledare.layout.tech import Tech

# The size of the squares the index sorts shapes into, in nm.
_BUCKET = 2000

# Layers whose shapes without a net are transistor channels.
_CHANNEL_LAYERS = ("diff",)

# The layers that say which well or substrate a tap ties: the n-well, and
# the implants of n-taps and p-taps.
_WELL_LAYERS = ("nwell", "nplus", "pplus")


class _Index:
    """Shapes by the squares of a grid they overlap."""

    def __init__(self) -> None:
        self._buckets: dict[tuple[int, int], list[int]] = defaultdict(list)

    @staticmethod
    def _squares(rect: Rect) -> Iterator[tuple[int, int]]:
        for i in range(rect.x0 // _BUCKET, rect.x1 // _BUCKET + 1):
            for j in range(rect.y0 // _BUCKET, rect.y1 // _BUCKET + 1):
                yield i, j

    def add(self, index: int, rect: Rect) -> None:
        for square in self._squares(rect):
            self._buckets[square].append(index)

    def near(self, rect: Rect) -> set[int]:
        found: set[int] = set()
        for square in self._squares(rect):
            found.update(self._buckets.get(square, ()))
        return found


class _Sets:
    """Union-find over shape indices."""

    def __init__(self, count: int) -> None:
        self._parent = list(range(count))

    def find(self, i: int) -> int:
        while self._parent[i] != i:
            self._parent[i] = self._parent[self._parent[i]]
            i = self._parent[i]
        return i

    def union(self, a: int, b: int) -> None:
        a, b = self.find(a), self.find(b)
        if a != b:
            self._parent[max(a, b)] = min(a, b)


@dataclass(frozen=True)
class Problem:
    """A short, an open, a stray shape or a floating piece of a net,
    described for a person."""

    # "short", "open", "shape", "floating", "notch", "narrow" or "unspaced"
    kind: str
    message: str


def _where(shape: Shape) -> str:
    return f"{shape.layer} {shape.rect}"


def check(shapes: Iterable[Shape], tech: Tech) -> list[Problem]:
    """The shorts, opens and unconnected cuts among `shapes`."""
    conductors: list[Shape] = []
    problems: list[Problem] = []
    cuts: list[Shape] = []
    wells: dict[str, list[Rect]] = defaultdict(list)
    for shape in shapes:
        if shape.layer in _WELL_LAYERS:
            wells[shape.layer].append(shape.rect)
        cut = tech.is_cut(shape.layer)
        if not cut and not tech.is_conductor(shape.layer):
            continue
        if not shape.net:
            if shape.layer not in _CHANNEL_LAYERS:
                problems.append(Problem("shape", f"{_where(shape)} has no net"))
            continue
        (cuts if cut else conductors).append(shape)
    everything = conductors + cuts
    sets = _Sets(len(everything))
    indices: dict[str, _Index] = defaultdict(_Index)
    for i, shape in enumerate(conductors):
        indices[shape.layer].add(i, shape.rect)
    # The first pair of touching shapes of different nets, for each pair of
    # nets: where a short is.
    contacts: dict[frozenset[str], tuple[Shape, Shape]] = {}

    def join(i: int, j: int) -> None:
        a, b = everything[i], everything[j]
        if a.net != b.net:
            contacts.setdefault(frozenset((a.net, b.net)), (a, b))
        sets.union(i, j)

    for i, shape in enumerate(conductors):
        for j in indices[shape.layer].near(shape.rect):
            if j > i and shape.rect.touches(conductors[j].rect):
                join(i, j)
    for k, cut in enumerate(cuts):
        i = len(conductors) + k
        joined: set[str] = set()
        for layer in tech.connects(cut.layer):
            for j in indices[layer].near(cut.rect):
                if cut.rect.overlaps(conductors[j].rect):
                    join(i, j)
                    joined.add(layer)
        if len(joined) < 2:
            problems.append(
                Problem(
                    "shape",
                    f"{_where(cut)} ({cut.net}) joins "
                    f"{', '.join(sorted(joined)) or 'nothing'}, not two conductors",
                )
            )
    # Nets by component, and components by net.
    nets_of: dict[int, set[str]] = defaultdict(set)
    pieces: dict[str, dict[int, Shape]] = defaultdict(dict)
    for i, shape in enumerate(everything):
        root = sets.find(i)
        nets_of[root].add(shape.net)
        pieces[shape.net].setdefault(root, shape)
    reported: set[frozenset[str]] = set()
    for nets in nets_of.values():
        if len(nets) < 2:
            continue
        ordered = sorted(nets)
        for a_index, a in enumerate(ordered):
            for b in ordered[a_index + 1 :]:
                pair = frozenset((a, b))
                if pair in contacts and pair not in reported:
                    reported.add(pair)
                    x, y = contacts[pair]
                    problems.append(
                        Problem(
                            "short",
                            f"{a} and {b} are shorted: {_where(x)} ({x.net}) "
                            f"touches {_where(y)} ({y.net})",
                        )
                    )
        if not any(frozenset(p) in reported for p in _pairs(ordered)):
            problems.append(
                Problem("short", f"{', '.join(ordered)} are shorted together")
            )
    for net in sorted(pieces):
        parts = pieces[net]
        if len(parts) > 1:
            examples = "; ".join(_where(s) for s in list(parts.values())[:4])
            problems.append(
                Problem(
                    "open",
                    f"{net} is in {len(parts)} unconnected pieces, e.g. at {examples}",
                )
            )
    return problems + _ties(conductors, wells)


def _ties(conductors: list[Shape], wells: Mapping[str, list[Rect]]) -> list[Problem]:
    """Shorts through n-wells and the substrate: an n-tap ties the n-well it
    is in to its net, and a p-tap outside n-wells the substrate (Ledare
    draws no isolated p-wells), so taps of two nets in one of them short
    the nets. `wells` are the shapes of `_WELL_LAYERS`, by layer."""
    nwells = wells.get("nwell", [])
    # Each n-well's region, by its first n-well.
    region = [0] * len(nwells)
    for group in regions(nwells):
        for i in group:
            region[i] = group[0]
    # The first tap of each net, by n-well (-1 for the substrate).
    taps: dict[int, dict[str, Shape]] = defaultdict(dict)
    for tap in conductors:
        if tap.layer != "tap":
            continue
        inside = [i for i, well in enumerate(nwells) if well.overlaps(tap.rect)]
        implant = "nplus" if inside else "pplus"
        if any(rect.overlaps(tap.rect) for rect in wells.get(implant, [])):
            taps[region[inside[0]] if inside else -1].setdefault(tap.net, tap)
    problems = []
    for well, first in sorted(taps.items()):
        if len(first) > 1:
            nets = sorted(first)
            where = "the substrate" if well < 0 else f"the n-well at {nwells[well]}"
            examples = "; ".join(f"{_where(first[net])} ({net})" for net in nets[:4])
            problems.append(
                Problem(
                    "short",
                    f"{', '.join(nets[:-1])} and {nets[-1]} are shorted through "
                    f"{where}, which taps tie to each: {examples}",
                )
            )
    return problems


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
    in the child, but a problem names those that a floating piece holds."""
    rules = tech.rules
    heads = {r.head for r in rules.resistors}
    bodies = {r.body for r in rules.resistors}
    # Each capacitor's top plate's layer, and its bottom plate's: a top
    # plate is one over metal of the bottom plate's layer, and that metal
    # under it is the bottom plate.
    under: dict[str, set[str]] = defaultdict(set)
    over: dict[str, set[str]] = defaultdict(set)
    for c in rules.capacitors:
        under[c.plate].add(c.bottom)
        over[c.bottom].add(c.plate)
    conductors: list[Shape] = []
    cuts: list[Shape] = []
    # What makes a terminal of a conductor that touches or overlaps it,
    # with nets or without: channels, resistors' bodies, and the plates of
    # capacitors, top and bottom.
    marks: dict[str, list[Rect]] = defaultdict(list)
    for shape in shapes:
        if shape.layer in bodies or (shape.layer in _CHANNEL_LAYERS and not shape.net):
            marks[shape.layer].append(shape.rect)
        if not shape.net:
            continue
        if tech.is_cut(shape.layer):
            cuts.append(shape)
        elif tech.is_conductor(shape.layer):
            conductors.append(shape)
            if shape.layer in under or shape.layer in over:
                marks[shape.layer].append(shape.rect)
    marked: dict[str, _Index] = defaultdict(_Index)
    for layer, rects in marks.items():
        for i, rect in enumerate(rects):
            marked[layer].add(i, rect)
    pinned: dict[tuple[str, str], list[Rect]] = defaultdict(list)
    for pin in pins:
        pinned[pin.net, pin.layer].append(pin.rect)
    named: dict[tuple[str, str], list[PlacedPin]] = defaultdict(list)
    for placed_pin in placed:
        pin = placed_pin.pin
        if placed_pin.elsewhere:
            pinned[pin.net, pin.layer].append(pin.rect)
        else:
            named[pin.net, pin.layer].append(placed_pin)

    def near(layers: Iterable[str], rect: Rect) -> Iterator[Rect]:
        for layer in layers:
            for i in marked[layer].near(rect):
                yield marks[layer][i]

    def terminal(shape: Shape) -> bool:
        layer, rect = shape.layer, shape.rect
        if layer in ("diff", "tap"):
            return True
        if layer == "poly" and any(
            rect.overlaps(c) for c in near(_CHANNEL_LAYERS, rect)
        ):
            return True
        if layer in heads and any(rect.touches(b) for b in near(bodies, rect)):
            return True
        if any(rect.overlaps(b) for b in near(under.get(layer, ()), rect)):
            return True
        if any(rect.overlaps(p) for p in near(over.get(layer, ()), rect)):
            return True
        return any(rect.overlaps(p) for p in pinned.get((shape.net, layer), ()))

    everything = conductors + cuts
    sets = _Sets(len(everything))
    indices: dict[str, _Index] = defaultdict(_Index)
    for i, shape in enumerate(conductors):
        indices[shape.layer].add(i, shape.rect)
    for i, shape in enumerate(conductors):
        for j in indices[shape.layer].near(shape.rect):
            other = conductors[j]
            if j > i and other.net == shape.net and shape.rect.touches(other.rect):
                sets.union(i, j)
    for k, cut in enumerate(cuts):
        for layer in tech.connects(cut.layer):
            for j in indices[layer].near(cut.rect):
                other = conductors[j]
                if other.net == cut.net and cut.rect.overlaps(other.rect):
                    sets.union(len(conductors) + k, j)
    pieces: dict[int, list[Shape]] = defaultdict(list)
    reached: set[int] = set()
    for i, shape in enumerate(everything):
        root = sets.find(i)
        pieces[root].append(shape)
        if i < len(conductors) and terminal(shape):
            reached.add(root)
    problems = []
    for root, piece in pieces.items():
        if root in reached:
            continue
        net = piece[0].net
        if len(piece) == 1:
            where = f"{_where(piece[0])} reaches"
        else:
            *others, last = sorted({s.layer for s in piece})
            layers = f"{', '.join(others)} and {last}" if others else last
            where = (
                f"{len(piece)} shapes on {layers} within "
                f"{Rect.bounding(s.rect for s in piece)}, e.g. "
                f"{_where(piece[0])}, reach"
            )
        children = sorted(
            {
                (p.instance, p.port)
                for s in piece
                for p in named.get((s.net, s.layer), ())
                if s.rect.overlaps(p.pin.rect)
            }
        )
        held = "".join(
            f"; it holds {instance}'s pin of {port}, which reaches nothing in "
            f"{instance} and so ends no piece here: connect {net} to a "
            "terminal, or delete the pin"
            for instance, port in children
        )
        problems.append(
            Problem(
                "floating",
                f"a piece of net {net} floats: {where} no gate, diffusion, tap, "
                f"resistor head, capacitor plate or pin{held}",
            )
        )
    return sorted(problems, key=lambda p: p.message)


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
    one conductor (decisions/authored_routing.md, "The lowering fills the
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
        index = _Index()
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
    from a wider one is as wide as their union (decisions/authored_routing.md,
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
    extent across them, and that extent; None where they don't so face."""
    across_y = (max(a.y0, b.y0), min(a.y1, b.y1))
    across_x = (max(a.x0, b.x0), min(a.x1, b.x1))
    if across_y[1] > across_y[0]:
        left, right = (a, b) if a.x0 <= b.x0 else (b, a)
        gap = right.x0 - left.x1
        if 0 < gap < space:
            return Facing(
                gap,
                Rect(left.x1, across_y[0], right.x0, across_y[1]),
                across_y[1] - across_y[0],
            )
    if across_x[1] > across_x[0]:
        low, high = (a, b) if a.y0 <= b.y0 else (b, a)
        gap = high.y0 - low.y1
        if 0 < gap < space:
            return Facing(
                gap,
                Rect(across_x[0], low.y1, across_x[1], high.y0),
                across_x[1] - across_x[0],
            )
    return None


def _drawn(rects: Sequence[Rect], index: _Index, region: Rect) -> bool:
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
    with a euclidean metric, on the merged layer, KLayout's own, whose edge
    pairs whose projections on each other don't overlap are these, at a
    corner gap, a neck between two concave corners, or a corner that the
    metal touches at a point (decisions/layout_library.md, "Every shape has
    a net, ..."); a pair that faces across a strip is `notches`' facing gap
    or a width that `narrow` reads. One thread: KLayout's checks of a flat
    region run on the calling thread alone."""
    region = kdb.Region()
    for r in rects:
        region.insert(kdb.Box(r.x0, r.y0, r.x1, r.y1))
    found: set[Cornered] = set()
    for kind, pairs in (
        ("width", region.width_check(width, False, kdb.Metrics.Euclidian)),
        ("space", region.space_check(space, False, kdb.Metrics.Euclidian)),
    ):
        for pair in pairs.each():
            a, b = pair.first, pair.second
            if _projected(a, b) > 0:
                continue
            p, q = min(
                ((p, q) for p in (a.p1, a.p2) for q in (b.p1, b.p2)),
                key=lambda pq: (pq[0].x - pq[1].x) ** 2 + (pq[0].y - pq[1].y) ** 2,
            )
            first, second = sorted(((p.x, p.y), (q.x, q.y)))
            # The square root of the exact square, correctly rounded, as
            # IEEE 754 requires of every platform's sqrt and as the crate
            # `cornered` computes it: `** 0.5` is libm's pow, which needn't
            # round correctly and differs between libms.
            distance = math.sqrt((p.x - q.x) ** 2 + (p.y - q.y) ** 2)
            found.add(Cornered(kind, distance, first, second))
    return sorted(found)


def _projected(a: kdb.Edge, b: kdb.Edge) -> int:
    """How far two parallel axis-aligned edges overlap, projected on each
    other: 0 where they don't, or meet at a point."""
    if a.p1.y == a.p2.y and b.p1.y == b.p2.y:
        low, high = sorted((a.p1.x, a.p2.x)), sorted((b.p1.x, b.p2.x))
    elif a.p1.x == a.p2.x and b.p1.x == b.p2.x:
        low, high = sorted((a.p1.y, a.p2.y)), sorted((b.p1.y, b.p2.y))
    else:
        return 0
    return max(0, min(low[1], high[1]) - max(low[0], high[0]))


def _pairs(items: list[str]) -> Iterator[tuple[str, str]]:
    for i, a in enumerate(items):
        for b in items[i + 1 :]:
            yield a, b


def _um(point: tuple[int, int]) -> str:
    """``point`` in um."""
    return f"{point[0] / 1000:g}, {point[1] / 1000:g}"
