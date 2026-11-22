"""The redundant cuts' check of a finished cell: each connection by one cut,
in the sign-off report's findings, but on the nets that the block states
keep single cuts, shortfalls that it accepts, which the report lists apart
(docs/decisions/verification.md, "The redundant cuts hold every
connection to two cuts ...").

SKY130's x.18, flagged RR, "Recommended rule at any IP level", reads: "Use
redundant mcon, via, via2, via3 and via4"; "Locations where additional
vias/contacts can be added to existing single vias/contacts will be
identified by this rule"; "Single via under areaid.core and areaid.standarc
are excluded from the single via check", markers that Ledare draws neither
of. GF180MCU's contact and via pages advise the same without a rule, 7.12's
note 2, "For better yield and reliability try to avoid single contacts on
any layer", and 7.14's note 3, of vias. Neither states a figure. Ledare
holds every connection to two cuts, as the user decided (2026-10-31), so
the check reads the cell flat, its children's shapes with its own, for each
cut that the PDK's answer names (`RedundantCutRules.cuts`):

- a connection is a piece of the cut's conductor below and one of its
  conductor above, each the shapes of the layer and of one net that touch,
  with the cuts of the layer between the two (`cut_connections.connections`,
  by which the lowering finds the vias that make one alone); one by a single
  cut breaks the rule, whether or not a second would fit;
- a single cut on a net that the cell that holds it states keeps single
  cuts (`Layout.single_cuts`, `Cell.single_cuts`) is the block's stated
  technique. Its `guideline_declines` entry pins the item and count; the
  report lists the statement's reason, as the sign-off table names it.
  Of a statement that
  names the routing's vias that keep one cut (`at`), only a cut that one
  of those vias drew, as the cell records them (`Cell.named_cuts`), which
  the report lists with its via's name, and any other single cut on its
  nets breaks the rule;
- an item is the cut's net and its layer, "vdd: mcon", the net as the cell
  names it, a placed block's port by its parent's net (`cell.Nets`), as the
  contact coverage names its items, at the item's first such connection
  from the bottom left, with how many it has; a finding has no value, as
  every one breaks the rule.

The descriptor's answer says what it holds: the cuts (`limits`); a hazard
that a deck answers is DRC's, and one that is unchecked the report lists
without a finding."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Sequence
from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, Nets, Shape
from ledare.layout.cut_connections import connections
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import signoff_pb2
from ledare.signoff import report_pb2

HAZARD = "redundant_cuts"


@dataclass(frozen=True)
class Single:
    """A connection by one cut: the cut, its layer, the net, as the cell
    names it, the reason of the statement that its net keeps single cuts,
    in the cell that holds it, or "" where none says so, and the via that
    drew the cut, where the statement names it (`at`), else ""."""

    cut: Rect
    layer: str
    net: str
    why: str = ""
    via: str = ""


def singles(cell: Cell, nets: Nets, tech: Tech, held: Sequence[str]) -> list[Single]:
    """Each connection by one cut of a layer in `held`, of `cell`, read
    flat, on the PDK of `tech`, with the reason of the statement that its
    net keeps single cuts, where the drawing that drew the cut states one,
    the cell's that holds it or a flattened subcell's (`Shape.scope`), and,
    where the statement names the via that drew the cut, the via."""
    stated, named = _stated(cell)
    by_layer: dict[str, list[tuple[str, Shape]]] = defaultdict(list)
    for path, shape in cell.flat():
        by_layer[shape.layer].append((path, shape))
    found: list[Single] = []
    for name in held:
        cut = tech.cut(name)
        drawn = by_layer.get(name, [])
        if not drawn:
            continue
        # A cut lands on one of its layers below, a contact on diffusion,
        # tap or poly, each a conductor of its own.
        lows = {layer: _shapes(by_layer, layer, nets) for layer in cut.below}
        highs = _shapes(by_layer, cut.above, nets)
        for _, members in connections([s.rect for _, s in drawn], lows, highs):
            if len(members) != 1:
                continue
            path, shape = drawn[members[0]]
            via, why = named.get(
                (path, shape.scope, shape.layer, shape.rect),
                ("", stated.get((path, shape.scope), {}).get(shape.net, "")),
            )
            found.append(Single(shape.rect, name, nets.net(path, shape.net), why, via))
    return found


def _stated(
    cell: Cell,
) -> tuple[
    dict[tuple[str, str], dict[str, str]],
    dict[tuple[str, str, str, Rect], tuple[str, str]],
]:
    """By the path of each cell placed in `cell`, as `Cell.flat` names it
    ("" for its own), and the scope of each drawing whose shapes the cell
    holds (`Shape.scope`: "" for its own, the path of a subcell of its
    stick diagram that it flattened for that subcell's, whose statements its
    scope keeps, `Cell.subcells`), the nets that the drawing states keep
    single cuts at every connection, each with the statement's reason; and
    the cuts that the vias that the drawing's statements name drew
    (`Cell.named_cuts`, `SubcellScope.named_cuts`), each by its path, the
    drawing's scope, its layer and its rectangle where it is in `cell`, as
    `Cell.flat` places it, with the via's name, a subcell's after its path,
    and the reason. A statement covers its own drawing's cuts alone."""
    whole: dict[tuple[str, str], dict[str, str]] = {}
    named: dict[tuple[str, str, str, Rect], tuple[str, str]] = {}

    def visit(c: Cell, path: str, place: Callable[[Shape], Shape]) -> None:
        drawings = [
            ("", c.single_cuts, c.named_cuts, Transform()),
            *((s.path, s.single_cuts, s.named_cuts, s.transform) for s in c.subcells),
        ]
        for scope, statements, cuts, frame in drawings:
            whole[path, scope] = {
                net: stated.why
                for stated in statements
                if not stated.at
                for net in stated.nets
            }
            why = {via: stated.why for stated in statements for via in stated.at}
            for cut in cuts:
                if cut.via in why:
                    at = place(cut.cut.transformed(frame))
                    shown = f"{scope}/{cut.via}" if scope else cut.via
                    named.setdefault(
                        (path, scope, at.layer, at.rect), (shown, why[cut.via])
                    )
        for instance in c.instances:
            visit(
                instance.cell,
                f"{path}/{instance.name}" if path else instance.name,
                _placed(place, instance.transform),
            )

    visit(cell, "", lambda shape: shape)
    return whole, named


def _placed(
    place: Callable[[Shape], Shape], transform: Transform
) -> Callable[[Shape], Shape]:
    """`place` after `transform`, as `Cell.flat` places a shape of a cell
    placed by `transform` in one that `place` places."""
    return lambda shape: place(shape.transformed(transform))


def _shapes(
    by_layer: dict[str, list[tuple[str, Shape]]], layer: str, nets: Nets
) -> list[tuple[Rect, str]]:
    """`layer`'s shapes, each with its net as the cell names it, or none."""
    return [
        (s.rect, nets.net(path, s.net) if s.net else "")
        for path, s in by_layer.get(layer, [])
    ]


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    hazard: signoff_pb2.RedundantCuts,
) -> tuple[list[report_pb2.SignoffFinding], list[report_pb2.StatedSingleCuts]]:
    """The redundant cuts' findings of finished `cell`, whose modules
    `package` has, on the PDK of `tech`: an item for each net and cut layer
    with a connection by one cut, at its first from the bottom left, by
    item; and apart, the items whose single cuts are on nets that their
    cells state keep them, by item and the statement's reason, each with
    how many and the vias that drew them where the statement names them, as
    a parent's net may join children's that state them for reasons of their
    own. None where the PDK doesn't answer the hazard by the cuts that it
    holds."""
    if hazard.WhichOneof("answer") != "limits":
        return [], []
    found = singles(cell, Nets(cell, package), tech, hazard.limits.cuts)
    by_item: dict[str, list[Single]] = defaultdict(list)
    # By item and reason: an item's single cuts may come from cells that
    # state them for reasons of their own, a parent's net joining two
    # children's, and from statements of vias of one net, each with its
    # own.
    stated: dict[tuple[str, str], list[Single]] = defaultdict(list)
    for single in found:
        item = f"{single.net}: {single.layer}"
        if single.why:
            stated[item, single.why].append(single)
        else:
            by_item[item].append(single)
    result = []
    for item in sorted(by_item):
        these = sorted(by_item[item], key=lambda s: (s.cut.y0, s.cut.x0))
        first = these[0]
        cut = tech.cut(first.layer)
        between = f"between {' or '.join(cut.below)} and {cut.above}"
        context = (
            f"a connection by one {first.layer}, {between}"
            if len(these) == 1
            else f"{len(these)} connections by one {first.layer}, {between}"
        )
        result.append(
            report_pb2.SignoffFinding(
                hazard=HAZARD,
                item=item,
                x_um=first.cut.cx / 1000,
                y_um=first.cut.cy / 1000,
                source=hazard.source,
                guideline=hazard.guideline,
                context=context,
            )
        )
    answers = [
        report_pb2.StatedSingleCuts(
            item=item,
            cuts=len(stated[item, why]),
            why=why,
            at=sorted({s.via for s in stated[item, why] if s.via}),
        )
        for item, why in sorted(stated)
    ]
    return result, answers
