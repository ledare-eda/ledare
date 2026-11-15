"""An open choice, the orders that a picture leaves open
(decisions/authored_routing.md, "A picture's layout completes its orders
in the lowering's solve, ..."): the orders that the layout states, the
candidates in the discovery problem, the options that the order
completion takes by the rule that the request names, the IR's unless a
test perturbs it (`order_options`, `RULES`), and their rows and terms in
the solve."""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from functools import partial
from types import MappingProxyType

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph, Pin, Segment
from ic.ledare.layout.routing.lowering import proofs, spacings
from ic.ledare.layout.routing.lowering.constraints import (
    Constraints,
    Difference,
    in_64_bits,
)
from ic.ledare.layout.routing.lowering.graph_order import UNHELD, Places, holder
from ic.ledare.layout.routing.lowering.graph_rows import OrderSpaces, order_differences
from ic.ledare.layout.routing.lowering.metric import ConstraintError, Row
from ic.ledare.layout.routing.lowering.placing import Footprint, at, static_width
from ic.ledare.layout.routing.lowering.proofs import facing, one_conductor, proven
from ic.ledare.layout.routing.lowering.request import Request, Rule
from ic.ledare.layout.routing.lowering.results import (
    Candidates,
    Clusters,
    Joined,
    Lack,
)
from ic.ledare.layout.routing.lowering.rows import Object
from ic.ledare.layout.routing.lowering.spacings import Asked, SpacesAsked
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.spacing import layer_space
from ic.ledare.layout.statements import Ordered
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class Opened:
    """The orders that a picture leaves open, as the solve takes them
    (`_open_orders`): ``stated``, each a pair's one relation, or the one of
    several that holds wherever the coordinates stand; ``choices``, each
    pair's relations by their binaries, in the order that the completion's
    rule gives them (`Completion`), which the tie takes first; and the rows
    that hold each relation where its binary is 1."""

    stated: tuple[SpatialOrder, ...] = ()
    choices: tuple[tuple[tuple[str, SpatialOrder], ...], ...] = ()
    rows: tuple[Row, ...] = ()
    # Each order that the layout states, with the order by which the solve
    # holds it (`_held_open`): its pair's relation of its side and layers
    # where the completion holds it so, a choice's or a stated one, else the
    # stated order itself; None where the pass leaves its pair open.
    held: tuple[tuple[SpatialOrder, SpatialOrder | None], ...] = ()

    @property
    def binaries(self) -> list[str]:
        return [z for options in self.choices for z, _ in options]

    def chosen(self, decided: Mapping[str, int]) -> tuple[SpatialOrder, ...]:
        """The stated orders, and of each choice the relation whose binary
        ``decided`` sets."""
        return (
            *self.stated,
            *(
                next((o for z, o in options if decided.get(z, 0) > 0), options[0][1])
                for options in self.choices
            ),
        )


def _every_relation(first: str, second: str) -> tuple[SpatialOrder, ...]:
    """The IR's rule: every relation that keeps ``first`` and ``second``
    apart, by line before left to right; by line ``first``, the earlier in
    the graph's order, above ``second`` first, left to right ``first``
    left of ``second`` first (decisions/authored_routing.md, "A picture's
    layout completes its orders in the lowering's solve, ...")."""
    return tuple(
        SpatialOrder(direction, items, _completed(direction, items))
        for direction, senses in (
            ("bottom_to_top", ((second, first), (first, second))),
            ("left_to_right", ((first, second), (second, first))),
        )
        for items in senses
    )


def _completed(direction: str, items: tuple[str, ...]) -> str:
    """The name of a completed order of ``items`` along ``direction``, as
    the layout reports it: ``completed: a below b``, ``completed: a left of
    b``."""
    word = "left of" if direction == "left_to_right" else "below"
    return f"completed: {items[0]} {word} {items[1]}"


@dataclass(frozen=True)
class Completion:
    """The rule by which the solve completes the orders that a picture
    leaves open (decisions/authored_routing.md, "A picture's layout
    completes its orders in the lowering's solve, ..."): ``offered``, of
    two objects that the proof lacks an order between, the earlier in the
    graph's order first, the relations that the solve may take, each an
    order of the two, in the order in which a choice's tie takes them
    ("The lowering's objective is lexicographic: ...")."""

    offered: Callable[[str, str], tuple[SpatialOrder, ...]]


# The completion's rule, the IR's: every relation, none preferred, by line
# first.
COMPLETION = Completion(_every_relation)


def _reversed(first: str, second: str) -> tuple[SpatialOrder, ...]:
    """The IR's rule with the relations of ``first`` and ``second``
    reversed, so that a choice's tie takes them the other way round."""
    return _every_relation(first, second)[::-1]


# The rules that a request may name (`Request.completion`): the IR's, and
# the IR's reversed, under which ic/framework_tests's soundness test lowers
# the blocks' layouts and requires each to draw and finish as it does under
# the IR's (decisions/authored_routing.md, "The separation proof holds
# whatever the solve prefers, ...").
RULES: Mapping[Rule, Completion] = MappingProxyType(
    {"rule": COMPLETION, "reversed": Completion(_reversed)}
)


def ordered(order: SpatialOrder) -> Ordered:
    """``order``, of two objects, as `order` states it."""
    first, second = order.items
    relation = {
        "left_to_right": "left of",
        "bottom_to_top": "below",
        "top_to_bottom": "above",
    }[order.direction]
    return Ordered(first, second, relation, tuple(order.layers))


def stated_orders(
    request: Request, graph: Graph, objects: Mapping[str, Object]
) -> tuple[Graph, tuple[Ordered, ...]]:
    """``graph`` with the orders that the layout states (`order`) between
    two of its objects, or its native objects, among its orders; and those
    statements, which `Layout.finish` refuses where no lowering held them."""
    names = {
        *(n.name for n in graph.nodes),
        *(s.name for s in graph.segments),
        *objects,
    }
    used = tuple(
        s
        for s in request.stated
        if isinstance(s, Ordered) and s.first in names and s.second in names
    )
    stated = tuple(map(_spatial, used))
    return (replace(graph, orders=(*graph.orders, *stated)) if stated else graph), used


def _spatial(s: Ordered) -> SpatialOrder:
    """An order that the layout states (`order`) as the graph holds it, the
    inverse of `ordered`."""
    return SpatialOrder(
        "left_to_right" if s.relation in ("left of", "right of") else "bottom_to_top",
        (s.first, s.second)
        if s.relation in ("left of", "below")
        else (s.second, s.first),
        layers=s.layers,
    )


def held_orders(
    request: Request, graph: Graph, completing: bool = True
) -> tuple[SpatialOrder, ...]:
    """The orders of ``graph`` that the layout states (`order`), which a
    picture's open orders hold at their stated side (`_held_open`): where
    the lowering completes the orders (``completing``), all of them; where
    it draws the orders that a pass completed, those that a completed order
    holds, its side and its layers alike, as the pass held them."""
    stated = {_spatial(s) for s in request.stated if isinstance(s, Ordered)}
    found = tuple(o for o in graph.orders if o in stated)
    if completing:
        return found
    completed = {_side(o) for o in graph.orders if o.own}
    return tuple(o for o in found if _side(o) in completed)


def _side(
    order: SpatialOrder,
) -> tuple[frozenset[str], str, tuple[tuple[str, str], ...], frozenset[str]]:
    """An order's pair, axis and side, however its direction is spelt, and
    the layers that it keeps the two apart on, none every layer."""
    return frozenset(order.items), order.axis, order.edges(), frozenset(order.layers)


def _held_open(
    opened: Opened,
    held: Sequence[SpatialOrder],
    forced: Sequence[SpatialOrder],
    pairs: Sequence[tuple[SpatialOrder, ...]],
    constraints: Constraints,
    spaces: OrderSpaces,
) -> Opened:
    """``opened`` with the orders that the layout states (``held``) held at
    their stated side, as the contract's whole choices are pinned
    (decisions/authored_routing.md, "The lowering's input, the IR and the
    statements, ..."): the open orders were found and resolved without
    them, so that none proves a pair apart that the open orders take an
    order for; a choice's other relations barred from the solve, as
    `every_way` bars a room's, and the others stated after them all
    (`_holding_orders`); with, of each, the order by which the solve holds
    it (`Opened.held`)."""
    rows, late, holding = _holding_orders(opened, held, forced, pairs)
    state_held(late, constraints, spaces)
    return replace(
        opened,
        stated=(*opened.stated, *late),
        rows=(*opened.rows, *rows),
        held=tuple(zip(held, holding, strict=True)),
    )


def held_as_drawn(
    held: Sequence[tuple[SpatialOrder, SpatialOrder | None]],
) -> tuple[SpatialOrder, ...]:
    """Of each order that the layout states, with the order by which a
    completing pass's solve holds it (`Opened.held`), the order by which the
    draw pass holds it: the completion's relation where it is the same
    order, its pair, side and layers alike (`_side`), as `held_orders`
    finds it in the draw pass, which keeps a wire's own shapes apart and not
    its ends' pads; else the stated order on its own, as the draw pass
    states one that no completed order holds. The room's single-cut pass
    states these (`state_held`)."""
    return tuple(
        found if found is not None and _side(found) == _side(order) else order
        for order, found in held
    )


def state_held(
    orders: Sequence[SpatialOrder], constraints: Constraints, spaces: OrderSpaces
) -> None:
    """``orders`` stated in ``constraints``, each named by its label or its
    name (`labelled`), as the completion states the orders that the layout
    states on their own (`_held_open`), and as the room's single-cut pass
    states the orders by which its pass held them (`Opened.held`)."""
    for order in orders:
        for difference in order_differences(spaces, order, order.labelled(0)):
            constraints.add(*difference)


def _holding_orders(
    opened: Opened,
    held: Sequence[SpatialOrder],
    forced: Sequence[SpatialOrder],
    pairs: Sequence[tuple[SpatialOrder, ...]],
) -> tuple[list[Row], list[SpatialOrder], list[SpatialOrder | None]]:
    """How the orders that the layout states (``held``) are held among the
    open orders (``opened``, of the candidates ``forced`` and ``pairs``):
    the rows that bar the other relations of a pair's choice where one of
    them is the stated order, its side and its layers alike (`_side`); and
    the stated orders that stand on their own, after them all: one whose
    side and layers its pair's choice doesn't offer, whose pair resolves to
    another relation or scope, or that holds no pair of the picture's. A
    pair that the pass leaves open, or that the differences rule out, is
    left as it is open. A choice, and the relation that a pair resolves to,
    are found by any of the pair's relations' pairs, which along a straight
    run name the run's end that faces the other object, and across it the
    run's first segment (`_facing_end`). And the order by which the solve
    holds each (`Opened.held`): the relation of the choice that the rows
    leave it, the pair's stated relation that holds it, or the stated
    order on its own; None where the pair is left open."""
    found = {frozenset(o.items) for o in forced} | {
        frozenset(o.items) for options in pairs for o in options
    }
    stated = {frozenset(o.items): o for o in opened.stated}
    resolved = set(opened.stated)
    for options in pairs:
        taken = next((o for o in options if o in resolved), None)
        if taken is None:
            continue
        for o in options:
            stated.setdefault(frozenset(o.items), taken)
    choices = {frozenset(o.items): c for c in opened.choices for _, o in c}
    rows: list[Row] = []
    late: list[SpatialOrder] = []
    holding: list[SpatialOrder | None] = []
    for own in held:
        pair = frozenset(own.items)
        options = choices.get(pair, ())
        barred = [z for z, o in options if _side(o) != _side(own)]
        if len(barred) < len(options):
            why = f"{own.labelled(0)}: stated {ordered(own).relation}"
            rows += [Row(((z, 1),), 0, 0, why, tuple(own.items)) for z in barred]
            holding.append(next(o for _, o in options if _side(o) == _side(own)))
        elif (
            options
            or pair not in found
            or (pair in stated and _side(stated[pair]) != _side(own))
        ):
            late.append(own)
            holding.append(own)
        else:
            holding.append(stated.get(pair))
    return rows, late, holding


def _run_images(
    image: Mapping[str, str],
    run_of: Mapping[str, str],
    members: Mapping[str, Sequence[str]],
) -> dict[str, str]:
    """Of each object that ``image`` maps, its image, a straight run of
    several segments by its first (``run_of``, each run's segments
    ``members``): an object outside the runs onto one outside them, and a
    run onto the run whose segments are the images of its own, each
    segment of either the image of one of the other's. A run that
    ``image`` maps only in part, its ends unmatched, or onto parts of
    several runs or of none, has no image: it may keep apart from an
    object by relations that its counterpart can't, so holding their
    choices alike could leave the solve none."""
    imaged = {n: m for n, m in image.items() if n not in run_of and m not in run_of}

    def onto(names: Sequence[str]) -> str | None:
        mapped = {image.get(n) for n in names}
        if None in mapped:
            return None
        others = {run_of.get(m) for m in mapped if m is not None}
        if len(others) != 1:
            return None
        (other,) = others
        if other is None or mapped != set(members[other]):
            return None
        return other

    for first, names in members.items():
        other = onto(names)
        if other is not None and onto(members[other]) == first:
            imaged[first] = other
    return imaged


def _order_terms(
    opened: Opened,
    graph: Graph,
    places: Places,
    runs: Sequence[tuple[Segment, ...]] = (),
) -> tuple[list[Row], list[str]]:
    """The objective's terms of ``opened``'s choices, which prefer no
    relation: the graph's order, each choice's first option first, each
    choice by its two items' places, a choice and its images under the
    graph's correspondences once, its images' binaries held to its own
    relation by relation (decisions/authored_routing.md, "The lowering's
    objective is lexicographic: ..."). A straight run of several segments
    (``runs``, the graph's) is one object here, by its first segment, as
    the candidates read it, whichever end a relation names (`_facing_end`);
    its image is a run only where the correspondence maps the whole run
    onto a whole run, each segment of either the image of one of the
    other's (`_run_images`), and a run that it maps in part, or onto parts
    of several, has none, so that its choices stay apart from any other's.
    The rows that hold the images alike, and the ties."""
    by_ends = {frozenset((s.start, s.end)): s.name for s in graph.segments}
    # Each segment of a run of several, by the run's first.
    run_of = {s.name: run[0].name for run in runs if len(run) > 1 for s in run}
    members: dict[str, list[str]] = {}
    for name, first in run_of.items():
        members.setdefault(first, []).append(name)
    images: list[tuple[dict[str, str], str]] = []
    for c in graph.correspondences:
        image = {a: b for a, b in c.pairs} | {b: a for a, b in c.pairs}
        for s in graph.segments:
            if s.start in image and s.end in image:
                found = by_ends.get(frozenset((image[s.start], image[s.end])))
                if found is not None:
                    image[s.name] = found
        images.append((_run_images(image, run_of, members), c.transform))

    def key(options: Sequence[tuple[str, SpatialOrder]]) -> list[tuple[object, ...]]:
        return sorted(places.of(item) for item in options[0][1].items)

    def objects(order: SpatialOrder) -> tuple[str, ...]:
        return tuple(run_of.get(i, i) for i in order.items)

    choices = sorted(opened.choices, key=key)
    at = {frozenset(objects(options[0][1])): k for k, options in enumerate(choices)}
    parent = list(range(len(choices)))

    def find(k: int) -> int:
        while parent[k] != k:
            parent[k] = parent[parent[k]]
            k = parent[k]
        return k

    rows: list[Row] = []
    for k, options in enumerate(choices):
        for image, transform in images:
            items = options[0][1].items
            pair = objects(options[0][1])
            if not all(i in image for i in pair):
                continue
            other = at.get(frozenset(image[i] for i in pair))
            if other is None:
                continue
            pairs = _imaged(
                [(z, replace(o, items=objects(o))) for z, o in options],
                [(w, replace(u, items=objects(u))) for w, u in choices[other]],
                image,
                transform,
            )
            a, b = find(k), find(other)
            if pairs is None or a == b:
                continue
            parent[max(a, b)] = min(a, b)
            rows += [
                Row(
                    ((z, 1), (w, -1)),
                    0,
                    0,
                    f"the orders of {' and '.join(items)}: as their images' "
                    "under the picture's symmetry",
                    tuple(items),
                )
                for z, w in pairs
            ]
    ties: list[str] = []
    for k, options in enumerate(choices):
        if find(k) == k:
            # The last option's binary first: each held as low as it can
            # be in turn, the choice takes the first option that the terms
            # before allow, then the second, and so on.
            ties += [z for z, _ in options[:0:-1]]
    return rows, ties


def _imaged(
    own: Sequence[tuple[str, SpatialOrder]],
    other: Sequence[tuple[str, SpatialOrder]],
    image: Mapping[str, str],
    transform: str,
) -> list[tuple[str, str]] | None:
    """Each of ``own``'s options' binaries with its image's of ``other``,
    the choice of the pair's image under a correspondence (``image``, by
    ``transform``): of the same direction, and where ``other`` offers both
    senses of it, the one that the transform turns the option into, a
    mirror about x reversing an order left to right, one about y an order
    by line, a half turn both; None where the two don't offer alike."""
    if len(own) != len(other):
        return None
    flips = {
        "left_to_right": transform in ("mirror_x", "half_turn"),
        "bottom_to_top": transform in ("mirror_y", "half_turn"),
        "top_to_bottom": transform in ("mirror_y", "half_turn"),
    }
    pairs: list[tuple[str, str]] = []
    for z, o in own:
        alike = [(w, u) for w, u in other if u.direction == o.direction]
        if len(alike) > 1:
            first, second = (image[i] for i in o.items)
            sense = (second, first) if flips[o.direction] else (first, second)
            alike = [(w, u) for w, u in alike if u.items == sense]
        if len(alike) != 1:
            return None
        pairs.append((z, alike[0][0]))
    return pairs


def _open_orders(
    constraints: Constraints,
    forced: Sequence[SpatialOrder],
    pairs: Sequence[tuple[SpatialOrder, ...]],
    differences: Callable[[SpatialOrder], list[Difference]],
    big: int,
    *,
    choose: bool,
) -> Opened:
    """The orders of `_order_candidates`' pairs in ``constraints``: a pair's
    one relation stated, as the graph's orders are, unless the differences
    rule it out, which leaves the pair for the separation proof to report.
    Of a pair's several relations, those that the differences rule out
    drop out; one left is stated, as is one that holds wherever the
    coordinates stand; more are a choice of the solve's where ``choose``,
    each relation's rows relaxed by as little as the differences allow
    where its binary is 0 (``big`` at most), and otherwise left open, for a
    pass that decides nothing."""
    grid = constraints.grid
    units_big = -(-big // grid)
    stated: list[SpatialOrder] = []
    choices: list[tuple[tuple[str, SpatialOrder], ...]] = []
    rows: list[Row] = []

    def ruled_out(a: str, b: str, distance: int) -> bool:
        ua, ub, units = constraints.unpinned(a, b, distance)
        if ua == ub:
            return units > 0
        back = constraints.distance(ub, ua)
        return back is not None and back + units * grid > 0

    for order in forced:
        found = differences(order)
        if any(ruled_out(a, b, d) for a, b, d, _, _ in found):
            continue
        for difference in found:
            constraints.add(*difference)
        stated.append(order)
    for i, options in enumerate(pairs):
        taken: list[tuple[str, SpatialOrder]] = []
        rows_of: list[Row] = []
        holds: SpatialOrder | None = None
        for k, order in enumerate(options):
            z = f"$binary.order.{i}.{k}"
            rows_k: list[Row] = []
            found = differences(order)
            if any(ruled_out(a, b, d) for a, b, d, _, _ in found):
                continue
            for a, b, distance, why, of in found:
                ua, ub, units = constraints.unpinned(a, b, distance)
                if ua == ub:
                    continue
                low = constraints.distance(ua, ub)
                slack = (
                    units_big if low is None else min(units_big, units - low // grid)
                )
                if slack > 0:
                    rows_k.append(
                        Row(
                            ((ub, 1), (ua, -1), (z, -slack)),
                            units - slack,
                            None,
                            why,
                            of,
                        )
                    )
            if not rows_k:
                holds = order
                break
            taken.append((z, order))
            rows_of += rows_k
        if holds is not None or len(taken) == 1:
            order = holds if holds is not None else taken[0][1]
            for difference in differences(order):
                constraints.add(*difference)
            stated.append(order)
        elif taken and choose:
            rows += rows_of
            rows.append(
                Row(
                    tuple((z, 1) for z, _ in taken),
                    1,
                    None,
                    f"the orders of {' and '.join(taken[0][1].items)}: one of the "
                    "relations that keep them apart",
                    tuple(taken[0][1].items),
                )
            )
            choices.append(tuple(taken))
    return Opened(tuple(stated), tuple(choices), tuple(rows))


def _order_candidates(
    tech: Tech,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    base: Sequence[Footprint],
    ways: Mapping[str, Mapping[str | None, Sequence[Shape]]],
    spaced: SpacesAsked,
    clustered: Clusters,
    one: Callable[[Footprint, Footprint], bool],
    given_orders: Sequence[SpatialOrder],
    relations: Callable[[Lack], tuple[SpatialOrder, ...]],
    run_ends: Mapping[str, Segment],
    places: Places,
) -> tuple[list[SpatialOrder], list[tuple[SpatialOrder, ...]]]:
    """The orders that a picture leaves open, a structure pass: every pair
    of shapes that the proof holds apart (``one``, ``base`` with their
    joints, `proofs.native_joints`) and that the differences prove apart on
    none of its four sides, a choice via's pad at one cut about its point,
    with the relations that the completion offers between their objects,
    the earlier in the graph's order (``places``) first (``relations``,
    `order_options`), a straight run of several segments read as one
    footprint, which its first segment owns, merged by the pair of
    objects, each relation along a straight run naming the run's end that
    faces the other object (`_facing_end`, of ``run_ends``), each of its
    items' own shapes, which the proof lacked one for (`SpatialOrder.own`),
    but those that an order of the graph's already keeps apart on those
    layers, and none of a shape drawn before the routing that no object
    holds (`graph_order.UNHELD`), which no order can name: those with one
    relation, forced; those with more in the order in which the completion
    offers them (`Completion`), which a choice's tie takes first."""
    routing: list[Footprint] = []
    for f in footprints:
        if f.owner in ways:
            boxes = [s.rect for s in ways[f.owner].get(None, ()) if s.layer == f.layer]
            if boxes:
                f = at(
                    f.owner,
                    f.owner,
                    Shape(f.layer, Rect.bounding(boxes), f.net),
                    f.joins,
                )
        routing.append(f)
    constraints.check_differences()
    found: dict[frozenset[str], dict[tuple[str, tuple[str, ...]], SpatialOrder]] = {}

    def wide_space(f: Footprint, a: Footprint, b: Footprint) -> int:
        # The space that ``f``'s metal keeps at its width, refused where the
        # width passes the 64 bits in which the rules take it, before they
        # take it.
        width = static_width(f)
        if not in_64_bits(width):
            raise LayoutError(
                f"the orders that a picture leaves open, of {a.owner} and "
                f"{b.owner}: {f.owner}'s {f.layer}: {width} nm wide, past the 64 "
                "bits in which the rules take a width"
            )
        return tech.wide_space(f.layer, width)

    def gap_of(a: Footprint, b: Footprint, drawn_before: bool) -> int:
        gap = layer_space(tech, a.layer, b.layer)
        if a.layer != b.layer and not gap:
            return 0
        if a.layer == b.layer and tech.is_conductor(a.layer):
            gap = max(gap, wide_space(a, a, b), wide_space(b, a, b))
        least = spacings.least(spaced, a, b)
        if least is not None and least.distance > gap:
            gap = least.distance
        if drawn_before:
            return max(gap, clustered.before_gap(a, b))
        return max(gap, clustered.gap(a, b))

    def consider(a: Footprint, b: Footprint, drawn_before: bool = False) -> None:
        gap = gap_of(a, b, drawn_before)
        if not gap or any(
            proven(constraints, low, high, gap, metric=False)
            for low, high in ((b.x0, a.x1), (a.x0, b.x1), (b.y0, a.y1), (a.y0, b.y1))
        ):
            return
        if UNHELD in (a.owner, b.owner):
            # An order names objects, so none keeps apart a shape drawn
            # before the routing that no object holds: the pair's lack
            # stays the proof's.
            return
        # The earlier in the graph's order first.
        a, b = sorted((a, b), key=lambda f: places.of(f.owner))
        options = relations(Lack(a.owner, a.layer, b.owner, b.layer))
        if not options:
            return
        merged = found.setdefault(frozenset(options[0].items), {})
        for o in options:
            relation = (o.direction, o.items)
            known = merged.get(relation)
            if known is None:
                merged[relation] = o
            elif known.layers and o.layers:
                layers = tuple(dict.fromkeys((*known.layers, *o.layers)))
                merged[relation] = replace(known, layers=layers)
            else:
                merged[relation] = replace(known, layers=())

    for a, b in facing(tech, routing):
        if not one(a, b):
            consider(a, b)
    # A shape drawn before the routing, of another net or of the footprint's
    # own that the proof doesn't take as one conductor with it, as the proof
    # holds them apart (`proofs.lacks`).
    for a, b in facing(tech, routing, base):
        if a.net != b.net or not one(a, b):
            consider(a, b, drawn_before=True)

    def given(order: SpatialOrder) -> bool:
        return any(
            o.items == order.items
            and (
                not o.layers
                or (bool(order.layers) and set(order.layers) <= set(o.layers))
            )
            for o in given_orders
        )

    forced: list[SpatialOrder] = []
    choices: list[tuple[SpatialOrder, ...]] = []
    for merged in found.values():
        options = [replace(_facing_end(o, run_ends), own=True) for o in merged.values()]
        if any(given(o) for o in options):
            continue
        if len(options) == 1:
            forced.append(options[0])
        else:
            choices.append(tuple(options))
    return forced, choices


def _facing_end(order: SpatialOrder, run_ends: Mapping[str, Segment]) -> SpatialOrder:
    """``order``, of two objects, with the one before the other along its
    axis, where that is a straight run of several segments along the axis,
    named by the run's last segment (``run_ends``, by the run's first's
    name): the candidates read a run as one footprint, which its first
    segment owns (`_run_footprints`), but an order's differences read the
    named segment's own, so an order that named the first would keep that
    segment alone apart, and the proof, which reads the run, would lack the
    rest. A run's segments run right or up (`straight_runs`): its last is
    the end that faces what is after it, and its first, which the order
    names already, the end that faces what is before it. Across the run,
    every segment's footprint spans the run's, their widths equal. Its name
    names the last too, as the constraints' reasons quote it."""
    ((low, _),) = order.edges()
    last = run_ends.get(low)
    if last is None or last.horizontal != (order.axis == "x"):
        return order
    items = tuple(last.name if item == low else item for item in order.items)
    return replace(order, items=items, name=_completed(order.direction, items))


def opened_orders(
    request: Request,
    graph: Graph,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
    joints: Sequence[frozenset[str]],
    objects: Mapping[str, Object],
    places: Places,
    moving: Callable[[str, Shape], Footprint],
    kind_pads: Mapping[str, Mapping[str | None, Sequence[Shape]]],
    spaced: Asked,
    clustered: Clusters,
    terminals: Mapping[str, Shape],
    continued: Mapping[str, str],
    order_spaces: OrderSpaces,
    runs: Sequence[tuple[Segment, ...]],
    big: int,
    dry: bool,
    *,
    tech: Tech,
    joined: Joined,
) -> tuple[Opened, list[str], Candidates]:
    """The orders that the graph leaves open, by the rule that the
    request names (`order_options`, given the vias that the graph's
    segments and tracks join, ``joined``), and the solve states or
    chooses, in the graph's order (`_order_candidates`, of the graph's
    straight ``runs``, `_open_orders`), with their choices' ties
    (`_order_terms`): the pass that decides nothing (``dry``) states those
    that it needn't choose. Each of ``base_shapes`` joins its ``joints``
    (`proofs.native_joints`). And the candidates as found, which the
    discovery reports (`results.Found`)."""
    held = held_orders(request, graph)
    sources_of = {n.name: n.source for n in graph.nodes if isinstance(n, Pin)}
    held_by = proofs.held(request, graph, terminals, sources_of, footprints, continued)
    forced, pairs = _order_candidates(
        tech,
        constraints,
        footprints,
        [
            replace(moving(holder(objects, shape.rect, places), shape), joins=j)
            for shape, j in zip(base_shapes, joints, strict=True)
        ],
        kind_pads,
        spaced,
        clustered,
        partial(one_conductor, continued=continued, sources=sources_of, held=held_by),
        [o for o in graph.orders if o not in held],
        partial(order_options, tech, joined, completion=RULES[request.completion]),
        {run[0].name: run[-1] for run in runs if len(run) > 1},
        places,
    )
    found = (tuple(forced), tuple(pairs))
    # In the graph's order, by their two items' places.
    forced.sort(key=lambda o: sorted(places.of(item) for item in o.items))
    pairs.sort(key=lambda os: sorted(places.of(item) for item in os[0].items))
    try:
        opened = _open_orders(
            constraints,
            forced,
            pairs,
            lambda order: order_differences(order_spaces, order, order.labelled(0)),
            big,
            choose=not dry,
        )
        opened = _held_open(opened, held, forced, pairs, constraints, order_spaces)
    except ConstraintError as error:
        # The room of frames side by side counts the orders that it states
        # (`passes.room_of`).
        error.orders = tuple(forced)
        raise
    images, order_ties = _order_terms(opened, graph, places, runs)
    if opened.rows:
        constraints.transient((*opened.rows, *images), opened.binaries, ())
    return opened, order_ties, found


def order_options(
    tech: Tech, joined: Joined, lack: Lack, *, completion: Completion = COMPLETION
) -> tuple[SpatialOrder, ...]:
    """The options of the order that the lowering's solve completes between
    two objects that its proof can't relate without one (``lack``, the
    earlier in the graph's order first), by the completion's rule that the
    request names (``completion``, `RULES`): the IR's, every relation that
    keeps them apart, by line first, unless a test reverses it. Each is on
    the layer of the two shapes, but for the layers on which the graph joins
    them, two vias (``joined``, `graph_rows.joined`): the two that end a
    segment, on its layer, or a landing with a via of its track's run or the
    track's other landing, on the track's layer, whose pads there are one
    conductor (`_completing`)."""
    options = completion.offered(lack.first, lack.second)
    if not options:
        return ()
    if lack.first_layer == lack.second_layer and lack.first_layer:
        return tuple(
            replace(
                o,
                layers=_completing(
                    tech,
                    lack.first_layer,
                    joined.get(frozenset(o.items), frozenset()),
                ),
            )
            for o in options
        )
    return tuple(replace(o, layers=()) for o in options)


def _completing(tech: Tech, layer: str, runs: Collection[str] = ()) -> tuple[str, ...]:
    """The layers of an order that keeps apart two shapes on ``layer``: that
    layer alone, as on every layer it would also keep apart the objects'
    other pads, which the proof didn't ask for (the StrongARM's input
    fingers doubled on gf180mcuD then had no room with layered orders); with
    a cut, the metals whose pads enclose it, which face wherever the cuts
    do, but for the layers of ``runs`` that join the two objects, two vias,
    whose pads on them are one conductor: a column, or a track, along which
    the pads may overlap."""
    if not tech.is_cut(layer):
        return (layer,)
    return (
        layer,
        *(m for m in tech.connects(layer) if m in tech.metals and m not in runs),
    )
