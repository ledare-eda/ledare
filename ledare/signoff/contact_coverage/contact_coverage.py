"""The contact coverage's check of a finished cell: how far a source or a
drain, and a conductor that the PDK names, run without a contact, in the
sign-off report's findings (docs/proposals/done/signoff.md,
"Guidelines with a figure").

SKY130's licon.12 bounds a source or drain's width without a licon, 5.7 um,
and li.2 a stretch of li without a licon or an mcon, 10 times its width,
guidelines that no deck checks (NC). The check reads the cell flat, its
children's shapes with its own, each net's shapes on a layer as runs
(`runs`): a stretch of a shape along its axis that no cut reaches, between
two cuts or from an end to the nearest, goes on into each shape of the net
that touches it where no cut reaches the touch, so that a chain of shapes,
an L of li, say, is measured from its nearest cut, through every shape of
it without one; a run's figure is its longest path:

- a source or drain is a `diff` shape with a net, as a channel is one
  without (cell.proto), its axis along its gate, the axis of its side that
  a channel touches, or its longer side where none does, and its cuts those
  to diffusion (a cut whose `below` names `diff`); its run's length counts;
- a conductor's shape's axis is its longer side, and its cuts those to it
  from below or from above; its run's squares count, each piece's length
  over its shape's shorter side.

So a shape that no cut reaches is wholly a run, with those that it
touches. An item is a net and a
layer, the net as the cell names it, a placed block's port by the net that
its instance joins it to and its other nets by their path (`cell.Nets`),
as the electromigration check names its items ("vdd: diff", "X1/mid: li"),
each the worst of its shapes on the layer. Each item that falls short is a
finding, worst first, or, where none does, the one that comes nearest, of
each of the figures; or, where the figures are Ledare's estimate, every
item, so that a block's own figure in its place holds each. The
descriptor's answer says what it holds them to: its figures (`limits`),
the sources' and drains', and each conductor's that it names, none in
Ledare's estimate for a PDK without local interconnect; a hazard that a
deck answers is DRC's, and one that is unchecked the report lists without
a finding.

GF180MCU's DMF.4, a guideline that no deck checks, ranks a column of
contacts across a source or drain region best and a contact at its corner
worst, and its DFM.10 warns that a corner contact raises a drain's
resistance, without a figure; Ledare estimates one in DMF.4's form, the
sources' and drains' alone (ledare/pdk/gf180mcuD_estimates.txtpb),
which the sign-off checks' action fills the answer from
(ledare/pdk/check_estimates.py).

The check is the crate `contact_coverage`'s (contact_coverage.rs), which
this module calls through the sign-off report's extension,
`ledare.signoff._report` (proposals/layout_in_rust.md, step 15d), with each
layer's items, each net as the cell's `Nets` name it, which stay Python
until the Rust cell tree reads them, its shapes, cuts and channels as
plain data, a layer at a time; the items cross as their text's
"surrogatepass" bytes and come back with their widest runs, which this
module ranks and words, a layer at a time, as before."""

from __future__ import annotations

from collections.abc import Iterable, Sequence
from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, Nets, Shape
from ledare.layout.geometry import Rect
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.cell_tree import rect

HAZARD = "contact_coverage"

# The layer of a transistor's diffusion, its source and drain with a net,
# its channel without (cell.proto).
DIFFUSION = "diff"

_Box = tuple[int, int, int, int]


@dataclass(frozen=True)
class Run:
    """The widest stretch of a run of touching shapes of one net and layer
    that no cut reaches, along their axes, in nm and in squares, each piece
    over its shape's width, and where its middle is."""

    length: float
    squares: float
    x: float
    y: float


def runs(
    shapes: Sequence[Rect],
    cuts: Sequence[Rect],
    along_y: Sequence[bool],
    by_squares: bool,
) -> list[Run]:
    """Each run of `shapes`, one net's on one layer, that no cut reaches:
    a stretch of a shape between `cuts`, or from an end to the nearest,
    along its axis (`along_y`, a shape's), on into each shape that it
    touches where no cut reaches the touch, so that a chain of shapes is
    measured from its nearest cut, through the shapes without one; each
    run by its widest stretch, the longest of its shortest paths, in squares
    where `by_squares`, else in length, which is the whole shape for one
    that no cut reaches. A piece's squares are its length over its shape's
    width across its axis."""
    paired = list(zip(shapes, along_y, strict=True))
    found = _report.contact_coverage_runs(
        [rect(r) for r, _ in paired],
        [rect(c) for c in cuts],
        [bool(y) for _, y in paired],
        by_squares,
    )
    return [Run(length, squares, x, y) for length, squares, x, y in found]


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    descriptor: pdk_pb2.Pdk,
    hazard: signoff_pb2.ContactCoverage,
    *,
    every: bool = False,
) -> list[report_pb2.SignoffFinding]:
    """The contact coverage's findings of finished `cell`, whose modules
    `package` has, on the PDK of `descriptor`, by its cuts: of the sources and
    drains, and of each conductor that the figures name, each item that falls
    short, worst first, or, where none does, the one that comes nearest, or,
    with `every`, as where the figures are Ledare's estimate, every item;
    none where the PDK doesn't answer the hazard by its figures."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    rules = hazard.limits
    nets = Nets(cell, package)
    by_layer: dict[str, list[tuple[str, Shape]]] = {}
    for path, shape in cell.flat():
        by_layer.setdefault(shape.layer, []).append((path, shape))

    def rects(layers: Iterable[str]) -> list[_Box]:
        return [rect(s.rect) for layer in layers for _, s in by_layer.get(layer, [])]

    found: list[report_pb2.SignoffFinding] = []
    diffusion = [(p, s) for p, s in by_layer.get(DIFFUSION, []) if s.net]
    if diffusion:
        channels = [rect(s.rect) for _, s in by_layer.get(DIFFUSION, []) if not s.net]
        cuts = rects(c.name for c in descriptor.layout.cuts if DIFFUSION in c.below)
        measured = _measure(
            nets, DIFFUSION, diffusion, cuts, channels, by_squares=False
        )
        found += _ranked(
            {item: (run, run.length / 1000) for item, run in measured.items()},
            rules.diffusion_without_contact_nm / 1000,
            "um",
            "",
            hazard,
            every,
        )
    for conductor in rules.conductors:
        cuts = rects(
            c.name
            for c in descriptor.layout.cuts
            if conductor.layer in c.below or c.above == conductor.layer
        )
        measured = _measure(
            nets,
            conductor.layer,
            by_layer.get(conductor.layer, []),
            cuts,
            None,
            by_squares=True,
        )
        found += _ranked(
            {item: (run, run.squares) for item, run in measured.items()},
            conductor.at_most_squares,
            "squares",
            f"over the {conductor.layer}'s width",
            hazard,
            every,
        )
    return found


def _measure(
    nets: Nets,
    layer: str,
    shapes: Sequence[tuple[str, Shape]],
    cuts: list[_Box],
    channels: list[_Box] | None,
    by_squares: bool,
) -> dict[str, Run]:
    """The widest run without a cut (`runs`) of each net's `shapes` on
    `layer`, flat, each with the path of the cell that holds it, by the net
    and the layer as an item names them, of the crate, its axis by
    `channels` where given, else its longer side."""
    found = _report.contact_coverage_measured(
        _items(nets, layer, shapes), cuts, channels, by_squares
    )
    return {
        item.decode("utf-8", "surrogatepass"): Run(length, squares, x, y)
        for item, length, squares, x, y in found
    }


def _ranked(
    measured: dict[str, tuple[Run, float]],
    limit: float,
    unit: str,
    context: str,
    hazard: signoff_pb2.ContactCoverage,
    every: bool,
) -> list[report_pb2.SignoffFinding]:
    """The findings of `measured`, each item's widest stretch and its value
    in `unit`, against `limit`: those that fall short, worst first, or the
    one that comes nearest, or, with `every`, each, worst first."""
    ranked = sorted(
        (
            report_pb2.SignoffFinding(
                hazard=HAZARD,
                item=item,
                x_um=reach.x / 1000,
                y_um=reach.y / 1000,
                value=value,
                limit=limit,
                ratio=value / limit,
                unit=unit,
                source=hazard.source,
                guideline=hazard.guideline,
                context=context,
            )
            for item, (reach, value) in measured.items()
        ),
        key=lambda f: (-f.ratio, f.item),
    )
    if every:
        return ranked
    falling = [f for f in ranked if f.ratio > 1]
    return falling or ranked[:1]


def _items(
    nets: Nets, layer: str, shapes: Sequence[tuple[str, Shape]]
) -> list[tuple[bytes, list[_Box]]]:
    """Each net's `shapes` on `layer`, flat, each with the path of the cell
    that holds it, by the net and the layer as an item names them, in the
    order of their first, each item as its text's "surrogatepass" bytes."""
    by_item: dict[str, list[_Box]] = {}
    for path, shape in shapes:
        item = f"{nets.net(path, shape.net)}: {layer}"
        by_item.setdefault(item, []).append(rect(shape.rect))
    return [
        (item.encode("utf-8", "surrogatepass"), boxes)
        for item, boxes in by_item.items()
    ]
