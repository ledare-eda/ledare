"""The routing's shapes, once the rows are placed (`wires`): "m1" straps
from the terminals to their tracks or rails, the "m2" tracks with the vias
that straps land on, the crossings, and the "m3" columns with their vias
to their tracks and rails.

It relies on `drawing` to have placed the rows, with their terminals, and
each channel's track 0 (`PackedChannel.y0`), so that track k is at
y0 + k * `Dimensions.pitch`. A strap runs from its terminal to the middle of its
segment's track, which `mirroring.seg` finds from the nets split at the
axis, or to the middle of its rail. Straps of a segment in a channel that
are closer together than `Dimensions.landing` land on one via at their
middle, rounded towards the axis so that it is its mirror image's image,
with an "m1" bridge between them. A column reaches from its lowest via to
its highest, and a twin's (see `mirroring`) as far as its twin's vias too,
so that the two are alike. The pins of ports, and the columns of ports'
twins, which reach beyond those vias as each port's `Port` says (over the
cell's height, or on to its top or bottom edge), are `drawing`'s.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence

from ic.ledare.layout import mos, primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.channels import PackedChannel
from ic.ledare.layout.rows.crossing import twist_shapes
from ic.ledare.layout.rows.dimensions import Dimensions
from ic.ledare.layout.rows.mirroring import seg
from ic.ledare.layout.rows.plan import RowsError, Seg
from ic.ledare.layout.rows.routing import End, ShieldColumn
from ic.ledare.layout.tech import Tech


def wires(
    tech: Tech,
    placed: Sequence[mos.Row],
    ends: Sequence[End],
    split: Collection[str],
    channels: Mapping[int, PackedChannel],
    columns: Mapping[Seg, list[int]],
    routing: Dimensions,
    rails: Mapping[int, str],
    twins: Mapping[str, str],
) -> list[Shape]:
    """Straps from the terminals to their tracks or rails, the tracks, and
    the columns with their vias; the nets in `split` routed on each side of
    the axis apart."""
    shapes: list[Shape] = []
    track_y: dict[tuple[int, Seg], int] = {}
    for c, channel in channels.items():
        for track in channel.tracks:
            y = channel.y0 + track.index * routing.pitch
            track_y[(c, track.seg)] = y
            shapes.append(
                Shape(
                    "m2",
                    Rect(
                        track.x0,
                        y - routing.track // 2,
                        track.x1,
                        y - routing.track // 2 + routing.track,
                    ),
                    track.seg.net,
                )
            )
    # Straps, and vias to their tracks: one via for straps of a net that
    # are too close together for two, with a bridge between the straps.
    landings: dict[tuple[int, Seg], list[Rect]] = defaultdict(list)
    for end in ends:
        # Where the terminal is now that its row is placed.
        t = placed[end.row].terminals[end.index]
        strap = t.strap
        if end.rail >= 0:
            rail = placed[end.rail].rail
            assert rail is not None
            y = rail.cy
        else:
            key = (end.channel, seg(split, t.net, strap.cx))
            y = track_y[key]
            landings[key].append(strap)
        if end.facing_up:
            rect = Rect(strap.x0, strap.y0, strap.x1, max(strap.y1, y))
        else:
            rect = Rect(strap.x0, min(strap.y0, y), strap.x1, strap.y1)
        shapes.append(Shape("m1", rect, t.net))
    for (channel, s), straps in landings.items():
        y = track_y[(channel, s)]
        net = s.net
        for cluster in _clusters(sorted(straps, key=lambda r: r.cx), routing.landing):
            # Their middle, rounded towards the axis, as its mirror image's
            # is.
            total = sum(r.cx for r in cluster)
            x = tech.snap_down(abs(total) // len(cluster))
            x = -x if total < 0 else x
            shapes.extend(
                primitives.via(tech, "m1", "m2", x, y, net, landed=("m1", "m2"))
            )
            if len(cluster) > 1:
                pad = routing.via1_m1.height
                shapes.append(
                    Shape(
                        "m1",
                        Rect(
                            min(r.x0 for r in cluster),
                            y - pad // 2,
                            max(r.x1 for r in cluster),
                            y - pad // 2 + pad,
                        ),
                        net,
                    )
                )
    # The crossings, and the y at which each side's column meets them.
    crossings: dict[Seg, list[int]] = defaultdict(list)
    for channel in channels.values():
        for twist in channel.twists:
            drawn, meets = twist_shapes(
                twist,
                channel.y0 + twist.lower * routing.pitch,
                channel.y0 + twist.upper * routing.pitch,
                columns,
                routing,
            )
            shapes.extend(drawn)
            for s, ys in meets.items():
                crossings[s] += ys
    # Columns, with vias to their segment's tracks (and crossing) and to
    # their net's rails. A twin's column reaches as far as its twin's does,
    # so that the two are alike.
    track_points: dict[Seg, list[int]] = {}
    rail_points: dict[Seg, list[int]] = {}
    for s in columns:
        net, part = s
        ys = [y for (c, other), y in track_y.items() if other == s]
        across = Seg(net, "X")
        ys += [y for (c, other), y in track_y.items() if part and other == across]
        track_points[s] = ys + crossings.get(s, [])
        rail_points[s] = [
            rail.cy
            for i, n in rails.items()
            if n == net and not part
            for rail in [placed[i].rail]
            if rail is not None
        ]
    for s, xs in columns.items():
        net, _ = s
        points = track_points[s] + rail_points[s]
        if not points:
            continue
        if net in twins:
            twin = Seg(twins[net])
            points += track_points.get(twin, []) + rail_points.get(twin, [])
        low, high = min(points), max(points)
        for x in xs:
            for y in track_points[s]:
                shapes.extend(
                    primitives.via(tech, "m2", "m3", x, y, net, landed=("m2", "m3"))
                )
            for y in rail_points[s]:
                shapes.extend(
                    primitives.via(tech, "m1", "m3", x, y, net, landed=("m1", "m3"))
                )
            shapes.append(
                Shape(
                    "m3",
                    Rect(
                        x - routing.column // 2,
                        low - routing.column // 2,
                        x - routing.column // 2 + routing.column,
                        high + routing.column // 2,
                    ),
                    net,
                )
            )
    return shapes


def shield_wires(
    tech: Tech,
    columns: Sequence[ShieldColumn],
    shapes: Sequence[Shape],
    placed: Sequence[mos.Row],
    rails: Mapping[int, str],
    routing: Dimensions,
) -> list[Shape]:
    """Flank the actual victim extents, connecting shields only to tap rails.

    Merge overlapping shields at one x; disjoint extents stay disjoint. Shields
    never add tracks or land on the supply net's ordinary channel tracks.
    """
    intervals: dict[tuple[str, int], list[tuple[int, int]]] = defaultdict(list)
    for column in columns:
        victim = [
            s.rect
            for s in shapes
            if s.layer == "m3"
            and s.net == column.victim.net
            and s.rect.cx == column.victim_x
            and s.rect.width == routing.column
        ]
        if not victim:
            raise RowsError(f"{column.victim} has no drawn column to shield")
        extent = Rect.bounding(victim)
        intervals[column.net, column.x].append((extent.y0, extent.y1))
    drawn: list[Shape] = []
    for (net, x), spans in sorted(intervals.items()):
        merged: list[tuple[int, int]] = []
        for low, high in sorted(spans):
            if merged and low <= merged[-1][1]:
                merged[-1] = (merged[-1][0], max(high, merged[-1][1]))
            else:
                merged.append((low, high))
        for low, high in merged:
            contacts = [
                rail.cy
                for i, n in rails.items()
                for rail in [placed[i].rail]
                if n == net and rail is not None and low <= rail.cy <= high
            ]
            if not contacts:
                raise RowsError(
                    f"shield {net} at x = {x / 1000:g} um has no tap rail in its extent"
                )
            drawn.append(
                Shape(
                    "m3",
                    Rect(
                        x - routing.column // 2,
                        low,
                        x + routing.column // 2,
                        high,
                    ),
                    net,
                )
            )
            for y in contacts:
                drawn.extend(
                    primitives.via(tech, "m1", "m3", x, y, net, landed=("m1", "m3"))
                )
    return drawn


def _clusters(straps: list[Rect], clearance: int) -> list[list[Rect]]:
    """`straps`, sorted by x, in groups whose neighbours are closer than
    `clearance`."""
    groups: list[list[Rect]] = []
    for strap in straps:
        if groups and strap.cx - groups[-1][-1].cx < clearance:
            groups[-1].append(strap)
        else:
            groups.append([strap])
    return groups
