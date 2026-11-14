"""Write what the Python's assembly gives on the cases of the crate
`graph_footprints`' tests (graph_footprints_tests.rs), which hold the Rust's
to it: graph_footprints.py's `assembled` of the hand-written drawing
request's first request (testdata/drawing.txtpb), without its order of rows
that it doesn't hold, which the assembly refuses first, and of the reading's
request (request_testing.rs's `rich`), each edited as those tests edit it, on
each PDK that its case names, completing or not, with no choice, the
hand-written decision's choices and clusters, or each choice's every way.
Each case is a line of its name and PDK, then its assembly as text, every
field of it and what it set in its reading, line for line as
assembled_testing.rs writes the Rust's, or the refusal of its reading or its
assembly, by its class and its words.

Usage: assembled_cases <drawing.txtpb> <rows.txtpb> <out.txt>"""

from __future__ import annotations

import sys
from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass
from typing import Literal

from google.protobuf import text_format

from ic.ledare.layout import cell_pb2, statements_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import graph_pb2
from ic.ledare.layout.routing.lowering import (
    graph_footprints,
    lowering_pb2,
    messages,
    open_orders,
    reading,
)
from ic.ledare.layout.routing.lowering.constraints import Constraints, Difference, Edge
from ic.ledare.layout.routing.lowering.graph_footprints import Assembled
from ic.ledare.layout.routing.lowering.graph_rows import Lanes
from ic.ledare.layout.routing.lowering.metric import ConstraintError, Row
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint
from ic.ledare.layout.routing.lowering.reading import Read
from ic.ledare.layout.routing.lowering.results import Clusters, CutChoice
from ic.ledare.layout.routing.lowering.via_choices import every_way
from ic.ledare.layout.routing.lowering.via_rows import OptionRows
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.rows import placed_pb2
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk.pdk import Pdk

_BOTH = ("sky130A", "gf180mcuD")
_SKY = ("sky130A",)
_GF = ("gf180mcuD",)


def main(argv: list[str]) -> None:
    drawing_path, rows_path, out = argv
    with open(drawing_path) as f:
        drawing = text_format.Parse(f.read(), lowering_pb2.Drawing())
    with open(rows_path) as f:
        rows = text_format.Parse(f.read(), placed_pb2.Rows())
    written = _Written(drawing, rows)
    lines: list[str] = []
    for case in _cases():
        for pdk in case.pdks:
            m = case.make(written, pdk)
            case.edit(m, written)
            lines.append(f"-- {case.name} {pdk}")
            lines.extend(_assembled_lines(written, case, m))
    with open(out, "w") as f:
        f.write("".join(f"{line}\n" for line in lines))


# ---------------------------------------------------------------------------
# The requests, as request_testing.rs and the tests' edits make them.


@dataclass(frozen=True)
class _Written:
    """The hand-written drawing request and native rows."""

    drawing: lowering_pb2.Drawing
    rows: placed_pb2.Rows

    def first(self, pdk: str) -> lowering_pb2.Request:
        """The hand-written first request, its rules `pdk`'s, without its
        order of rows that it doesn't hold, which the assembly refuses
        first."""
        m = lowering_pb2.Request()
        m.CopyFrom(self.drawing.first)
        m.rules.CopyFrom(pdks.load(pdk).descriptor)
        del m.graph.orders[:]
        return m

    def rich(self, pdk: str) -> lowering_pb2.Request:
        """The request that the reading's tests read (request_testing.rs's
        `rich`), without that order."""
        m = self.first(pdk)
        m.placed.frozen = False
        m.circuit.module.netlist.nets[:] = ["x", "vss", "a"]
        rows = m.placed.native_rows
        tap = rows.rows.add(name="tap", offset=-400)
        _set(tap.envelope, -1000, -600, 1000, -200)
        tap.rail.name = "tap.rail"
        tap.rail.shape.layer, tap.rail.shape.net = "m1", "vss"
        _set(tap.rail.shape.rect, -1000, -570, 1000, -230)
        tap.rail.region.CopyFrom(tap.rail.shape.rect)
        tap.rail.kind = placed_pb2.Contact.RAIL
        rows.least.append(0)
        m.pins.add(name="tap.rail").shape.CopyFrom(tap.rail.shape)
        _set(m.placed.shapes.add(layer="m1", net="x").rect, -1300, -900, -700, 1300)
        _set(m.placed.shapes.add(layer="m2", net="vss").rect, 2000, -600, 2400, -200)
        g = m.graph
        g.nodes.extend(
            [
                _pin("r", "tap.rail"),
                _boundary("e", "m1", graph_pb2.Boundary.RIGHT),
                _via("L", "m2", "m3", on=("u", "v")),
                _junction("j", "m3"),
                _junction("k", "m2"),
            ]
        )
        # pa's native area required, where the request leaves it automatic.
        g.nodes[0].pin.native_area = graph_pb2.Pin.REQUIRED
        g.segments.extend(
            [
                _segment("c", "m1", "r", "e", continues=True),
                _segment("t", "m3", "L", "j", graph_pb2.Segment.UP),
                _segment("z", "m2", "u", "k"),
            ]
        )
        g.widths.add(name="wide", nets=["x"], nm=400)
        g.spacings.add(name="apart", a=["x"], b=["vss"], times=2)
        spaces = m.stated.add().least_spaces
        spaces.nets[:] = ["x", "vss"]
        spaces.layers[:] = ["m3"]
        spaces.why = "the least"
        widths = m.stated.add().least_widths
        widths.nets[:] = ["x"]
        widths.why = "another relaxation"
        return m


def _set(r: cell_pb2.Rect, x0: int, y0: int, x1: int, y1: int) -> None:
    r.x0, r.y0, r.x1, r.y1 = x0, y0, x1, y1


def _pin(name: str, source: str) -> graph_pb2.Node:
    return graph_pb2.Node(
        pin=graph_pb2.Pin(name=name, source=source, native_area=graph_pb2.Pin.OFF)
    )


def _junction(name: str, layer: str) -> graph_pb2.Node:
    return graph_pb2.Node(junction=graph_pb2.Junction(name=name, layer=layer))


def _via(
    name: str,
    bottom: str,
    top: str,
    at: str | None = None,
    on: tuple[str, str] | None = None,
) -> graph_pb2.Node:
    v = graph_pb2.Via(name=name, bottom=bottom, top=top)
    if at is not None:
        v.at = at
    if on is not None:
        v.on.first, v.on.second = on
    return graph_pb2.Node(via=v)


def _boundary(name: str, layer: str, side: graph_pb2.Boundary.Side) -> graph_pb2.Node:
    return graph_pb2.Node(
        boundary=graph_pb2.Boundary(name=name, layer=layer, side=side)
    )


def _segment(
    name: str,
    layer: str,
    start: str,
    end: str,
    direction: graph_pb2.Segment.Direction = graph_pb2.Segment.RIGHT,
    continues: bool = False,
) -> graph_pb2.Segment:
    return graph_pb2.Segment(
        name=name,
        layer=layer,
        start=start,
        end=end,
        direction=direction,
        continues=continues,
    )


def _order(
    direction: graph_pb2.SpatialOrder.Direction, items: list[str]
) -> graph_pb2.SpatialOrder:
    return graph_pb2.SpatialOrder(direction=direction, items=items)


def _access(name: str, landing: str) -> graph_pb2.NativeAccess:
    return graph_pb2.NativeAccess(
        name=name, pin="pa", landing=landing, side=graph_pb2.NativeAccess.UP
    )


def _correspondence(pairs: list[tuple[str, str]]) -> graph_pb2.Correspondence:
    c = graph_pb2.Correspondence(
        name="mirror", transform=graph_pb2.Correspondence.MIRROR_X
    )
    for first, second in pairs:
        c.pairs.add(first=first, second=second)
    c.about.first, c.about.second = "pa", "pb"
    return c


def _least_area(m: lowering_pb2.Request, layer: str, nm2: int) -> None:
    """The rules' least area of `layer`, `nm2`."""
    for l in m.rules.layout.layers:
        if l.name == layer:
            l.min_area_nm2 = nm2


# The edits of graph_footprints_tests.rs, each of a request in place.


def _base(m: lowering_pb2.Request, written: _Written) -> None:
    pass


def _with_order(m: lowering_pb2.Request, written: _Written) -> None:
    m.graph.orders.append(
        _order(graph_pb2.SpatialOrder.TOP_TO_BOTTOM, ["row.upper", "w"])
    )


def _matched_heads(m: lowering_pb2.Request, written: _Written) -> None:
    # pa stands on a matched resistor's head, pb on its net elsewhere.
    m.pins[0].shape.CopyFrom(m.placed.matched_terminals[0])
    m.pins[1].shape.layer, m.pins[1].shape.net = "m1", "a"


def _matched_rows(m: lowering_pb2.Request, written: _Written) -> None:
    # The hand-written rows' matched contact on the request's one row, and a
    # via at its pin.
    rows = written.rows
    m.placed.native_rows.rows[0].contacts.add().CopyFrom(rows.rows[0].contacts[0])
    m.pins.append(rows.pins[0])
    g = m.graph
    g.nodes.extend(
        [
            _pin("m", "upper.a.sd.0"),
            _via("mv", "m1", "m3", at="m"),
            _junction("mj", "m3"),
        ]
    )
    g.segments.append(_segment("ms", "m3", "mv", "mj"))


def _access_at(m: lowering_pb2.Request, written: _Written) -> None:
    m.graph.accesses.append(_access("acc", "v"))


def _access_reserved(m: lowering_pb2.Request, written: _Written) -> None:
    m.graph.accesses.append(_access("$acc", "v"))


def _access_nowhere(m: lowering_pb2.Request, written: _Written) -> None:
    m.graph.accesses.append(_access("acc", "nowhere"))


def _unknown_item(m: lowering_pb2.Request, written: _Written) -> None:
    m.graph.orders.append(
        _order(graph_pb2.SpatialOrder.LEFT_TO_RIGHT, ["w", "nothing"])
    )


def _mirror(m: lowering_pb2.Request, written: _Written) -> None:
    m.graph.correspondences.append(_correspondence([("v", "u")]))


def _mirror_empty(m: lowering_pb2.Request, written: _Written) -> None:
    m.graph.correspondences.append(_correspondence([]))


def _lone_pin(m: lowering_pb2.Request, written: _Written) -> None:
    m.graph.nodes.append(_pin("pc", "pa"))


def _no_area(m: lowering_pb2.Request, written: _Written) -> None:
    _least_area(m, "m2", 0)


def _boundary_edge(m: lowering_pb2.Request, written: _Written) -> None:
    g = m.graph
    g.nodes.append(_boundary("eb", "m2", graph_pb2.Boundary.RIGHT))
    g.segments.append(_segment("we", "m2", "u", "eb"))
    del m.placed.abutting[:]


def _native_run(m: lowering_pb2.Request, written: _Written) -> None:
    # A run of two wires on m1 from the via at pa, whose native metal meets
    # m1's area on the reading's request.
    g = m.graph
    g.nodes.extend([_junction("nj", "m1"), _junction("nk", "m1")])
    g.segments.extend(
        [_segment("ns", "m1", "v", "nj"), _segment("nt", "m1", "nj", "nk")]
    )


def _access_exact_area(m: lowering_pb2.Request, written: _Written) -> None:
    # The access's landing's m1 pad exactly m1's least area.
    _access_at(m, written)
    _least_area(m, "m1", 83200)


def _width_layers(m: lowering_pb2.Request, written: _Written) -> None:
    # The reading's request's width on m2 alone.
    m.graph.widths[0].layers[:] = ["m2"]


def _rail_widened(m: lowering_pb2.Request, written: _Written) -> None:
    # A via of a stated width's arrays on the tap row's rail.
    g = m.graph
    g.nodes.extend([_via("rv", "m1", "m2", at="r"), _junction("rj", "m2")])
    g.segments.append(_segment("rs", "m2", "rv", "rj"))
    g.widths.add(name="rails", nets=["vss"], nm=400)


def _stated_order(m: lowering_pb2.Request, written: _Written) -> None:
    ordered = m.stated.add().ordered
    ordered.first, ordered.second = "v", "u"
    ordered.relation = statements_pb2.Ordered.LEFT_OF


# ---------------------------------------------------------------------------
# The cases.

# Which choices a case's pass takes: none, the decision's, or each of theirs
# every way.
_Choosing = Literal["none", "decided", "every"]


@dataclass(frozen=True)
class _Case:
    """A case of graph_footprints_tests.rs's `cases`: its name, its
    request, its edit, its PDKs, whether its pass completes, its choices and
    whether it has the decision's clusters."""

    name: str
    make: Callable[[_Written, str], lowering_pb2.Request]
    edit: Callable[[lowering_pb2.Request, _Written], None]
    pdks: tuple[str, ...]
    completing: bool
    choosing: _Choosing
    clustered: bool


def _cases() -> list[_Case]:
    first, rich = _Written.first, _Written.rich
    return [
        _Case("order", first, _with_order, _BOTH, True, "none", False),
        _Case("drawing", first, _base, _BOTH, True, "none", False),
        _Case("drawing not completing", first, _base, _SKY, False, "none", False),
        _Case("drawing decided", first, _base, _BOTH, False, "decided", True),
        _Case("drawing every way", first, _base, _BOTH, True, "every", False),
        _Case("rich", rich, _base, _BOTH, True, "none", False),
        _Case("rich every way", rich, _base, _BOTH, True, "every", True),
        _Case("matched heads", first, _matched_heads, _BOTH, True, "none", False),
        _Case(
            "matched heads every way", first, _matched_heads, _GF, True, "every", False
        ),
        _Case("matched rows", first, _matched_rows, _BOTH, True, "none", False),
        _Case("access", first, _access_at, _BOTH, True, "none", False),
        _Case("access every way", first, _access_at, _SKY, True, "every", False),
        _Case("access reserved", first, _access_reserved, _SKY, True, "none", False),
        _Case("access nowhere", first, _access_nowhere, _SKY, True, "none", False),
        _Case("unknown item", first, _unknown_item, _SKY, True, "none", False),
        _Case("mirror", first, _mirror, _BOTH, True, "none", False),
        _Case("mirror empty", first, _mirror_empty, _SKY, True, "none", False),
        _Case("lone pin", first, _lone_pin, _SKY, True, "none", False),
        _Case("no area", first, _no_area, _SKY, True, "none", False),
        _Case("boundary", first, _boundary_edge, _BOTH, True, "every", False),
        _Case("stated order", first, _stated_order, _SKY, True, "none", False),
        _Case(
            "stated order not completing",
            first,
            _stated_order,
            _SKY,
            False,
            "none",
            False,
        ),
        _Case("native run", rich, _native_run, _BOTH, True, "none", False),
        _Case(
            "access exact area", first, _access_exact_area, _SKY, True, "none", False
        ),
        _Case("width layers", rich, _width_layers, _BOTH, True, "none", False),
        _Case("rail widened", rich, _rail_widened, _BOTH, True, "none", False),
    ]


def _decision(written: _Written) -> tuple[tuple[CutChoice, ...], Clusters]:
    """The hand-written decision's choices and clusters."""
    d = messages.decision_of_message(written.drawing.decision)
    return d.choices, d.clusters


def _assembled_lines(
    written: _Written, case: _Case, m: lowering_pb2.Request
) -> list[str]:
    """The assembly of ``m`` as text, or its reading's or its own refusal."""
    req = messages.request_of_message(m)
    try:
        tech = Tech(Pdk(req.rules))
        objects = req.objects or {}
        graph, _ = open_orders.stated_orders(req, req.graph, objects)
        choices, clusters = _decision(written)
        if case.choosing == "none":
            choices = ()
        elif case.choosing == "every":
            choices = tuple(every_way(c) for c in choices)
        read = reading.read(req, graph, req.pins, req.objects, tech=tech)
        held = reading.rows_held(req, read.graph, req.pins, read.objects, True)
        found = graph_footprints.assembled(
            read,
            held,
            req.pins,
            choices,
            clusters if case.clustered else None,
            case.completing,
        )
    except (LayoutError, TechError) as e:
        return [f"error {_failure(e)}"]
    return list(_assembled_text(read, found))


# ---------------------------------------------------------------------------
# The text, as assembled_testing.rs writes the Rust's.


def _expr(e: Expr) -> str:
    return f"{e.variable}{e.offset:+d}"


def _fp(f: Footprint) -> str:
    return (
        f"{f.owner} {f.layer} {f.net} {_expr(f.x0)} {_expr(f.y0)} {_expr(f.x1)} "
        f"{_expr(f.y1)} joins=[{', '.join(sorted(f.joins))}] of=[{', '.join(f.of)}]"
    )


def _shape(s: Shape) -> str:
    r = s.rect
    return f"{s.layer} {s.net} ({r.x0}, {r.y0}, {r.x1}, {r.y1})"


def _rect(r: Rect | None) -> str:
    return "None" if r is None else f"({r.x0}, {r.y0}, {r.x1}, {r.y1})"


def _difference(d: Difference) -> str:
    a, b, distance, why, names = d
    return f"{a} -> {b} {distance} {why!r} [{', '.join(names)}]"


def _row(r: Row) -> str:
    terms = " ".join(f"{n}*{k}" for n, k in r.terms)
    upper = "None" if r.upper is None else str(r.upper)
    return (
        f"{terms} [{r.lower}, {upper}] {r.reason!r} [{', '.join(r.names)}] "
        f"{r.unit!r} {r.source!r}"
    )


def _edge(e: Edge) -> str:
    return (
        f"{e.before} -> {e.after} {e.distance} {e.reason!r} "
        f"[{', '.join(e.names)}] {e.source!r}"
    )


def _pick(p: Mapping[str, int]) -> str:
    return "{" + ", ".join(f"{n}:{k}" for n, k in p.items()) + "}"


def _terms(t: Mapping[str, int]) -> str:
    return ", ".join(f"{n}={k}" for n, k in t.items())


def _order_text(o: SpatialOrder) -> str:
    return (
        f"{o.direction} {','.join(o.items)} [{o.name}] {','.join(o.layers)} "
        f"{o.own} [{o.label}]"
    )


def _option_rows(o: OptionRows) -> Iterable[str]:
    for name, options in o.by.items():
        for k, ds in enumerate(options):
            yield f"by {name}.{k}:"
            yield from ("  " + _difference(d) for d in ds)
    for p, ds in o.joint:
        yield f"joint {_pick(p)}:"
        yield from ("  " + _difference(d) for d in ds)
    for name, ks in o.dropped.items():
        for k, why in ks.items():
            yield f"dropped {name}.{k}: {why}"
    for p, why in o.barred:
        yield f"barred {_pick(p)}: {why}"


def _failure(e: LayoutError | TechError) -> str:
    if isinstance(e, ConstraintError):
        if e.conflict is None:
            return f"ConstraintError {e.kind} {e.reason!r}"
        return "ConstraintError conflict"
    return f"{type(e).__name__}: {e}"


def _constraints(cs: Constraints) -> Iterable[str]:
    yield f"grid {cs.grid}"
    yield f"pinned {_terms(cs.pinned)}"
    yield from ("edge " + _edge(e) for e in cs.edges)
    yield from ("sum " + _row(r) for r in cs.sums)
    yield f"objective {_terms(cs.objective)}"
    yield f"extent {_terms(cs.extent)}"
    yield f"ties {', '.join(cs.ties)}"
    yield f"variables {', '.join(sorted(cs.variables))}"


def _assembled_text(read: Read, a: Assembled) -> Iterable[str]:
    pads = a.pad_sets
    yield "constraints:"
    yield from ("  " + line for line in _constraints(a.constraints))
    yield "footprints:"
    yield from ("  " + _fp(f) for f in a.footprints)
    yield "local:"
    yield from ("  " + _fp(f) for f in a.local_segments.values())
    yield "caps:"
    for node, shapes in pads.caps.items():
        # A choice's pads, which the Python tells apart by their identity.
        marked = [_shape(s) + ("*" if id(s) in pads.choice_ids else "") for s in shapes]
        yield f"  {node}: " + "; ".join(marked)
    yield "chosen_of:"
    for v, (c, cuts) in pads.chosen_of.items():
        yield f"  {v}: {c.name} cuts=[{', '.join(sorted(cuts))}]"
    yield "option_pads:"
    for v, options in pads.option_pads.items():
        for k, shapes in enumerate(options):
            yield f"  {v}.{k}: " + "; ".join(_shape(s) for s in shapes)
    yield "kind_pads:"
    for v, ways in pads.kind_pads.items():
        for way, shapes in ways.items():
            way_text = "None" if way is None else repr(way)
            yield f"  {v}.{way_text}: " + "; ".join(_shape(s) for s in shapes)
    yield "option_within:"
    for v, within in pads.option_within.items():
        yield f"  {v}: " + ", ".join(_rect(r) for r in within)
    yield "choice_fps:"
    for v, fps in pads.choice_fps.items():
        yield from (f"  {v}: {_fp(f)}" for f in fps)
    yield "edge_vars:"
    for v, variables in pads.edge_vars.items():
        yield f"  {v}: {', '.join(variables)}"
    yield "choice_at:"
    for node, vias in pads.choice_at.items():
        yield f"  {node}: {', '.join(vias)}"
    yield "option_rows:"
    yield from ("  " + line for line in _option_rows(a.option_rows))
    yield "around:"
    for v, by_cut in a.around.items():
        for cut, figures in by_cut.items():
            yield f"  {v}: {cut}: {_terms(figures)}"
    spaces = a.order_spaces
    yield "extents:"
    for name, fps in spaces.extents.items():
        yield from (f"  {name}: {_fp(f)}" for f in fps)
    yield "own:"
    for name, fps in spaces.own.items():
        yield from (f"  {name}: {_fp(f)}" for f in fps)
    yield f"default_space {spaces.default_space}"
    tight = sorted(spaces.clustered.tight)
    yield "tight " + ", ".join(f"{v}/{layer}" for v, layer in tight)
    yield "stated_held:"
    yield from ("  " + _order_text(o) for o in a.stated_held)
    yield "access_choice:"
    for access, choices in a.access_choice.items():
        yield f"  {access}: {', '.join(c.name for c in choices)}"
    # The accesses' lanes, the first argument that the bounds are bound to.
    lanes: Lanes = a.bounds.args[0]
    drawn = ", ".join(
        f"{layer}:{len(shapes)}" for layer, shapes in lanes.drawn_by_layer.items()
    )
    yield (
        f"lanes caps={len(lanes.caps)} drawn=[{drawn}] "
        f"terminals=[{', '.join(lanes.placed_terminals)}] "
        f"space={lanes.default_space}"
    )
    yield "joints:"
    yield from (f"  {i}: [{', '.join(sorted(j))}]" for i, j in enumerate(a.joints))
    yield "widened_by:"
    yield from (f"  {name}: {why}" for name, why in read.widened_by.items())
    native = sorted(read.native_area)
    yield "native_area " + ", ".join(f"{p}/{layer}" for p, layer in native)


if __name__ == "__main__":
    main(sys.argv[1:])
