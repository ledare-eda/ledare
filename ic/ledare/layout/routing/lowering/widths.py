"""A technique, the widths: the segments of a net that a width sizes, and
the arrays that fill a via's cuts where segments of a stated width meet
it."""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import replace

from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph, Segment, Via, Width
from ic.ledare.layout.routing.lowering.graph_rows import Track
from ic.ledare.layout.routing.lowering.placing import um
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.statements import routed_width_problem, widened, width_problem
from ic.ledare.layout.tech import Tech


def widths(
    request: Request,
    graph: Graph,
    nets: Mapping[str, str],
    pins: Mapping[str, Shape],
    drawn: Sequence[Shape],
    *,
    tech: Tech,
) -> tuple[Graph, frozenset[str], dict[str, str]]:
    """``graph`` with each segment of a net that a width (``Graph.widths``)
    sizes, on a metal from m2 up, or on one that the width's layers name,
    that wide: the segments that widths size, and for each, its width as a
    reason says it (``1.5 um wide by width supplies``). Refused where a
    width can't mean anything: without a unique name, as written wrongly
    (``width_problem``), naming a layer that isn't a metal from m2 up,
    naming a net that neither the graph nor its pins nor what is drawn
    before it has, sizing a net that another width sizes too, an odd number
    of grid steps (a wire is centred on its points), narrower than a
    layer's least width where it sizes a segment there, against a segment's
    own ``width``, sizing no segment, or a net of another width already
    stated to the layout. A layer that it names on which a net has no
    segment here, finish checks in the whole cell."""
    if not graph.widths:
        return graph, frozenset(), {}
    by_net = _widths_by_net(request, graph, nets, pins, drawn, tech=tech)
    upper = set(tech.metals[1:])
    segments: list[Segment] = []
    stated: set[str] = set()
    sized: dict[str, str] = {}
    used: set[str] = set()
    for s in graph.segments:
        w = by_net.get(nets[s.start])
        if w is None or s.layer not in upper:
            segments.append(s)
            continue
        if w.layers and s.layer not in w.layers:
            # A metal that the width leaves out: the least, or the
            # segment's own.
            segments.append(s)
            continue
        what = w.name if w.name.startswith("width(") else f"width {w.name}"
        if w.nm < tech.width(s.layer):
            raise LayoutError(
                f"{what}: {s.name} on {s.layer} would be {um(w.nm)} um wide, under "
                f"{s.layer}'s least width, {um(tech.width(s.layer))} um"
            )
        if s.width and s.width != w.nm:
            raise LayoutError(
                f"{what}: {s.name} is {um(s.width)} um wide by its own width, not "
                f"{um(w.nm)} um: a net's wires are one width"
            )
        segments.append(replace(s, width=w.nm))
        stated.add(s.name)
        sized[s.name] = f"{um(w.nm)} um wide by {what}"
        used.add(w.name)
    for w in graph.widths:
        what = w.name if w.name.startswith("width(") else f"width {w.name}"
        if w.name not in used:
            raise LayoutError(
                f"{what}: {', '.join(w.nets)} {'has' if len(w.nets) == 1 else 'have'} "
                f"no segment on {', '.join(w.layers or tech.metals[1:])}, so it "
                "sizes nothing"
            )
    # A layer that the width names, on which a net has no segment here, may
    # be drawn by another lowering of the cell, before or after this one, or
    # hold only its vias' pads: finish checks that each net has metal there,
    # a wire or a via's pad, and a wire on one of them, in the whole cell
    # (techniques.narrow_wires).
    return replace(graph, segments=tuple(segments)), frozenset(stated), sized


def _widths_by_net(
    request: Request,
    graph: Graph,
    nets: Mapping[str, str],
    pins: Mapping[str, Shape],
    drawn: Sequence[Shape],
    *,
    tech: Tech,
) -> dict[str, Width]:
    """The width that sizes each net, of ``graph``'s widths (`widths`), each
    refused where it can't mean anything apart from the segments that it
    sizes: without a unique name, as written wrongly, naming a net that
    neither the graph nor its pins nor what is drawn before it has, an odd
    number of grid steps, sizing a net that another width sizes too, or a
    net of another width already stated to the layout."""
    known = {*nets.values(), *(s.net for s in pins.values()), *(s.net for s in drawn)}
    names = [w.name for w in graph.widths]
    by_net: dict[str, Width] = {}
    for w in graph.widths:
        what = w.name if w.name.startswith("width(") else f"width {w.name}"
        if not w.name or w.name.startswith("$") or names.count(w.name) > 1:
            raise LayoutError(
                f"width {w.name!r}: widths need unique, nonempty names without a $ "
                "prefix"
            )
        wrong = width_problem(w.nets, w.nm, w.layers)
        if wrong:
            raise LayoutError(f"{what}: {wrong}")
        unknown = sorted(set(w.nets) - known)
        if unknown:
            raise LayoutError(
                f"{what}: {' and '.join(unknown)} "
                f"{'is' if len(unknown) == 1 else 'are'} no net of the graph, its "
                "pins or what is drawn before it"
            )
        if w.nm % (2 * tech.grid):
            raise LayoutError(
                f"{what}: {um(w.nm)} um is an odd number of {tech.name}'s "
                f"{tech.grid} nm grid steps, which a wire centred on its points "
                "can't be"
            )
        for net in w.nets:
            other = by_net.setdefault(net, w)
            if other is not w:
                raise LayoutError(
                    f"{what}: {net} is sized by {other.name} too: a net's wires are "
                    "one width"
                )
        # A layer that no width sizes (statements.layers_problem), or a net
        # that the layout states otherwise; a picture's width is named as
        # its statement is written, which the message begins with.
        wrong = routed_width_problem(
            tech,
            request.circuit.module,
            request.circuit.name,
            request.placed.frozen,
            request.stated,
            widened(w.nets, w.nm, w.layers),
        )
        if wrong:
            raise LayoutError(wrong if wrong.startswith(what) else f"{what}: {wrong}")
    return by_net


def named(widths: Sequence[Width], net: str) -> str:
    """The width that sizes ``net``, as a message names it."""
    w = next(w for w in widths if net in w.nets)
    return w.name if w.name.startswith("width(") else f"width {w.name}"


def arrays(
    tech: Tech,
    via: Via,
    meeting: Sequence[Segment],
    stated: frozenset[str],
    continuing: frozenset[str],
    terminals: Mapping[str, Shape],
    rails: Collection[str],
    tracks: Mapping[str, Track],
    left: Collection[str] = (),
    around: Mapping[str, Mapping[str, int]] | None = None,
) -> dict[str, Rect]:
    """The regions about ``via``'s point that its cuts fill with arrays
    (``primitives.via``), by cut: where segments of a stated width meet it.
    A cut between two layers is an array where every segment that meets
    the via on those layers has a stated width, the square of the narrowest
    of them, or with none there, of the narrowest of the via's others; a
    tap row's rail that it lands on, or the track that a landing stands on,
    bounds it across too, but a contact's window, whose metal is the rows',
    has no array, nor does a segment of its layer's least width there: a
    contact's via is one cut here, which ``contact_cuts`` fills after the
    solve with as many as fit within the rows' metal and its segment. A
    wire that continues a rail is as wide as the rail is tall, which it
    states as a segment's width does. A via that no segment of a stated
    width meets is one cut at every layer here. ``left`` are
    the metals that the via's net's width leaves out (``layers=``): a cut
    to one of them is one cut, even where the via's pad is its only metal
    there, so that the pad on that layer is one cut's, as narrow as the net
    stays there. ``meeting`` are the segments that meet the via's point.
    For the first via above a matched device's metal (``around``,
    `matched_vias`), whose pads enclose its cuts by the PDK's figure, a
    region is wider, by twice the figure's excess over the layers' own
    enclosure, along a wire and across a track, so that it holds as many
    cuts as another via's there and its pads reach past the wire by the
    excess; across a tap row's rail, whose metal holds the pads, at most as
    tall as the rail, which the rows draw as much taller on a matched net
    (`rows.native._rail_width`)."""
    if not stated:
        return {}
    widths = [s.width for s in meeting if s.name in stated]
    if not widths:
        return {}
    track = tracks.get(via.name)
    regions: dict[str, Rect] = {}
    bottom = via.bottom
    for cut in tech.stack(via.bottom, via.top):
        low, high = bottom, cut.above
        bottom = cut.above
        here = [s for s in meeting if s.layer in (low, high)]
        if any(s.name not in stated | continuing for s in here):
            continue
        if low in left or high in left:
            continue
        side = min([s.width for s in here] or widths)
        across = side
        at = terminals.get(via.at) if via.at is not None else None
        if at is not None and at.layer in (low, high):
            if via.at not in rails:
                continue
            # Along the rail, as wide as the wires; across it, as tall as
            # the rail, which holds the pads.
            across = min(across, at.rect.height)
        if via.on is not None and low == via.bottom and track is not None:
            if track.run is None or track.run[0].name not in stated:
                continue
            across = min(across, track.run[0].width)
        # The inset by which the figure holds the array, past the layers'
        # own (`primitives.array_inset`).
        joined = [layer for layer in (low, high) if layer in tech.conductors]
        excess = primitives.array_inset(
            tech, cut.name, joined, (around or {}).get(cut.name)
        ) - primitives.array_inset(tech, cut.name, joined)
        if excess > 0:
            side += 2 * excess
            across += 2 * excess
            if at is not None and at.layer in (low, high):
                # A rail's metal holds the pads across it.
                across = min(across, at.rect.height)
        regions[cut.name] = Rect(-side // 2, -across // 2, side // 2, across // 2)
    return regions
