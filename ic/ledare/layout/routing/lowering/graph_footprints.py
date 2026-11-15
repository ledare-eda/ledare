"""The graph's footprints and relations in one lowering's solve (`assembled`):
the pads at each node and of each choice (`_Pads`), the segments' and the
straight runs' footprints and what they join, the pins' windows, the anchors,
the cell's edges, the extents, the orders and the accesses' bounds, in the
graph's order."""

from __future__ import annotations

from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from functools import partial
from itertools import chain
from typing import NamedTuple

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import AccessBound, Pin, Segment, Via
from ic.ledare.layout.routing.lowering import graph_rows, placing, proofs
from ic.ledare.layout.routing.lowering.constraints import (
    Constraints,
    Difference,
    in_64_bits,
)
from ic.ledare.layout.routing.lowering.cuts import matched_vias
from ic.ledare.layout.routing.lowering.graph_rows import (
    Lanes,
    OrderSpaces,
    anchors,
    correspondences,
    edges,
    graph_orders,
    reach,
    unstacked,
)
from ic.ledare.layout.routing.lowering.open_orders import held_orders
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, um
from ic.ledare.layout.routing.lowering.reading import Read, RowsHeld
from ic.ledare.layout.routing.lowering.results import (
    Clusters,
    CutChoice,
    Edge,
)
from ic.ledare.layout.routing.lowering.via_choices import axes_of, way
from ic.ledare.layout.routing.lowering.via_rows import (
    OptionRows,
    choice_footprints,
    edge_bounds,
    free_groups,
    free_picks,
    pin_windows,
    site_picks,
    two_cuts,
    within_two,
)
from ic.ledare.layout.routing.lowering.widths import arrays, named
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk_pb2


@dataclass
class _Pads:
    """The pads at each node (``caps``), and of the vias whose cuts the
    solve chooses, each with its choice and the cuts of its stack that the
    choice covers (``chosen_of``): its pads by option and for each of the
    kind's ways, the squares within its pin that its first cut keeps by
    option, its footprints and the edges that the solve places where the
    options differ, what of ``caps`` its options' pads are, and the nodes
    that hold them; the metals that each node reaches (``layers``)."""

    caps: dict[str, list[Shape]]
    chosen_of: dict[str, tuple[CutChoice, frozenset[str]]]
    layers: Mapping[str, set[str]]
    option_pads: dict[str, list[list[Shape]]] = field(default_factory=dict)
    kind_pads: dict[str, dict[str | None, list[Shape]]] = field(default_factory=dict)
    option_within: dict[str, list[Rect | None]] = field(default_factory=dict)
    choice_fps: dict[str, list[Footprint]] = field(default_factory=dict)
    edge_vars: dict[str, list[str]] = field(default_factory=dict)
    choice_ids: set[int] = field(default_factory=set)
    choice_at: dict[str, list[str]] = field(default_factory=dict)

    def caps_of(self, node: str, pick: Mapping[str, int]) -> list[Shape]:
        """``caps[node]``, with the pads of each via whose choice ``pick``
        names as that option, and none of another choice's."""
        if node not in self.choice_at:
            return self.caps[node]
        out = [s for s in self.caps[node] if id(s) not in self.choice_ids]
        for v in (v for v in self.choice_at[node] if self.chosen_of[v][0].name in pick):
            option = self.option_pads[v][pick[self.chosen_of[v][0].name]]
            out += (
                option
                if node == v
                else [s for s in option if s.layer in self.layers[node]]
            )
        return out

    def choices_at(self, *at: str) -> list[CutChoice]:
        """The choices of the vias whose pads ``caps`` holds at ``at``."""
        found: dict[str, CutChoice] = {}
        for node in at:
            for v in self.choice_at.get(node, ()):
                found.setdefault(self.chosen_of[v][0].name, self.chosen_of[v][0])
        return list(found.values())


class Assembled(NamedTuple):
    """The one solve's relations that the graph states (``constraints``),
    before the keep-off and the rows' own: the footprints, a straight
    run's as one, and each segment's own; the pads at each node and of
    each choice (`_Pads`) and the rows of each option (`OptionRows`); the
    first vias above a matched device's metal (`matched_vias`); what the
    orders keep apart by and the orders that the layout states of those
    that a picture leaves open; the accesses whose cuts the solve chooses,
    with their choices, and the accesses' bounds (`_accesses_bounded`); and
    each shape drawn before the routing as it moves with its row and its
    frame (`_shape_moving`); and the joints of each shape drawn before the
    routing (`proofs.native_joints`), found once, of the routing's own
    footprints, which the candidates, the pads' sides, the fills and the
    proof all read."""

    constraints: Constraints
    footprints: list[Footprint]
    local_segments: dict[str, Footprint]
    pad_sets: _Pads
    option_rows: OptionRows
    around: dict[str, dict[str, dict[str, int]]]
    order_spaces: OrderSpaces
    stated_held: tuple[SpatialOrder, ...]
    access_choice: dict[str, list[CutChoice]]
    bounds: partial[tuple[list[Edge], list[AccessBound]]]
    moving: Callable[[str, Shape], Footprint]
    joints: list[frozenset[str]]


def _pads(
    read: Read,
    pins: Mapping[str, Shape],
    choices: Sequence[CutChoice],
) -> tuple[
    _Pads,
    dict[str, str],
    dict[str, dict[str, dict[str, int]]],
    dict[str, list[Rect]],
    dict[str, frozenset[str]],
    OptionRows,
]:
    """The pads at each node, none yet, and of the vias of ``choices``
    (`_Pads`); the access landings that a small native gate pad sizes, by
    the pin's layer; the first vias above a matched device's metal, with
    how far their first cut's pads enclose it, and the squares that it
    keeps within each pin (`matched_vias`); the metals that each net's
    width leaves out; and each choice's options' rows, none yet."""
    request = read.request
    graph, nodes, terminals, native_area, tech = (
        read.graph,
        read.nodes,
        read.terminals,
        read.native_area,
        read.tech,
    )
    caps: dict[str, list[Shape]] = {n: [] for n in nodes}
    # A small native gate pad cannot credit the access's area. Size its landing
    # instead of requiring an independently area-sized escape as well. This is
    # local physical realization; the selected side and layers stay unchanged.
    sized_landings = {
        access.landing: terminals[access.pin].layer
        for access in graph.accesses
        if access.pin in terminals
        and isinstance(pin := nodes[access.pin], Pin)
        and pin.native_area == "auto"
        and (access.pin, terminals[access.pin].layer) not in native_area
    }
    # The first vias above a matched device's metal, a strap, a head or a
    # resistor's terminal (`Rows.matched`): an access's landing on it,
    # or a via at its pin. Their first cut's pads enclose it as the PDK asks
    # for a matched device's cuts (GF180MCU's Vn.3iii and Vn.4iii), and so
    # do the cuts that ``contact_cuts`` fills there.
    around, within = matched_vias(request, graph, nodes, pins, tech=tech)
    # The metals that each net's width leaves out (layers=), where its vias'
    # pads stay those of one cut.
    left_out = {
        net: frozenset(tech.metals[1:]) - set(w.layers)
        for w in graph.widths
        if w.layers
        for net in w.nets
    }
    # The vias whose cuts the solve chooses, each with its choice and the
    # cuts of its stack that the choice covers; each such via's pads by
    # option, its one cut's whatever its options, and the squares within
    # its pin that its first cut keeps by option (`within_two`); its
    # footprints, of edges that the solve places where the options differ,
    # and those edges; what of `caps` its options' pads are, at each node
    # that holds them; and each choice's options' differences, which
    # `choose_cuts` states.
    chosen_of = {v: (c, cuts) for c in choices for v, cuts in c.members}
    option_rows = OptionRows({c.name: [[] for _ in c.options] for c in choices})
    return (
        _Pads(caps, chosen_of, read.layers),
        sized_landings,
        around,
        within,
        left_out,
        option_rows,
    )


def _regions_held(n: Via, regions: Mapping[str, Rect]) -> Mapping[str, Rect]:
    """``regions``, by cut, that via ``n``'s cuts fill: refused where an
    edge of one passes the 64 bits in which the rules' `_core` takes a
    rectangle, before it takes them, a value derived from the request that
    the lowering doesn't take (decisions/authored_routing.md, "The lowering's
    requests and its results ... are messages ...")."""
    for cut, r in regions.items():
        if not all(in_64_bits(v) for v in (r.x0, r.y0, r.x1, r.y1)):
            raise LayoutError(
                f"{n.name}: its {cut} cuts' region {r}, past the 64 bits in which "
                "the rules take a rectangle"
            )
    return regions


def _pads_held(
    tech: Tech,
    n: Via,
    regions: Mapping[str, Rect],
    around: Mapping[str, Mapping[str, int]] | None,
) -> None:
    """Refuse via ``n`` whose pads `primitives.via` could compute past the
    64 bits in which the rules' `_core` takes their area, where it
    panicked, before it takes them, a request's descriptor and geometry
    that the decoding takes (decisions/authored_routing.md, "The lowering's
    requests and its results ... are messages ..."): a bound that covers
    each of its sums, from its stack's largest figures, rather than its
    own, which it would copy. Its pads stand within half a cut's size, an
    enclosure of one of its cuts by a rule, a figure of ``around``, half a
    conductor's least width and two grid steps, the largest of each, and a
    nm, of its point, and the farthest edge of its cuts' ``regions`` and
    their cuts' space or their array's further where it fills regions: so
    twice that holds the pads across, its square their area, and each sum
    that they take."""
    cuts = tech.stack(n.bottom, n.top)
    names = {c.name for c in cuts}
    joined = {layer for c in cuts for layer in (*c.below, c.above)}
    layout = tech.pdk.descriptor.layout

    def most(values: Iterable[int]) -> int:
        return max([0, *(abs(v) for v in values)])

    reach = (
        -(-most(c.size_nm for c in cuts) // 2)
        + most(
            v
            for r in layout.rules
            if r.other in names
            for v in (r.enclosure_nm, r.end_enclosure_nm)
        )
        + most(v for by in (around or {}).values() for v in by.values())
        - (
            -most(layer.min_width_nm for layer in layout.layers if layer.name in joined)
            // 2
        )
        + 2 * abs(tech.grid)
        + 1
    )
    if regions:
        reach += most(v for r in regions.values() for v in (r.x0, r.y0, r.x1, r.y1))
        reach += most(v for c in cuts for v in (c.space_nm, c.array_space_nm))
    across = 2 * reach
    if not in_64_bits(across * across):
        raise LayoutError(
            f"{n.name}: its pads {across} nm across, as far as its cuts' rules and "
            "regions reach, an area past the 64 bits in which the rules take one"
        )


def _pads_drawable(
    tech: Tech,
    n: Via,
    regions: Mapping[str, Rect],
    around: Mapping[str, Mapping[str, int]] | None,
) -> None:
    """Refuse via ``n`` whose pads `primitives.via` would draw empty, where
    its `_core` raises ValueError, or whose cuts in a region it would count
    at a pitch of 0, where it raises ZeroDivisionError, before it draws
    them, a request's descriptor that the decoding takes
    (decisions/authored_routing.md, "The lowering's requests and its
    results ... are messages ..."). As it draws each cut of the stack in
    turn, at the via's point: a cut of no size or less; its region
    (``regions``) of which the inset by which the pads hold the cuts
    (`primitives.array_inset`) leaves nothing; a pitch of 0, the array's
    among them, where the region holds a cut; and each conductor's pad,
    which an enclosure below 0 empties, the rules' of the cuts, which
    stand alone or as the array that the region holds, or the PDK's figure
    for a matched device's cuts (``around``). Each is refused where
    `primitives.via` would raise, under exactly its condition, in its
    order, and every rule that it reads before is read in turn, so that its
    rules' error comes first where it would (a conductor of no least width
    before a later pad left empty)."""
    bottom = n.bottom
    for cut in tech.stack(n.bottom, n.top):
        size = cut.size_nm
        if size <= 0:
            raise LayoutError(
                f"{n.name}: its {cut.name} cut {size} nm wide, which no square holds"
            )
        # The stack's cut joins ``bottom``, which `primitives.via` stands it
        # on.
        layers = [layer for layer in (bottom, cut.above) if layer in tech.conductors]
        figures = (around or {}).get(cut.name)
        width = height = size
        region = regions.get(cut.name)
        if region is not None:
            inset = primitives.array_inset(tech, cut.name, layers, figures)
            w, h = region.width - 2 * inset, region.height - 2 * inset
            if w <= 0 or h <= 0:
                raise LayoutError(
                    f"{n.name}: its {cut.name} cuts' region {region}, of which the "
                    f"inset by which their pads hold them, {inset} nm, leaves nothing"
                )
            if w >= size and h >= size:
                width, height = _array_extent(n, cut, w, h)
        for layer in layers:
            enclosure = tech.enclosure(layer, cut.name)
            if primitives._default_horizontal(tech, layer):
                across_x, across_y = enclosure.ends, enclosure.sides
            else:
                across_x, across_y = enclosure.sides, enclosure.ends
            if width + 2 * across_x <= 0 or height + 2 * across_y <= 0:
                raise LayoutError(
                    f"{n.name}: its {layer} pad around its {cut.name} cuts, enclosing "
                    f"them by {enclosure.sides} nm on their sides and {enclosure.ends} "
                    "nm on their ends, empty"
                )
            # The pad's least width, which `primitives.via` reads next, its
            # rules' error where the descriptor gives none; its area, which it
            # reads after, can't fail where the width doesn't.
            tech.width(layer)
            least = (figures or {}).get(layer, 0)
            if least:
                grow = tech.snap_up(least)
                if width + 2 * grow <= 0 or height + 2 * grow <= 0:
                    raise LayoutError(
                        f"{n.name}: its {layer} pad around its {cut.name} cuts, "
                        f"enclosing them by {grow} nm on every side, the PDK's figure "
                        "for a matched device's cuts, empty"
                    )
        bottom = cut.above


def _array_extent(n: Via, cut: pdk_pb2.Cut, w: int, h: int) -> tuple[int, int]:
    """How wide and how tall `primitives.via` draws the array of ``cut``'s
    cuts in a region ``w`` by ``h`` inside its pads' inset (`primitives
    .cuts`): as many as fit at the cut's space, or at its array's where they
    are an array, each count at least one; refused at a pitch of 0, where
    it would divide by it."""
    size = cut.size_nm

    def counts(space: int) -> tuple[int, int]:
        if size + space == 0:
            raise LayoutError(
                f"{n.name}: its {cut.name} cuts {size} nm wide and {space} nm apart, "
                "at a pitch of 0, by which no count of them in its region divides"
            )
        return (
            max(1, (w + space) // (size + space)),
            max(1, (h + space) // (size + space)),
        )

    space = cut.space_nm
    columns, rows = counts(space)
    if cut.array_space_nm != 0 and min(columns, rows) >= cut.array_cuts:
        space = cut.array_space_nm
        columns, rows = counts(space)
    pitch = abs(size + space)
    return size + (columns - 1) * pitch, size + (rows - 1) * pitch


def _via_pads(
    read: Read,
    pad_sets: _Pads,
    n: Via,
    sized_landings: Mapping[str, str],
    around: Mapping[str, Mapping[str, Mapping[str, int]]],
    within: Mapping[str, list[Rect]],
    left_out: Mapping[str, frozenset[str]],
) -> tuple[list[Shape], str | None, dict[str, Rect]]:
    """Via ``n``'s pads, its first option's where the solve chooses its
    cuts, with its pads for each of the kind's ways and by option
    (``pad_sets``); the layer of the native pin whose landing it sizes, if
    it does; and the regions that its cuts fill with arrays."""
    tech, terminals, layers, alias, incident = (
        read.tech,
        read.terminals,
        read.layers,
        read.alias,
        read.incident,
    )
    stated, continued, rails, tracks, nets = (
        read.stated,
        read.continued,
        read.rails,
        read.tracks,
        read.nets,
    )
    chosen_of, kind_pads, option_pads, option_within = (
        pad_sets.chosen_of,
        pad_sets.kind_pads,
        pad_sets.option_pads,
        pad_sets.option_within,
    )
    # Incident runs meet area directly or through checked native metal.
    # Pads need enclosure, not another independent area rectangle.
    landed = set(layers[n.at]) if n.at in terminals else set()
    if n.on is not None:
        landed.add(n.bottom)  # the track's metal, which meets area
    landed.update(s.layer for s in incident.get(alias[n.name], ()))
    sized = sized_landings.get(n.name)
    if sized is not None:
        landed.discard(sized)
    # Its stack's figures, before the regions' inset reads them.
    _pads_held(tech, n, {}, around.get(n.name))
    regions = arrays(
        tech,
        n,
        incident.get(alias[n.name], []),
        stated,
        frozenset(continued),
        terminals,
        rails,
        tracks,
        left_out.get(nets[n.name], frozenset()),
        around.get(n.name),
    )
    stated_regions = regions
    held = _regions_held(n, regions)
    _pads_held(tech, n, held, around.get(n.name))
    _pads_drawable(tech, n, held, around.get(n.name))
    pads = primitives.via(
        tech,
        n.bottom,
        n.top,
        0,
        0,
        nets[n.name],
        landed=sorted(landed),
        regions=held,
        around=around.get(n.name),
    )
    if n.name in chosen_of:
        # Its pads for each of the kind's ways, one cut or two along
        # either axis, whatever its options, which name the ways.
        choice, mine = chosen_of[n.name]
        ways: dict[str | None, list[Shape]] = {None: pads}
        inside: dict[str | None, Rect | None] = {None: None}
        for axis in ("x", "y"):
            axes = {cut: axis for cut in mine}
            squares: dict[str, list[Rect]] = (
                {n.at: []} if n.at is not None and n.at in within else {}
            )
            within_two(tech, n, terminals, axes, squares)
            inside[axis] = (
                squares[n.at][0] if n.at is not None and squares.get(n.at) else None
            )
            two = _regions_held(n, two_cuts(tech, n, regions, axes, around.get(n.name)))
            _pads_held(tech, n, two, around.get(n.name))
            _pads_drawable(tech, n, two, around.get(n.name))
            ways[axis] = primitives.via(
                tech,
                n.bottom,
                n.top,
                0,
                0,
                nets[n.name],
                landed=sorted(landed),
                regions=two,
                around=around.get(n.name),
            )
        kind_pads[n.name] = ways
        option_pads[n.name] = [ways[way(o)] for o in choice.options]
        option_within[n.name] = [inside[way(o)] for o in choice.options]
        pads = option_pads[n.name][0]
    return pads, sized, stated_regions


def _via_placed(
    read: Read,
    pad_sets: _Pads,
    n: Via,
    pads: list[Shape],
    sized: str | None,
    stated_regions: Mapping[str, Rect],
    constraints: Constraints,
    footprints: list[Footprint],
    option_rows: OptionRows,
) -> None:
    """Via ``n``'s ``pads`` as footprints and at the nodes that hold them,
    by option where the solve chooses its cuts, at its pin or junction and
    on its track; and why its pads are as wide as they are, and whether a
    landing's pad meets its pin's native area."""
    tech, graph, nets, alias, layers, tracks = (
        read.tech,
        read.graph,
        read.nets,
        read.alias,
        read.layers,
        read.tracks,
    )
    widened_by, native_area = read.widened_by, read.native_area
    caps, chosen_of, option_pads, choice_ids, choice_at, choice_fps, edge_vars = (
        pad_sets.caps,
        pad_sets.chosen_of,
        pad_sets.option_pads,
        pad_sets.choice_ids,
        pad_sets.choice_at,
        pad_sets.choice_fps,
        pad_sets.edge_vars,
    )
    if stated_regions:
        # Its arrays' pads, which a width makes, as a conflict says.
        across = max(max(r.width, r.height) for r in stated_regions.values())
        widened_by[n.name] = (
            f"its cuts arrays, its pads up to {um(across)} um across by "
            f"{named(graph.widths, nets[n.name])}"
        )
    if sized is not None and any(
        s.layer == sized and s.rect.area >= tech.area(sized) for s in pads
    ):
        native_area.add((alias[n.name], sized))
    if n.name in chosen_of:
        choice, _ = chosen_of[n.name]
        choice_ids.update(id(s) for s in pads)
        choice_at.setdefault(n.name, []).append(n.name)
        if n.at is not None:
            choice_at.setdefault(n.at, []).append(n.name)
        fps, variables, rows = choice_footprints(
            n.name, nets[n.name], option_pads[n.name], alias[n.name], tech.grid
        )
        for k, option_differences in enumerate(rows):
            option_rows.by[choice.name][k] += option_differences
        for a, b, distance, why, of in edge_bounds(rows):
            constraints.add(a, b, distance, why, of)
        choice_fps[n.name] = fps
        edge_vars[n.name] = variables
        footprints.extend(fps)
    else:
        footprints.extend(
            placing.at(n.name, n.name, s, frozenset((alias[n.name],))) for s in pads
        )
    caps[n.name].extend(pads)
    if n.at is not None:
        for axis in ("x", "y"):
            constraints.equal(
                n.name + "." + axis,
                n.at + "." + axis,
                f"{n.name} at {n.at}",
                (n.name, n.at),
            )
        caps[n.at].extend(s for s in pads if s.layer in layers[n.at])
    if n.on is not None:
        # On the track's line, at or between its ends' x, the left
        # one first along the track's run.
        first, last = tracks[n.name].ends
        constraints.equal(
            n.name + ".y",
            first + ".y",
            f"{n.name}: on the track of {first} and {last}",
            (n.name, first),
        )
        for low, high, word in (
            (first, n.name, f"no further left than {first}"),
            (n.name, last, f"no further right than {last}"),
        ):
            constraints.add(
                low + ".x",
                high + ".x",
                0,
                f"{n.name}: on its track, {word}",
                (n.name, first if low == first else last),
            )


def _ends_widened(read: Read) -> None:
    """Why each point at the end of a wire of a stated width is as wide as
    it is, where nothing else says (``read.widened_by``)."""
    graph, stated, widened_by, alias, nets = (
        read.graph,
        read.stated,
        read.widened_by,
        read.alias,
        read.nets,
    )
    # A point at the end of a wire of a stated width holds that wire's end,
    # which an order keeps apart with it, as a conflict says.
    for n in graph.nodes if stated else ():
        if isinstance(n, Pin) or n.name in widened_by:
            continue
        ending = [
            s.width
            for s in graph.segments
            if s.name in stated and alias[n.name] in (alias[s.start], alias[s.end])
        ]
        if ending:
            widened_by[n.name] = (
                f"at the end of a wire {um(max(ending))} um wide by "
                f"{named(graph.widths, nets[n.name])}"
            )


def _segment_footprints(
    read: Read,
    pad_sets: _Pads,
    constraints: Constraints,
    footprints: list[Footprint],
) -> None:
    """Each segment's relations, along and across, its length in the
    objective, its pads at its ends (``pad_sets.caps``) and its
    footprint."""
    tech, graph, nodes, alias, boundaries, reaching, nets = (
        read.tech,
        read.graph,
        read.nodes,
        read.alias,
        read.boundaries,
        read.reaching,
        read.nets,
    )
    caps = pad_sets.caps
    for s in graph.segments:
        wide = placing.wide(tech, s)
        half = wide // 2
        along, across = ("x", "y") if s.horizontal else ("y", "x")
        constraints.equal(
            s.start + "." + across,
            s.end + "." + across,
            f"{s.name}: {s.direction} alignment",
            (s.name,),
        )
        before, after = (
            (s.start, s.end) if s.direction in ("right", "up") else (s.end, s.start)
        )
        constraints.add(
            before + "." + along,
            after + "." + along,
            tech.grid,
            f"{s.name}: positive {s.direction} length",
            (s.name,),
        )
        # A wire to a boundary is as long as the edge makes it: its length
        # would trade with its other end's wires (a via's escape against
        # the pin), so the edge's own term holds it instead (see edges).
        # A wire to a reaching end is as long as its counterparts make it:
        # shortening it would move them (see reach).
        if not {s.start, s.end} & (boundaries.keys() | reaching.keys()):
            for endpoint, coefficient in ((after, 1), (before, -1)):
                variable = endpoint + "." + along
                constraints.objective[variable] = (
                    constraints.objective.get(variable, 0) + coefficient
                )
        for end in (s.start, s.end):
            cap = Shape(s.layer, Rect(-half, -half, half, half), nets[s.start])
            caps[end].append(cap)
            endpoint = nodes[end]
            if isinstance(endpoint, Via) and endpoint.at is not None:
                caps[endpoint.at].append(cap)
        if s.horizontal:
            f = Footprint(
                s.name,
                s.layer,
                nets[s.start],
                Expr(before + ".x", -half),
                Expr(s.start + ".y", -half),
                Expr(after + ".x", half),
                Expr(s.start + ".y", half),
                frozenset((alias[s.start], alias[s.end])),
            )
        else:
            f = Footprint(
                s.name,
                s.layer,
                nets[s.start],
                Expr(s.start + ".x", -half),
                Expr(before + ".y", -half),
                Expr(s.start + ".x", half),
                Expr(after + ".y", half),
                frozenset((alias[s.start], alias[s.end])),
            )
        footprints.append(f)


def _run_length(
    tech: Tech,
    least_lengths: dict[tuple[object, ...], int],
    run: Segment,
    before: Sequence[Shape],
    after: Sequence[Shape],
    wide: int,
) -> int:
    """How long ``run`` must be between the pads ``before`` and ``after``
    it (`graph_rows.least_length`), held in ``least_lengths`` by what it
    depends on."""
    key = (
        run.layer,
        run.horizontal,
        wide,
        tuple(s.rect for s in before if s.layer == run.layer),
        tuple(s.rect for s in after if s.layer == run.layer),
    )
    found = least_lengths.get(key)
    if found is None:
        found = least_lengths[key] = graph_rows.least_length(
            tech, run, before, after, wide
        )
    return found


def _run_footprints(
    read: Read,
    pad_sets: _Pads,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    option_rows: OptionRows,
) -> tuple[list[Footprint], dict[str, Footprint]]:
    """``footprints`` with each straight run's segments as one footprint,
    each run as long as its pads' area needs, by option where the solve
    chooses its pads (`site_picks`); and each segment's own footprint."""
    tech, graph, alias, runs, native_area = (
        read.tech,
        read.graph,
        read.alias,
        read.runs,
        read.native_area,
    )
    caps, caps_of, choices_at = pad_sets.caps, pad_sets.caps_of, pad_sets.choices_at
    # Area belongs to a continuous straight run, not each authored subdivision.
    # Keep local footprints for order/export references; use the union for
    # physical separation and emission. Equal widths make this union exact.
    segment_names = {s.name for s in graph.segments}
    local_segments = {f.owner: f for f in footprints if f.owner in segment_names}
    # The least lengths of runs, by what they depend on: most runs end at
    # pads like others'.
    least_length = partial(_run_length, tech, {})
    physical: list[Footprint] = [f for f in footprints if f.owner not in local_segments]
    for run in runs:
        first, last = run[0], run[-1]
        wide = placing.wide(tech, first)
        along = "x" if first.horizontal else "y"
        before, after = (
            (first.start, last.end)
            if first.direction in ("right", "up")
            else (last.end, first.start)
        )
        area = f"run of {', '.join(s.name for s in run)}: minimum area"
        ending = choices_at(before, after)
        if any(
            (alias[n], first.layer) in native_area
            for s in run
            for n in (s.start, s.end)
        ):
            least_run = tech.grid
        elif ending:
            # As long as the pads at its ends of each combination of the
            # options of the choices there need (`site_picks`), which that
            # combination holds; at least the least of them, which any does.
            picks = site_picks(ending, area, kept=True)
            lengths = [
                least_length(first, caps_of(before, p), caps_of(after, p), wide)
                for p in picks
            ]
            least_run = min(
                least_length(first, caps_of(before, p), caps_of(after, p), wide)
                for p in free_picks(ending, area)
            )
            for pick, length in zip(picks, lengths, strict=True):
                option_rows.of(pick).append(
                    (
                        before + "." + along,
                        after + "." + along,
                        length,
                        area,
                        tuple(s.name for s in run),
                    )
                )
        else:
            least_run = least_length(first, caps[before], caps[after], wide)
        constraints.add(
            before + "." + along,
            after + "." + along,
            least_run,
            area,
            [s.name for s in run],
        )
        head, tail = local_segments[first.name], local_segments[last.name]
        physical.append(
            replace(
                head,
                x0=tail.x0 if first.direction == "left" else head.x0,
                x1=tail.x1 if first.direction == "right" else head.x1,
                y0=tail.y0 if first.direction == "down" else head.y0,
                y1=tail.y1 if first.direction == "up" else head.y1,
                joins=frozenset(alias[n] for s in run for n in (s.start, s.end)),
            )
        )
    return physical, local_segments


def _joins(read: Read, footprints: list[Footprint]) -> None:
    """What each of ``footprints`` is joined to of the metal that it may
    overlap: a landing's pad on its track's layer, the track's run, and a
    run's ends, the run; and the landings refused that the rules keep from
    their tracks' cuts (`unstacked`)."""
    tech, alias, landings, runs, tracks = (
        read.tech,
        read.alias,
        read.landings,
        read.runs,
        read.tracks,
    )
    # A landing's pad on its track's layer is the track's metal: joined to
    # the track's run, to its ends, and, through the run, to the other pads
    # on it, wherever along the track the landing stands.
    owned: dict[str, list[int]] = {}
    for i, footprint in enumerate(footprints):
        owned.setdefault(footprint.owner, []).append(i)
    for name, track in tracks.items():
        if track.run is None:
            continue
        for i in owned.get(track.run[0].name, ()):
            footprints[i] = replace(
                footprints[i], joins=footprints[i].joins | {alias[name]}
            )
    # End pads joined by one selected straight conductor are parts of that
    # conductor, even if their minimum-area metal overlaps. This permission is
    # layer-specific: separate cuts and pads on other layers still need spacing.
    # The runs that each point ends a segment of, by the run's layer.
    ending: dict[tuple[str, str], set[str]] = {}
    for run in runs:
        for s in run:
            for end in (s.start, s.end):
                ending.setdefault((run[0].layer, end), set()).add("$run:" + run[0].name)
    for i, footprint in enumerate(footprints):
        joins = set(ending.get((footprint.layer, footprint.owner), ()))
        landing = landings.get(footprint.owner)
        if landing is not None and landing.on and footprint.layer == landing.bottom:
            track = tracks[landing.name]
            joins |= {alias[end] for end in landing.on}
            if track.run is not None:
                joins.add("$run:" + track.run[0].name)
        if joins:
            footprints[i] = Footprint(
                footprint.owner,
                footprint.layer,
                footprint.net,
                footprint.x0,
                footprint.y0,
                footprint.x1,
                footprint.y1,
                footprint.joins | joins,
            )
    unstacked(tech, landings, tracks, footprints, alias)


def _window(
    tech: Tech,
    held_rows: RowsHeld,
    name: str,
    terminal: Shape,
    native: list[Rect],
    centred: bool,
    rail: str,
) -> list[Difference]:
    """The window that ``name``'s pin holds what lands on it in (its
    rects about the pin's point, ``native``): its terminal shrunk by
    them, across the rows from the row's offset, which the pin moves
    with, across the frames from its frame's; with ``centred``, at its
    middle across a rail, whose height a conflict says (``rail``)."""
    pin_rows, pin_frames, rows_at = (
        held_rows.pin_rows,
        held_rows.pin_frames,
        held_rows.rows_at,
    )
    out: list[Difference] = []
    pad = Rect.bounding(native) if native else None
    row = pin_rows.get(name, "$zero")
    for axis, low, high, base in (
        (
            "x",
            terminal.rect.x0 - (pad.x0 if pad else 0),
            terminal.rect.x1 - (pad.x1 if pad else 0),
            pin_frames.get(name, "$zero"),
        ),
        (
            "y",
            terminal.rect.y0 - (pad.y0 if pad else 0),
            terminal.rect.y1 - (pad.y1 if pad else 0),
            row,
        ),
    ):
        at = rows_at.get(base, 0)
        if centred and axis == "y" and low < high:
            # The rules' `_core` takes the middle in 64 bits: refused past
            # them, before it takes it.
            middle = (low + high) // 2
            if not in_64_bits(middle):
                raise LayoutError(
                    f"{name}: the middle of its native {terminal.layer} pin window, "
                    f"{middle} nm, past the 64 bits in which the rules take a length"
                )
            low = high = tech.snap_down(middle)
        # Where what lands on the pin is wider than its window, the two
        # contradict whatever else holds: say both sizes.
        why = rail
        if low > high and pad is not None:
            size, landing, word = (
                (terminal.rect.width, pad.width, "wide")
                if axis == "x"
                else (terminal.rect.height, pad.height, "tall")
            )
            why += (
                f" (the {terminal.layer} that lands on it, {um(landing)} um "
                f"{word}, is {'wider' if axis == 'x' else 'taller'} than the "
                f"window, {um(size)} um)"
            )
        out.append(
            (
                base,
                name + "." + axis,
                low - at,
                f"{name}: native {terminal.layer} pin window lower {axis}{why}",
                (name,),
            )
        )
        out.append(
            (
                name + "." + axis,
                base,
                at - high,
                f"{name}: native {terminal.layer} pin window upper {axis}{why}",
                (name,),
            )
        )
    return out


def _windows(
    read: Read,
    held_rows: RowsHeld,
    pad_sets: _Pads,
    within: Mapping[str, list[Rect]],
    option_rows: OptionRows,
    constraints: Constraints,
) -> None:
    """Each pin's window, which holds what lands on it, by option where the
    solve chooses the cuts of what lands on it (`pin_windows`)."""
    tech, graph, terminals, rails, widened_by = (
        read.tech,
        read.graph,
        read.terminals,
        read.rails,
        read.widened_by,
    )
    caps, chosen_of, option_within, choice_at = (
        pad_sets.caps,
        pad_sets.chosen_of,
        pad_sets.option_within,
        pad_sets.choice_at,
    )
    caps_of, choices_at = pad_sets.caps_of, pad_sets.choices_at
    # Every pin is a landing window, shrunk by its selected native footprints.
    # An exported pin needs no routing of its own: its point is in its window.
    exported = {e.segment for e in graph.exports}
    # A rail's height where a via of a stated width's arrays lands on it,
    # as a conflict says, as the rail holds the via's pads.
    held = {
        n.at: f", in a rail {um(terminals[n.at].rect.height)} um tall"
        for n in graph.nodes
        if isinstance(n, Via)
        and n.at in rails
        and n.at in terminals
        and n.name in widened_by
    }

    def window_of(
        name: str, terminal: Shape, pick: Mapping[str, int]
    ) -> list[Difference]:
        """``_window``'s differences of ``name``'s pin, ``terminal``, as the
        options of ``pick`` draw what lands on it."""
        native = [s.rect for s in caps_of(name, pick) if s.layer == terminal.layer]
        native += within.get(name, [])
        centred = False
        for v in choice_at.get(name, ()):
            c = chosen_of[v][0]
            if c.name not in pick:
                continue
            inner = option_within[v][pick[c.name]]
            if inner is not None:
                native.append(inner)
            centred |= bool(
                name in rails
                and v not in widened_by
                and axes_of(c.options[pick[c.name]], chosen_of[v][1])
            )
        return _window(
            tech, held_rows, name, terminal, native, centred, held.get(name, "")
        )

    pin_windows(
        terminals,
        choices_at,
        caps,
        exported,
        rails,
        window_of,
        option_rows,
        constraints,
    )


def _anchored_nodes(
    read: Read,
    held_rows: RowsHeld,
    constraints: Constraints,
) -> None:
    """Each node where ``anchors`` holds it, across the rows from its pin's
    row's offset, across the frames from its frame's."""
    request = read.request
    graph, nodes, terminals, runs, continued = (
        read.graph,
        read.nodes,
        read.terminals,
        read.runs,
        read.continued,
    )
    pin_rows, pin_frames, rows_at = (
        held_rows.pin_rows,
        held_rows.pin_frames,
        held_rows.rows_at,
    )
    for node, axis, value, reason in anchors(
        request, graph, nodes, terminals, runs, continued
    ):
        variable = node + "." + axis
        # A wire that continues a rail starts at the rail's middle, which
        # moves with the rail's row, and at its end, which moves with its
        # frame.
        base = (pin_rows if axis == "y" else pin_frames).get(node, "$zero")
        value -= rows_at.get(base, 0)
        constraints.add(base, variable, value, reason, (node,))
        constraints.add(variable, base, -value, reason, (node,))


def _cell_edges(
    read: Read,
    held_rows: RowsHeld,
    pad_sets: _Pads,
    constraints: Constraints,
    option_rows: OptionRows,
) -> None:
    """The cell's edges, beyond every node's pads, by option where the
    solve chooses them (`edges`)."""
    request = read.request
    boundaries = read.boundaries
    placed, rows_at = held_rows.placed, held_rows.rows_at
    caps, choice_at = pad_sets.caps, pad_sets.choice_at
    caps_of, choices_at = pad_sets.caps_of, pad_sets.choices_at
    # The cell's edges hold each choice's pads at each node where its option
    # holds, an edge being a max of the pads, and always as far as the least
    # of each group's reach, which any way does, read by the groups that the
    # vias form without statements, each alone (`free_groups`).
    by_option = {
        node: [{c.name: k} for c in choices_at(node) for k in range(len(c.options))]
        for node in choice_at
    }
    least = {
        node: [picks for _, picks in free_groups(choices_at(node), node)]
        for node in choice_at
    }
    flat = {
        n: [*picks, *chain.from_iterable(least[n])] for n, picks in by_option.items()
    }
    edge_rows = {n: [[] for _ in picks] for n, picks in flat.items()}

    def edge_option(node: str, i: int, difference: Difference) -> None:
        edge_rows[node][i].append(difference)

    edges(
        request,
        constraints,
        caps,
        boundaries.values(),
        placed,
        rows_at,
        {n: [caps_of(n, pick) for pick in picks] for n, picks in flat.items()},
        edge_option,
        tech=read.tech,
    )
    for node, picks in by_option.items():
        at = len(picks)
        for group in least[node]:
            free = edge_rows[node][at : at + len(group)]
            at += len(group)
            for difference in edge_bounds(free):
                constraints.add(*difference)
        for pick, rows in zip(picks, edge_rows[node], strict=False):
            option_rows.of(pick).extend(rows)


def _extents(
    read: Read,
    held_rows: RowsHeld,
    pad_sets: _Pads,
    footprints: Sequence[Footprint],
    local_segments: Mapping[str, Footprint],
) -> tuple[dict[str, list[Footprint]], dict[str, list[Footprint]]]:
    """The footprints of each node, segment and object, which the orders
    keep apart (`OrderSpaces`): a node's pads, a segment's own and its
    ends', and an object's box, which moves with its row and frame; and each
    segment's own, which an order of its items' own shapes keeps apart
    (`SpatialOrder.own`)."""
    graph, names, alias, layers, objects = (
        read.graph,
        read.names,
        read.alias,
        read.layers,
        read.objects,
    )
    rows_at, object_rows, object_frames = (
        held_rows.rows_at,
        held_rows.object_rows,
        held_rows.object_frames,
    )
    caps, choice_ids, choice_at, choice_fps = (
        pad_sets.caps,
        pad_sets.choice_ids,
        pad_sets.choice_at,
        pad_sets.choice_fps,
    )
    extents: dict[str, list[Footprint]] = {n: [] for n in names}
    for f in (
        *[f for f in footprints if f.owner not in local_segments],
        *local_segments.values(),
    ):
        extents[f.owner].append(f)
    for n in graph.nodes:
        extents[n.name].extend(
            placing.at(n.name, n.name, s, frozenset((alias[n.name],)))
            for s in caps[n.name]
            if id(s) not in choice_ids
        )
        for v in choice_at.get(n.name, ()):
            extents[n.name].extend(
                f if n.name == v else replace(f, owner=n.name)
                for f in choice_fps[v]
                if n.name == v or f.layer in layers[n.name]
            )
    own = {s.name: list(extents[s.name]) for s in graph.segments}
    for s in graph.segments:
        extents[s.name].extend(extents[s.start] + extents[s.end])
    for name, o in objects.items():
        # Across the rows, from the offset of the row that the object is of;
        # across the frames, from its frame's.
        rect = o.rect
        row = object_rows.get(name)
        at = rows_at.get(row, 0) if row else 0
        across = object_frames.get(name, "$zero")
        dx = rows_at.get(across, 0)
        extents[name] = [
            Footprint(
                name,
                "",
                "",
                Expr(across, rect.x0 - dx),
                Expr(row or "$zero", rect.y0 - at),
                Expr(across, rect.x1 - dx),
                Expr(row or "$zero", rect.y1 - at),
            )
        ]
    return extents, own


def _orders(
    read: Read,
    held_rows: RowsHeld,
    constraints: Constraints,
    extents: Mapping[str, list[Footprint]],
    own: Mapping[str, list[Footprint]],
    clustered: Clusters | None,
    choices: Sequence[CutChoice],
    completing: bool,
) -> tuple[int, OrderSpaces, tuple[SpatialOrder, ...]]:
    """The graph's orders (`graph_orders`), its correspondences and its
    reaching ends' pulls, which break the solve's ties after the cell's
    edges; the space that a layerless object keeps, what the orders keep
    apart by, and the orders that the layout states of those that a
    picture leaves open (`held_orders`)."""
    request = read.request
    tech, graph, nodes, terminals, reaching = (
        read.tech,
        read.graph,
        read.nodes,
        read.terminals,
        read.reaching,
    )
    widened_by, objects, spaced = read.widened_by, read.objects, read.spaced
    rows_at, pin_rows, pin_frames = (
        held_rows.rows_at,
        held_rows.pin_rows,
        held_rows.pin_frames,
    )
    # The space that a layerless object keeps from everything, as the
    # layout draws two nets' shapes apart (`Tech.drawn_space`).
    default_space = max(
        (tech.drawn_space(s.layer) for s in graph.segments), default=tech.grid
    )
    # The arrays' rule, held by the rooms that the pass takes.
    order_spaces = OrderSpaces(
        tech,
        extents,
        own,
        widened_by,
        objects,
        default_space,
        spaced,
        (clustered or Clusters()).held(choices),
        {},
        {},
    )
    stated_held = held_orders(request, graph, completing=completing)
    graph_orders(constraints, graph, order_spaces, stated_held)
    correspondences(constraints, graph, nodes, terminals, pin_rows, pin_frames, rows_at)
    pulls = reach(constraints, graph, reaching)
    # The solve's own variables break its ties before the graph's
    # coordinates: the cell's edges, by side, then the pulls' distances as
    # reach adds them, where they came when ties went by name ($ sorts
    # first), which the ends were drawn with. No layout depends on it today:
    # the pulls after the coordinates draw the same.
    constraints.ties = [
        *(f"${side}" for side in ("bottom", "left", "right", "top")),
        *pulls,
        *constraints.ties,
    ]
    if len({a.name for a in graph.accesses}) != len(graph.accesses) or any(
        not a.name or a.name.startswith("$") for a in graph.accesses
    ):
        raise LayoutError("native accesses need unique names")
    return default_space, order_spaces, stated_held


def _accesses_bounded(
    read: Read,
    held_rows: RowsHeld,
    pad_sets: _Pads,
    default_space: int,
) -> tuple[dict[str, list[CutChoice]], partial[tuple[list[Edge], list[AccessBound]]]]:
    """The accesses whose cuts the solve chooses, with their choices; and
    the accesses' bounds by native metal in their lanes, by the proofs
    that the caller gives (`graph_rows.access_bounds`)."""
    tech, graph, nodes, terminals, base_shapes, spaced = (
        read.tech,
        read.graph,
        read.nodes,
        read.terminals,
        read.base_shapes,
        read.spaced,
    )
    rows_at, shape_rows, shape_frames = (
        held_rows.rows_at,
        held_rows.shape_rows,
        held_rows.shape_frames,
    )
    caps, choices_at = pad_sets.caps, pad_sets.choices_at
    # What is drawn before the routing, by layer, in its order.
    drawn_by_layer: dict[str, list[Shape]] = {}
    for shape in base_shapes:
        drawn_by_layer.setdefault(shape.layer, []).append(shape)

    # The accesses whose landing, or the vias of whose envelope, the solve
    # chooses the cuts of, with every such choice: their bounds are by
    # option (`site_picks`).
    access_choice: dict[str, list[CutChoice]] = {}
    for access in graph.accesses:
        found = choices_at(access.landing, access.pin, *access.envelope)
        if found:
            access_choice[access.name] = found

    # The shapes and pins as placed, which the accesses' bounds read, for
    # the room too, after the single-cut pass moves them with its rows.
    placed_shapes, placed_terminals = base_shapes, dict(terminals)

    bounds = partial(
        graph_rows.access_bounds,
        Lanes(
            tech,
            graph,
            nodes,
            caps,
            access_choice,
            placed_shapes,
            placed_terminals,
            drawn_by_layer,
            default_space,
            spaced,
            shape_rows,
            shape_frames,
            rows_at,
        ),
    )
    return access_choice, bounds


def assembled(
    read: Read,
    held_rows: RowsHeld,
    pins: Mapping[str, Shape],
    choices: Sequence[CutChoice],
    clustered: Clusters | None,
    completing: bool,
) -> Assembled:
    """The graph's relations in the one solve, with the footprints and
    the pads that they place (`Assembled`), in the graph's order; its
    stated orders held as a pass that completes the graph's open orders
    holds them, where ``completing`` (`held_orders`)."""
    tech, graph = read.tech, read.graph
    rows_at, free_rows = held_rows.rows_at, held_rows.free_rows
    constraints = Constraints(
        tech.grid, {k: v for k, v in rows_at.items() if k not in free_rows}
    )
    # Ties in the metric solve's objective go by the graph's order, which a
    # picture gives in reading order and authored code as it adds things:
    # the same whatever the objects are called.
    constraints.ties = [f"{n.name}.{axis}" for n in graph.nodes for axis in "xy"]
    footprints: list[Footprint] = []
    pad_sets, sized_landings, around, within, left_out, option_rows = _pads(
        read, pins, choices
    )
    for n in graph.nodes:
        if isinstance(n, Via):
            pads, sized, stated_regions = _via_pads(
                read, pad_sets, n, sized_landings, around, within, left_out
            )
            _via_placed(
                read,
                pad_sets,
                n,
                pads,
                sized,
                stated_regions,
                constraints,
                footprints,
                option_rows,
            )
    _ends_widened(read)
    _segment_footprints(read, pad_sets, constraints, footprints)
    footprints, local_segments = _run_footprints(
        read, pad_sets, constraints, footprints, option_rows
    )
    _joins(read, footprints)
    _windows(read, held_rows, pad_sets, within, option_rows, constraints)
    _anchored_nodes(read, held_rows, constraints)
    _cell_edges(read, held_rows, pad_sets, constraints, option_rows)
    extents, own = _extents(read, held_rows, pad_sets, footprints, local_segments)
    default_space, order_spaces, stated_held = _orders(
        read, held_rows, constraints, extents, own, clustered, choices, completing
    )
    access_choice, bounds = _accesses_bounded(read, held_rows, pad_sets, default_space)
    return Assembled(
        constraints,
        footprints,
        local_segments,
        pad_sets,
        option_rows,
        around,
        order_spaces,
        stated_held,
        access_choice,
        bounds,
        partial(_shape_moving, constraints, held_rows),
        # Before the solve and any fill, so that what the proof takes as
        # one conductor is what the fills and the candidates do.
        proofs.native_joints(tech, graph, read.terminals, footprints, read.base_shapes),
    )


def _shape_moving(
    constraints: Constraints, held_rows: RowsHeld, owner: str, shape: Shape
) -> Footprint:
    """``shape``, ``owner``'s, drawn before the routing, moving with its
    row and its frame."""
    return placing.moving(
        constraints,
        owner,
        shape,
        held_rows.shape_rows,
        held_rows.rows_at,
        held_rows.shape_frames,
    )
