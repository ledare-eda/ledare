# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Intent-selected net comparisons in an explicitly chosen physical frame.

Compare exact rectangle unions, not summed shape areas. Nearby metal is clipped
to the union of both routes' projected neighborhoods in the first net's frame.
The radius is a viewing scope, not a field-solver cutoff. No geometry is changed.
"""

from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Literal

from ledare.circuit.circuit_pb2 import Package
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.routing import inspection_pb2
from ledare.layout.routing.assistance import MatchedNets
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.messages import drawn_of_message
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.routing.lowering.rows_messages import shape_of_message
from ledare.layout.rows.placed_pb2 import Rows
from ledare.schematic.schematic import Block

NamedShape = tuple[str, Shape]


@dataclass(frozen=True)
class Frame:
    """Chosen physical comparison, independent of schematic net correspondence."""

    transform: Literal["mirror_x", "mirror_y", "half_turn"]
    x_sum_nm: int
    y_sum_nm: int

    def __post_init__(self) -> None:
        if type(self.x_sum_nm) is not int or type(self.y_sum_nm) is not int:
            raise ValueError("comparison frame requires integer nm coordinates")
        if self.transform not in ("mirror_x", "mirror_y", "half_turn"):
            raise ValueError(f"unsupported comparison transform: {self.transform}")

    def rect(self, r: Rect) -> Rect:
        x0, x1 = r.x0, r.x1
        y0, y1 = r.y0, r.y1
        if self.transform in ("mirror_x", "half_turn"):
            x0, x1 = self.x_sum_nm - x1, self.x_sum_nm - x0
        if self.transform in ("mirror_y", "half_turn"):
            y0, y1 = self.y_sum_nm - y1, self.y_sum_nm - y0
        return Rect(x0, y0, x1, y1)


def open_lowered(paths: Sequence[str]) -> tuple[Block, Drawn, Rows]:
    """What a layout's build drew of its routing, for `inspect`: its
    schematic, the lowering's drawing and the rows that it drew on, of the
    files of the layout target's output group `lowered` at the runfiles paths
    `paths`, as `$(rlocationpaths ...)` gives them. They hold what the block's
    own lowering and rows drew, and nothing inside a cell that the rows
    place, a subcell's or a block's."""
    from python.runfiles import runfiles  # noqa: PLC0415

    in_runfiles = runfiles.Create()

    def read(suffix: str) -> bytes:
        named = [path for path in paths if path.endswith(suffix)]
        if len(named) != 1:
            raise ValueError(
                f"a layout's lowered files have one *{suffix}, not {len(named)}: "
                f"{', '.join(paths) or 'no file'}"
            )
        found = in_runfiles.Rlocation(named[0]) if in_runfiles is not None else None
        if not found:
            raise FileNotFoundError(f"{named[0]} is in no runfiles")
        return Path(found).read_bytes()

    return (
        Block.of_package(Package.FromString(read("_circuit.binpb"))),
        drawn_of_message(lowering_pb2.Drawn.FromString(read("_drawn.binpb"))),
        Rows.FromString(read("_lowered_rows.binpb")),
    )


def pair_name(net: str, counterpart: str) -> str:
    """A net and its counterpart as the report names them: joined by "+", as
    a reference joins a set's members (proposals/done/names_and_terminals.md,
    "References"), where "/" would read as a path, `a+b`; a net that is its
    own counterpart by its one name."""
    return net if net == counterpart else f"{net}+{counterpart}"


def _intersection(a: Rect, b: Rect) -> Rect | None:
    if not a.overlaps(b):
        return None
    return Rect(max(a.x0, b.x0), max(a.y0, b.y0), min(a.x1, b.x1), min(a.y1, b.y1))


def difference(a: Sequence[Rect], b: Sequence[Rect] = ()) -> tuple[Rect, ...]:
    """Canonical disjoint cover of union(a) minus union(b), in integer nm."""
    xs = sorted({x for r in (*a, *b) for x in (r.x0, r.x1)})
    result: list[Rect] = []
    active: dict[tuple[int, int], Rect] = {}
    for x0, x1 in zip(xs, xs[1:]):
        aa = [r for r in a if r.x0 <= x0 and x1 <= r.x1]
        bb = [r for r in b if r.x0 <= x0 and x1 <= r.x1]
        ys = sorted({y for r in (*aa, *bb) for y in (r.y0, r.y1)})
        spans: list[tuple[int, int]] = []
        for y0, y1 in zip(ys, ys[1:]):
            if any(r.y0 <= y0 and y1 <= r.y1 for r in aa) and not any(
                r.y0 <= y0 and y1 <= r.y1 for r in bb
            ):
                if spans and spans[-1][1] == y0:
                    spans[-1] = spans[-1][0], y1
                else:
                    spans.append((y0, y1))
        current = {
            span: Rect(active[span].x0 if span in active else x0, span[0], x1, span[1])
            for span in spans
        }
        result.extend(r for span, r in active.items() if span not in current)
        active = current
    return tuple(sorted((*result, *active.values())))


def _comparison(
    a: Sequence[NamedShape],
    b: Sequence[NamedShape],
    *,
    net: str,
    counterpart: str,
    layer: str,
    environment: bool,
) -> inspection_pb2.Comparison:
    aa, bb = [s.rect for _, s in a], [s.rect for _, s in b]
    result = inspection_pb2.Comparison(
        role=(
            inspection_pb2.Comparison.ENVIRONMENT
            if environment
            else inspection_pb2.Comparison.ROUTE
        ),
        net=net,
        counterpart=counterpart,
        layer=layer,
        area_nm2=sum(r.area for r in difference(aa)),
        counterpart_area_nm2=sum(r.area for r in difference(bb)),
    )
    for side, rects, sources in (
        (False, difference(aa, bb), a),
        (True, difference(bb, aa), b),
    ):
        for r in rects:
            result.differences.add(
                counterpart_only=side,
                x0=r.x0,
                y0=r.y0,
                x1=r.x1,
                y1=r.y1,
                owners=sorted({owner for owner, s in sources if s.rect.overlaps(r)}),
            )
    return result


def inspect(
    block: Block,
    drawn: Drawn,
    native: Rows | Sequence[NamedShape],
    *,
    net: str,
    frame: Frame,
    layers: Sequence[str],
    radius_nm: int,
) -> inspection_pb2.Inspection:
    """Compare an intended pair and mapped surroundings, retaining source owners.

    ``drawn`` is what the lowering drew, its shapes and runs: the lowering's
    `Drawn`, as the drawing program writes it (``--drawn``, a drawer's
    ``DrawnLayout.lowered``), and no other drawing, a TypeError naming it
    else, the Python lowering's `DrawnGraph` and the message not decoded
    among them.

    The rows' message that the lowering drew on (rows/placed.proto's `Rows`,
    the drawing program's ``--lowered-rows``, a drawer's
    ``DrawnLayout.lowered_rows``) supplies its rows' shapes, drawn before the
    lowering, with stable geometric names. For other placed primitives, pass
    all pre-lowering/environment geometry as
    (owner, Shape) pairs, in the same frame and flat schematic as drawn. This is
    a supplied snapshot, not a scan of all metal in a hierarchy or finished cell.
    Rows that place a subcell are refused, as neither they nor ``drawn`` hold its
    metal.
    Run aliases are candidate provenance for a coalesced shape, not attribution
    of each residual rectangle to exactly one original syntactic segment.
    Layers are explicit: callers may include metal, vias or device conductors.
    Unmapped labeled geometry is reported, never assumed to be self-symmetric.
    """
    if (
        type(radius_nm) is not int
        or radius_nm < 0
        or not layers
        or len(set(layers)) != len(layers)
    ):
        raise ValueError("inspection requires a nonnegative radius and distinct layers")
    if not isinstance(drawn, Drawn):
        raise TypeError(
            "inspection reads the lowering's Drawn, as the drawing program writes it "
            f"(DrawnLayout.lowered), not a {type(drawn).__name__}"
        )
    pair = MatchedNets(block, net)
    images = pair.images
    if isinstance(native, Rows):
        # The schematic is flat, so a cell that its rows place is a subcell's.
        subcells = [
            placed.instance
            for row in native.rows
            for placed in row.placed_instances
            if placed.is_subcell
        ]
        if subcells:
            raise LayoutError(
                f"{pair_name(pair.a, pair.b)}: the layout draws a part of itself in "
                f"subcells ({', '.join(subcells)}), whose metal is neither in what its "
                "lowering drew nor among its rows' shapes, so that a comparison would "
                "leave it out: pass all of the layout's shapes in place of the rows"
            )
        native = tuple(
            (
                f"native:{s.layer}:{s.net}:{s.rect.x0},{s.rect.y0},{s.rect.x1},{s.rect.y1}",
                s,
            )
            for s in (
                shape_of_message(m, f"rows.shapes[{i}]")
                for i, m in enumerate(native.shapes)
            )
        )
    if any(not name for name, _ in (*native, *drawn.shapes)):
        raise ValueError("inspection requires named shape owners")
    runs = dict(drawn.runs)
    authored = tuple(
        (alias, s) for owner, s in drawn.shapes for alias in runs.get(owner, (owner,))
    )
    shapes = tuple((n, s) for n, s in (*native, *authored) if s.layer in layers)
    a = tuple((n, s) for n, s in shapes if s.net == pair.a)
    b = tuple(
        (n, Shape(s.layer, frame.rect(s.rect), pair.a))
        for n, s in shapes
        if s.net == pair.b
    )
    if not a or not b:
        raise ValueError(
            f"{pair_name(pair.a, pair.b)}: both nets need geometry on selected layers"
        )
    window = difference([s.rect.grown(radius_nm) for _, s in (*a, *b)])
    report = inspection_pb2.Inspection(
        net=pair.a,
        counterpart=pair.b,
        transform=frame.transform,
        x_sum_nm=frame.x_sum_nm,
        y_sum_nm=frame.y_sum_nm,
        radius_nm=radius_nm,
        layers=sorted(layers),
        selected_for_capacitance=pair.capacitance,
        selected_for_resistance=pair.resistance,
    )
    for layer in sorted(layers):
        aa = [(n, s) for n, s in a if s.layer == layer]
        bb = [(n, s) for n, s in b if s.layer == layer]
        if aa or bb:
            report.comparisons.append(
                _comparison(
                    aa,
                    bb,
                    net=pair.a,
                    counterpart=pair.b,
                    layer=layer,
                    environment=False,
                )
            )
    surroundings: tuple[dict[tuple[str, str], list[NamedShape]], ...] = ({}, {})
    unknown: set[str] = set()
    for reflected, groups in zip((False, True), surroundings, strict=True):
        for owner, shape in shapes:
            if shape.net == (pair.b if reflected else pair.a):
                continue
            r = frame.rect(shape.rect) if reflected else shape.rect
            clips = [c for w in window if (c := _intersection(r, w)) is not None]
            if not clips:
                continue
            if shape.net not in images:
                unknown.add(shape.net or "<unlabeled>")
                continue
            mapped = images[shape.net] if reflected else shape.net
            groups.setdefault((mapped, shape.layer), []).extend(
                (owner, Shape(shape.layer, c, mapped)) for c in clips
            )
    left, right = surroundings
    for neighbor, layer in sorted(left.keys() | right.keys()):
        report.comparisons.append(
            _comparison(
                left.get((neighbor, layer), ()),
                right.get((neighbor, layer), ()),
                net=neighbor,
                counterpart=images[neighbor],
                layer=layer,
                environment=True,
            )
        )
    report.unmapped_nets.extend(sorted(unknown))
    return report


def describe(report: inspection_pb2.Inspection) -> str:
    """Compact source-oriented summary; full residual rectangles stay in proto."""
    lines = [
        f"{pair_name(report.net, report.counterpart)}: {report.transform}, "
        f"radius {report.radius_nm} nm",
        "Geometric differences only; no electrical attribution or matching verdict.",
        "Supplied flat geometry only; owners are candidate construction provenance.",
    ]
    routes = [c for c in report.comparisons if c.role == c.ROUTE]
    if not any(c.differences for c in routes):
        lines.append("  route unions agree on " + ", ".join(c.layer for c in routes))
    for c in report.comparisons:
        if not c.differences:
            continue
        area = sum((d.x1 - d.x0) * (d.y1 - d.y0) for d in c.differences)
        owners = sorted({n for d in c.differences for n in d.owners})
        role = "nearby" if c.role == c.ENVIRONMENT else "route"
        lines.append(
            f"  {role} {pair_name(c.net, c.counterpart)} {c.layer}: "
            f"{area / 1e6:.6f} um^2 differs; " + ", ".join(owners)
        )
    if report.unmapped_nets:
        lines.append("  unpaired geometry: " + ", ".join(report.unmapped_nets))
    return "\n".join(lines)
