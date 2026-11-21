"""Names reversed: for tests that a layout is the same whatever its objects
are called. Ties in the metric solve's objective were once broken in the
names' order, which moved the StrongARM's outputs' steps when a column was
renamed.

`reversing` renames a graph's objects and keeps its order, which tests the
lowering. A block's statements of the vias that keep one cut
(`single_cuts`'s `at`) name them as the graph does, so `fingerprints`
renames those too (`renamed_statements`), which the lowering would
otherwise not find."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, replace

from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing.graph import (
    Boundary,
    Graph,
    Junction,
    Pin,
    Via,
)
from ledare.layout.routing.lowered import lower, objects_of
from ledare.layout.routing.lowering import Object
from ledare.layout.techniques import NoEndPads, SingleCuts, Stated, TwoCuts


def reversing(
    graph: Graph, objects: Mapping[str, Object]
) -> tuple[Graph, dict[str, Object]]:
    """``graph`` and ``objects`` with every name of a node, a segment, an
    object, a correspondence, an access, a spacing, a width, a statement
    of the same metal, a within and a distance renamed so that the names sort in
    reverse (`_reversed`), each object's record as it was; pins keep their
    native sources."""
    new = _reversed(graph, objects)

    def node(n: Pin | Junction | Via | Boundary) -> Pin | Junction | Via | Boundary:
        if isinstance(n, Via):
            return replace(
                n,
                name=new[n.name],
                at=new[n.at] if n.at else None,
                on=(new[n.on[0]], new[n.on[1]]) if n.on else None,
            )
        return replace(n, name=new[n.name])

    renamed = Graph(
        nodes=tuple(node(n) for n in graph.nodes),
        segments=tuple(
            replace(s, name=new[s.name], start=new[s.start], end=new[s.end])
            for s in graph.segments
        ),
        orders=tuple(
            replace(o, items=tuple(new[i] for i in o.items)) for o in graph.orders
        ),
        exports=tuple(
            replace(
                e, segment=new[e.segment], parts=tuple(new[part] for part in e.parts)
            )
            for e in graph.exports
        ),
        correspondences=tuple(
            replace(
                c,
                name=new[c.name],
                pairs=tuple((new[a], new[b]) for a, b in c.pairs),
                about=(new[c.about[0]], new[c.about[1]]),
            )
            for c in graph.correspondences
        ),
        accesses=tuple(
            replace(
                a,
                name=new[a.name],
                pin=new[a.pin],
                landing=new[a.landing],
                envelope=tuple(new[e] for e in a.envelope),
            )
            for a in graph.accesses
        ),
        # A renamed spacing's, width's, within's and distance's reasons name
        # them by their names.
        spacings=tuple(replace(s, name=new[s.name], label="") for s in graph.spacings),
        widths=tuple(replace(w, name=new[w.name], label="") for w in graph.widths),
        same_metals=tuple(replace(m, name=new[m.name]) for m in graph.same_metals),
        withins=tuple(
            replace(
                w, name=new[w.name], item=new[w.item], object=new[w.object], label=""
            )
            for w in graph.withins
        ),
        distances=tuple(
            replace(
                d,
                name=new[d.name],
                first=new[d.first],
                second=new[d.second],
                label="",
            )
            for d in graph.distances
        ),
    )
    return renamed, {new[k]: v for k, v in objects.items()}


def _reversed(graph: Graph, objects: Mapping[str, Object]) -> dict[str, str]:
    """The names that `reversing` gives ``graph``'s objects and ``objects``,
    by their names, sorting in reverse."""
    names = {n.name for n in graph.nodes} | {s.name for s in graph.segments}
    names |= set(objects) | {c.name for c in graph.correspondences}
    names |= {a.name for a in graph.accesses} | {s.name for s in graph.spacings}
    names |= {w.name for w in graph.widths} | {m.name for m in graph.same_metals}
    for within in graph.withins:
        names |= {within.name, within.item, within.object}
    for distance in graph.distances:
        names |= {distance.name, distance.first, distance.second}
    for order in graph.orders:
        names |= set(order.items)
    ordered = sorted(names)
    return {name: f"n{len(ordered) - k:06d}" for k, name in enumerate(ordered)}


def _restated(layout: Layout, names: Callable[[str], str]) -> None:
    """``layout``'s statements of the vias that keep one cut
    (`single_cuts`'s `at`), of those of two (`two_cuts`) and of those
    without end pads (`no_end_pads`'s `at`) with each via renamed by
    ``names``, as the graph that it lowers next names them
    (`renamed_statements`)."""
    layout._stated = list(renamed_statements(layout._stated, names))


def renamed_statements(
    statements: Sequence[Stated], names: Callable[[str], str]
) -> tuple[Stated, ...]:
    """``statements``, each of the vias that keep one cut (`single_cuts`'s
    `at`), two (`two_cuts`) or no end pads (`no_end_pads`'s `at`) with its
    vias renamed by ``names``, written as
    the statements write them, sorted; the others as they are."""
    return tuple(
        replace(s, at=tuple(sorted(names(v) for v in s.at)))
        if isinstance(s, SingleCuts | TwoCuts | NoEndPads) and s.at
        else s
        for s in statements
    )


@dataclass(frozen=True)
class Drawn(Graph):
    """A graph that a draw lowered last, with the gaps between the rows
    that it lowered it on, top to bottom, and between their frames, left
    to right, where it placed them again wider (`Layout._widened`), so that
    `fingerprints` lowers it on rows placed so too: a second cut that a
    lowering makes room for may widen them; and whose orders `fingerprints`
    completes as the draw did. Its caller fills it from what it drew: the
    graph's fields, and the gaps and the frames' gaps of the rows that the
    draw left (`Layout.native_rows`), or none where it placed them once."""

    gaps: tuple[int, ...] | None = None
    apart: tuple[int, ...] = ()


def fingerprints(
    placed: Callable[[], tuple[Layout, NativeRows]], graph: Graph
) -> tuple[str, str]:
    """The fingerprints of ``graph`` lowered on rows that ``placed`` places
    afresh: with its names, and with their order reversed, the vias that
    the layout's statements name (`single_cuts`'s `at`) with them, its
    orders completed as every lowering completes them. An
    AssertionError where the renamed lowering finds other vias of the
    statements than the first, renamed: a via that can't take a second cut
    draws the same whether it is named or not, so the fingerprints alone
    wouldn't show a name left behind."""
    found: list[str] = []
    named: set[str] = set()
    for rename in (False, True):
        layout, native = placed()
        if isinstance(graph, Drawn) and graph.gaps is not None:
            native = layout._widened(graph.gaps, graph.apart)
        objects: Mapping[str, Object] = objects_of(native)
        lowered = graph
        if rename:
            new = _reversed(graph, objects)
            _restated(layout, lambda name: new.get(name, name))
            lowered, objects = reversing(graph, objects)
            named = {new.get(via, via) for via in named}
        result = lower(layout.snapshot(), lowered, native.pins, objects)
        layout.apply(result.routed)
        if rename and layout._vias_found != named:
            raise AssertionError(
                f"the renamed lowering found {sorted(layout._vias_found)} of the "
                f"vias that the statements name, not {sorted(named)}"
            )
        named = set(layout._vias_found)
        found.append(layout.cell.fingerprint())
    return found[0], found[1]
