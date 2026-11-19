"""What a stick diagram and its block's picture ask of the lowering, in
one normal form, and the differences between the two that
stick_pictures_test.py pins, with their reasons: so that a port that
replaces a block's picture with its diagram (proposals/stick_blocks.md,
steps 4 and 5) changes nothing that the picture states unless a pinned
difference says so.

What each says is what it asks of the lowering, its layout's first
request, and what its draw sets on the layout outside that request, once
the lowering returns: the drawn cell's flags, the layers that it leaves
open, its edges abutted at and its pins' places where they change, and
any statement stated after the request. Each layout is drawn
with its lowering stubbed, which takes the request as `lower_with` builds
it (`lowered.request_of`) and returns a drawing of nothing, before any
solve, and stopped at `finish`, before anything checks the empty cell
(`_captured`). The diagram's is the harness's, its rows placed from its
declarations, its `Expanded` stated on the layout, `abut` and `pins_at`
among it, and its cell marked as the build's actions mark it
(stick_layouts.py, `draw`); the picture's is its block's layout as the
layout action draws it. Only the first request is read: every layout of
the seven blocks asks one, and a layout that asked more would have the
later ones unread. A port that drew from the diagram, where its picture's
`draw` set a flag on the cell after the lowering that the diagram's draw
doesn't, would otherwise go unnoticed here, as the mirror bank's
`Cell.top_to_bottom` did once: its fill differed above and below its
output crossing.

Each is written in a normal form, a set of lines (`said`). The graph's
names are a picture's or a diagram's own, so a line names the rows'
terminals instead (`Pin.source`), which both name alike as their rows'
declarations agree, and the layers. A place is written by the terminals
nearest to it: those reached from it along the graph's segments, vias,
landings and accesses, past the fewest stacks of vias that aren't its
own, "by T" where none is passed, "k vias from T" where k are (`_near`).
A stack is the vias that stand at one point: one at or landing on
another alone, or two at one node, so that a picture's via from m1 to m3
reads as the diagram's two. A line that more than one thing says is
written once with its count, " ×k". The lines are:

- the statements (`Request.stated`) and the graph's spacings, widths and
  same metals, by what they bind: nets, layers, rows, devices and the
  rows' objects. A single cut's or two cuts' `at` is a line for each
  stack that it names a via of, with the steps between adjacent
  conductors of those vias, and the stack's place, however the
  statements group them; a single cut of a whole net, a line for the
  net. A side's via, by its stack in the same way, and its segment, by
  its net, layer and its run's place. A spacing's, width's or same
  metal's name and label, and every statement's reason, are left out:
  they bind nothing that the lowering draws, and a diagram's single cuts
  take their reason from its block's BUILD (decisions/authored_routing.md,
  "A stick diagram states cuts in the forms of today's statements, ...");
- the edges that the cell abuts at (`Placed.abutting`), and its pins'
  places on them (`Placed.pin_positions`);
- what the draw sets on the layout outside the request: the
  cell's flags, a drawing that is its own image top to bottom as a whole
  (`Cell.top_to_bottom`), which its fill reads; the layers that it leaves
  open (`Layout.leave_open`), which its fill reads too; the edges that it
  abuts at and its pins' places, where they stand otherwise at `finish`
  than in the request, which `finish` checks and parents read; and each
  statement that the layout holds at `finish` and the request didn't
  carry, as the request's statements are written, an order among them,
  by the things that it names, after "after the request" (`Outside`);
- per net, the graph's connectivity, read from its parts as the
  comparison's counts read them (graph_parts.py): which of the rows'
  terminals each part joins, a `Pin` node standing for the terminal that
  its `source` names, two nodes on one terminal in one part, as the
  terminal's own metal joins them; a net routed in several parts, and a
  part that joins several nets, named by both; the layers of its
  segments; for each terminal, the layers of the segments that leave it;
  each stack of vias, by its steps and its place; and each export, by
  its layer, the edges that its run reaches and the run's place. A run is
  the segments on one layer along one axis that meet end to end, so
  that a segment split in two reads as one, and a picture's port, which
  marks the segment where it is drawn, as a diagram's pin, which marks a
  whole run or the piece between two joins.

Left out as a category: the orders, the graph's (`Graph.orders`) and the
layout's (`Ordered`) in the request, and the columns held within their bands' ends
(`Graph.withins`). A picture's drawing places every two things that it
draws, and its expansion states an order of each pair that it places,
where a diagram writes only the orders that the design needs, and the
lowering completes the rest; a diagram's orders narrow the lowering's
choices and never keep a layout legal (decisions/authored_routing.md, "A
diagram's orders narrow the lowering's choices and never keep a layout
legal, ..."; proposals/stick_blocks.md, Decided, 2). So the two sets of
orders differ by design, and what of them matters, that the cell is legal
and its matching holds, the drawn cell's checks hold
(stick_layouts_check_test.py). So are the correspondences, whose pairs
are the graph's nodes, which no name of a diagram's maps to a picture's.

A difference that stays is pinned in `EXPECTED`, a kind of difference
each, with the variants that show it, the patterns of the lines that it
explains, and its reason; the lines themselves, each variant's, are
pinned whole in a golden file (`golden_text`), so that a pinned kind
explains no line in a variant beyond its own, and no more or fewer lines
than the golden holds."""

from __future__ import annotations

import dataclasses
import importlib
import re
from collections import Counter, deque
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from typing import Any
from unittest import mock

from framework_tests import stick_layouts
from framework_tests.graph_parts import Parts, joined
from ledare.layout.cell import Shape
from ledare.layout.layout import Layout, Routed, Snapshot
from ledare.layout.routing import lowered
from ledare.layout.routing.graph import Boundary, Graph, Pin, Segment, Via
from ledare.layout.routing.lowering.request import Request
from ledare.layout.routing.lowering.rows import Object
from ledare.layout.routing.pictures.expansion import Expansion
from ledare.layout.statements import (
    AllowUnrelatedConductors,
    Ordered,
    SameMetal,
    Sided,
    SingleCuts,
    Stated,
    TwoCuts,
)
from ledare.pdk import pdk as pdk_lib


class _Stop(Exception):
    """Stops a layout where it finishes, its lowering stubbed."""


@dataclass(frozen=True)
class Outside:
    """What a layout's draw set on it outside the lowering's first
    request, as it stood at `finish`: whether the cell is its own image top
    to bottom as a whole (`Cell.top_to_bottom`), the layers that each of its
    statements leaves open, sorted (`Cell.open_layers`), the edges that it
    abuts at where they aren't the request's (`Layout.abutting`), None
    where they are, the places of its pins that aren't the request's, by
    port, sorted, a place None where the request's port has none at
    `finish` (`Layout.pin_positions`), and the statements that it holds
    that the request didn't carry, in the order stated."""

    top_to_bottom: bool = False
    open_layers: tuple[tuple[str, ...], ...] = ()
    abutting: frozenset[str] | None = None
    pin_positions: tuple[tuple[str, int | None], ...] = ()
    stated_after: tuple[Stated, ...] = ()


@dataclass(frozen=True)
class Asked:
    """What a layout asked of the lowering, its first request, what its
    draw set on it outside that request, and, of a block's layout, its
    picture's expansion; None where no picture draws it, as none draws the
    voltage divider's authored construction."""

    request: Request
    outside: Outside = Outside()
    expansion: Expansion | None = None


def _nothing(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None = None,
    *,
    run: Any,
    widen: bool = True,
    requests: list[Request],
) -> lowered.DrawnGraph:
    """`lowered.lower_with` stubbed: its first request, as it builds it,
    appended to `requests`, and a drawing of nothing on `snapshot`
    returned, so that the draw goes on as after a lowering, but solves
    nothing."""
    requests.append(lowered.request_of(snapshot, graph, pins, objects, widen=widen))
    return lowered.DrawnGraph(
        (), (), 0, native=snapshot.native_rows, routed=Routed(snapshot, ())
    )


def _captured(draw: Callable[[], object]) -> tuple[Request, Outside] | None:
    """The first request of the lowering that `draw` asks, its lowerings
    stubbed (`_nothing`), and what it set on its layout outside that
    request, read where it finishes and stopped there; None where it asks
    none."""
    requests: list[Request] = []
    finished: list[Layout] = []

    def finish(layout: Layout) -> Any:
        finished.append(layout)
        raise _Stop

    def lower_with(*args: Any, **kwargs: Any) -> lowered.DrawnGraph:
        return _nothing(*args, **kwargs, requests=requests)

    with (
        mock.patch.object(lowered, "lower_with", lower_with),
        mock.patch.object(Layout, "finish", finish),
    ):
        try:
            draw()
        except _Stop:
            pass
    if not requests:
        return None
    request = requests[0]
    assert finished, "a layout that lowers and doesn't finish"
    (layout,) = finished
    cell = layout.cell
    placed = request.placed
    positions = layout.pin_positions
    return request, Outside(
        cell.top_to_bottom,
        tuple(tuple(sorted(opened.layers)) for opened in cell.open_layers),
        None if layout.abutting == placed.abutting else frozenset(layout.abutting),
        tuple(
            (port, positions.get(port))
            for port in sorted({*positions, *placed.pin_positions})
            if positions.get(port) != placed.pin_positions.get(port)
        ),
        tuple(s for s in layout._stated if s not in request.stated),
    )


def picture(variant: stick_layouts.Variant) -> Asked:
    """What `variant`'s block's layout asks of the lowering, drawn from its
    parameters as the layout action draws it, with its picture's
    expansion, which its layout module's `expand` returns."""
    module = importlib.import_module(
        "blocks." + stick_layouts.GENERATORS[variant.block].partition(":")[0]
    )
    expansions: list[Expansion] = []
    expand = module.expand

    def recorded(*args: Any, **kwargs: Any) -> Expansion:
        found = expand(*args, **kwargs)
        expansions.append(found)
        return found

    with mock.patch.object(module, "expand", recorded):
        captured = _captured(
            lambda: stick_layouts.generator(variant.block).draw(
                stick_layouts.parameters(variant), pdk_lib.load(variant.pdk)
            )
        )
    assert captured is not None, f"{variant.label}: its layout asks no lowering"
    assert len(expansions) <= 1, f"{variant.label}: more than one picture"
    return Asked(*captured, expansions[0] if expansions else None)


def diagram(
    variant: stick_layouts.Variant,
    drawn: stick_layouts.Diagram,
    programs: stick_layouts.Programs,
) -> Asked:
    """What `variant` drawn from its diagram `drawn` asks of the lowering,
    as the harness draws it."""
    outcome: list[stick_layouts.Outcome] = []

    def draw() -> None:
        outcome.append(stick_layouts.draw(variant, drawn, programs))

    captured = _captured(draw)
    assert not outcome, f"{variant.label}: {outcome[0].stage}: {outcome[0].failure}"
    assert captured is not None, f"{variant.label}: its diagram asks no lowering"
    return Asked(*captured)


# Stands before a terminal's name where it joins a part, so that no graph
# node's name can be the terminal's.
_TERMINAL = "\0"


def _grouped(names: Iterable[str]) -> str:
    """`names`, those that differ only after their last "." written as
    one, `r5.vss.sd.{4-7,9}`, in their order."""
    groups: dict[str, list[str]] = {}
    for name in sorted(names, key=natural):
        stem, dot, last = name.rpartition(".")
        if dot:
            groups.setdefault(stem + dot, []).append(last)
        else:
            groups.setdefault(name, [])
    return " ".join(
        stem
        if not lasts
        else stem + lasts[0]
        if len(lasts) == 1
        else stem + "{" + _runs(lasts) + "}"
        for stem, lasts in groups.items()
    )


def _runs(lasts: Sequence[str]) -> str:
    """`lasts`, each run of consecutive numbers written as its ends, `4-7`."""
    written: list[str] = []
    run: list[int] = []
    for last in [*lasts, ""]:
        if last.isdigit() and run and int(last) == run[-1] + 1:
            run.append(int(last))
            continue
        if run:
            written.append(str(run[0]) if len(run) == 1 else f"{run[0]}-{run[-1]}")
            run = []
        if last.isdigit():
            run = [int(last)]
        elif last:
            written.append(last)
    return ",".join(written)


def natural(name: str) -> tuple[tuple[int, int | str], ...]:
    """`name`'s sort key, its numbers as numbers."""
    return tuple(
        (0, int(part)) if part.isdigit() else (1, part)
        for part in re.split(r"(\d+)", name)
        if part
    )


@dataclass(frozen=True)
class _Routing:
    """A graph read for the normal form: its parts, with each part's nets;
    its vias, each in its stack, the vias that stand at one point (one
    stands at another, lands on it alone, or both at one node), with each
    stack's place; and its segments, each in its run, the segments on one
    layer along one axis that meet end to end."""

    parts: Parts
    nets: Mapping[str, frozenset[str]]
    vias: Mapping[str, Via]
    steps: Mapping[str, tuple[str, ...]]
    stacks: Parts
    places: Mapping[str, str]
    segments: Mapping[str, Segment]
    runs: Parts
    near: Callable[[Iterable[str]], str]

    def net(self, name: str) -> str:
        """The nets of `name`'s part, joined by "+", "(no pin)" for none."""
        return "+".join(sorted(self.nets.get(self.parts.find(name), ()))) or "(no pin)"

    def at(self, vias: Iterable[str]) -> Iterator[str]:
        """`vias`, a phrase for each stack that they are in: the net, the
        steps of those of `vias` in it, and its place, so that a picture's
        via from m1 to m3 reads as a diagram's two vias at one point. A name
        that is no via stands as itself."""
        named: dict[str, set[str]] = {}
        for via in vias:
            if via not in self.vias:
                yield via
                continue
            named.setdefault(self.stacks.find(via), set()).update(self.steps[via])
        for stack, steps in named.items():
            yield (
                f"via of {self.net(stack)} {' '.join(sorted(steps))} "
                f"{self.places[stack]}"
            )

    def run(self, segment: str) -> list[Segment]:
        """The segments of `segment`'s run."""
        found = self.runs.find(segment)
        return [s for s in self.segments.values() if self.runs.find(s.name) == found]

    def thing(self, name: str) -> str:
        """What `name` names: a via as `at` writes it, a segment by its net,
        layer and its run's place, or else `name` itself: a row's object,
        or "existing geometry"."""
        if name in self.vias:
            return next(self.at([name]))
        if name in self.segments:
            segment = self.segments[name]
            nodes = {n for s in self.run(name) for n in (s.start, s.end)}
            return (
                f"segment of {self.net(segment.start)} on {segment.layer} "
                f"{self.near(nodes)}"
            )
        return name


def _steps(bottom: str, top: str, conductors: Sequence[str]) -> tuple[str, ...]:
    """The steps between adjacent conductors, "m1-m2", that a via from
    `bottom` to `top` joins, `conductors` bottom up; the via's own two
    where either is none of them."""
    if bottom not in conductors or top not in conductors:
        return (f"{bottom}-{top}",)
    low, high = sorted((conductors.index(bottom), conductors.index(top)))
    return tuple(f"{conductors[k]}-{conductors[k + 1]}" for k in range(low, high))


def _near(
    starts: Iterable[str],
    adjacent: Mapping[str, Sequence[str]],
    stacks: Parts,
    vias: Mapping[str, Via],
    terminals: Mapping[str, str],
) -> str:
    """Where the nodes `starts` stand, by the rows' terminals, which both
    sides name alike: those nearest to them through the graph's
    `adjacent` nodes, by the stacks of vias passed on the way, other than
    those of `starts`. "by T" where a terminal is reached past none, "k
    vias from T" past k, "by no terminal" where none is. A `Pin` node
    (`terminals`, by node) ends a way, as the terminal's own metal is no
    part of the graph."""
    starts = set(starts)
    home = {stacks.find(n) for n in starts if n in vias}
    distance = dict.fromkeys(starts, 0)
    queue = deque(starts)
    best: int | None = None
    reached: set[str] = set()
    while queue:
        node = queue.popleft()
        d = distance[node]
        if best is not None and d > best:
            break
        if node in terminals:
            if best is None or d < best:
                best, reached = d, set()
            reached.add(terminals[node])
            continue
        for other in adjacent.get(node, ()):
            passed = (
                other in vias
                and stacks.find(other) not in home
                and (node not in vias or stacks.find(node) != stacks.find(other))
            )
            further = d + passed
            if further < distance.get(other, further + 1):
                distance[other] = further
                if passed:
                    queue.append(other)
                else:
                    queue.appendleft(other)
    if best is None:
        return "by no terminal"
    if best == 0:
        return f"by {_grouped(reached)}"
    return f"{best} via{'s' if best > 1 else ''} from {_grouped(reached)}"


def _routing(
    graph: Graph, pins: Mapping[str, Shape], conductors: Sequence[str]
) -> _Routing:
    """`graph` read for the normal form, two of its nodes on one of the
    rows' terminals `pins` in one part; each part's nets, its terminals'
    and what it exports; `conductors` the PDK's, bottom up."""
    parts = joined(graph)
    nets: dict[str, set[str]] = {}
    terminals: dict[str, str] = {}
    for node in graph.nodes:
        if isinstance(node, Pin):
            terminals[node.name] = node.source
            parts.join(node.name, _TERMINAL + node.source)
            if node.source in pins:
                nets.setdefault(node.name, set()).add(pins[node.source].net)
    starts = {s.name: s.start for s in graph.segments}
    for export in graph.exports:
        nets.setdefault(starts.get(export.segment, export.segment), set()).add(
            export.net
        )
    by_part: dict[str, set[str]] = {}
    for name, found in nets.items():
        by_part.setdefault(parts.find(name), set()).update(found)
    vias = {n.name: n for n in graph.nodes if isinstance(n, Via)}
    stacks = Parts()
    standing: dict[str, str] = {}
    adjacent: dict[str, list[str]] = {}

    def link(a: str, b: str) -> None:
        adjacent.setdefault(a, []).append(b)
        adjacent.setdefault(b, []).append(a)

    for via in vias.values():
        stacks.find(via.name)
        if via.at is not None:
            link(via.name, via.at)
            if via.at in vias:
                stacks.join(via.name, via.at)
            elif via.at in standing:
                stacks.join(via.name, standing[via.at])
            standing.setdefault(via.at, via.name)
        if via.on is not None:
            link(via.name, via.on[0])
            link(via.name, via.on[1])
            if via.on[0] == via.on[1] and via.on[0] in vias:
                stacks.join(via.name, via.on[0])
    runs = Parts()
    by_end: dict[tuple[str, str, bool], str] = {}
    for segment in graph.segments:
        link(segment.start, segment.end)
        runs.find(segment.name)
        for end in (segment.start, segment.end):
            key = (end, segment.layer, segment.horizontal)
            if key in by_end:
                runs.join(segment.name, by_end[key])
            by_end.setdefault(key, segment.name)
    for access in graph.accesses:
        link(access.pin, access.landing)

    def near(nodes: Iterable[str]) -> str:
        return _near(nodes, adjacent, stacks, vias, terminals)

    stacked: dict[str, set[str]] = {}
    for via in vias:
        stacked.setdefault(stacks.find(via), set()).add(via)
    return _Routing(
        parts,
        {k: frozenset(v) for k, v in by_part.items()},
        vias,
        {v.name: _steps(v.bottom, v.top, conductors) for v in vias.values()},
        stacks,
        {stack: near(members) for stack, members in stacked.items()},
        {s.name: s for s in graph.segments},
        runs,
        near,
    )


def _statement(
    statement: Stated, routing: _Routing, *, orders: bool = False
) -> Iterator[str]:
    """`statement`'s lines, by what it binds, without its reason, its
    graph's names written as what they name; none for an order, unless
    `orders`, as an order stated after the request, which the request's
    orders don't explain, is read: one line, by the things that it names.
    A single cut's or two cuts' `at` gives a line for each stack of its
    vias (`at`), as statements that say the same of a via read alike
    however they group it; a single cut of a whole net, one for the net."""
    if isinstance(statement, Ordered):
        if orders:
            yield "states " + str(
                dataclasses.replace(
                    statement,
                    first=routing.thing(statement.first),
                    second=routing.thing(statement.second),
                )
            )
        return
    if isinstance(statement, TwoCuts):
        for via in routing.at(statement.at):
            yield f"states two_cuts along {statement.along} at {via}"
        return
    if isinstance(statement, SingleCuts):
        if not statement.at:
            for net in statement.nets:
                yield f"states single_cuts {net}"
            return
        for via in routing.at(statement.at):
            yield f"states single_cuts at {via}"
        return
    if isinstance(statement, Sided):
        statement = dataclasses.replace(
            statement,
            via=routing.thing(statement.via),
            other=routing.thing(statement.other),
        )
    elif isinstance(statement, (AllowUnrelatedConductors, SameMetal)):
        statement = dataclasses.replace(
            statement, members=tuple(sorted(statement.members))
        )
    if any(f.name == "why" for f in dataclasses.fields(statement)):
        statement = dataclasses.replace(statement, why="")
    yield "states " + re.sub(r",? ?why=''", "", str(statement))


def _counted(lines: Iterable[str]) -> Iterator[str]:
    """`lines`, each once, followed by " ×k" where it is there k times."""
    for line, k in Counter(lines).items():
        yield line if k == 1 else f"{line} ×{k}"


def said(asked: Asked, conductors: Sequence[str]) -> frozenset[str]:
    """What `asked` says, as lines in normal form (the module's docstring
    says which), `conductors` its PDK's, bottom up."""
    request = asked.request
    graph = request.graph
    routing = _routing(graph, request.pins, conductors)
    lines: set[str] = set()
    lines.update(
        _counted(line for s in request.stated for line in _statement(s, routing))
    )
    for spacing in graph.spacings:
        a, b = sorted((sorted(spacing.a), sorted(spacing.b)))
        lines.add(f"graph spacing {a} from {b} times {spacing.times}")
    for width in graph.widths:
        layers = f" on {sorted(width.layers)}" if width.layers else ""
        lines.add(f"graph width {sorted(width.nets)} {width.nm} nm{layers}")
    for same in graph.same_metals:
        lines.add(f"graph same metal {sorted(same.members)} {same.coverage}")
    if request.placed.abutting:
        lines.add(f"abuts at {' '.join(sorted(request.placed.abutting))}")
    for port, at in request.placed.pin_positions.items():
        lines.add(f"pin {port} at {at}")
    outside = asked.outside
    if outside.top_to_bottom:
        lines.add("cell is its own image top to bottom")
    for layers in outside.open_layers:
        lines.add(f"leaves open {' '.join(layers)}")
    if outside.abutting is not None:
        lines.add(
            "after the request abuts at "
            + (" ".join(sorted(outside.abutting)) or "no edge")
        )
    for port, at in outside.pin_positions:
        lines.add(f"after the request pin {port} at {'no place' if at is None else at}")
    lines.update(
        f"after the request {line}"
        for line in _counted(
            line
            for s in outside.stated_after
            for line in _statement(s, routing, orders=True)
        )
    )
    lines.update(_connectivity(graph, routing))
    return frozenset(lines)


def _connectivity(graph: Graph, routing: _Routing) -> Iterator[str]:
    """`graph`'s lines of each net's connectivity: what each part joins,
    each net's parts where they are several, the layers of its segments,
    those of the segments at each terminal, its stacks of vias, each by
    its steps and its place, and its exports, each by its layer, the
    edges that its run reaches and the run's place."""
    terminals: dict[str, set[str]] = {}
    for node in graph.nodes:
        terminals.setdefault(routing.parts.find(node.name), set())
        if isinstance(node, Pin):
            terminals[routing.parts.find(node.name)].add(node.source)
    by_net: dict[str, list[str]] = {}
    for part, joins in terminals.items():
        by_net.setdefault(routing.net(part), []).append(
            _grouped(joins) or "no terminal"
        )
    for net, parts in by_net.items():
        for joins in parts:
            yield f"net {net} joins {joins}"
        if len(parts) > 1:
            yield f"net {net} in {len(parts)} parts"
    layers: dict[str, set[str]] = {}
    for segment in graph.segments:
        layers.setdefault(routing.net(segment.start), set()).add(segment.layer)
    for net, found in layers.items():
        yield f"net {net} segments on {' '.join(sorted(found))}"
    sources = {n.name: n.source for n in graph.nodes if isinstance(n, Pin)}
    leaving: dict[str, set[str]] = {}
    for segment in graph.segments:
        for end in (segment.start, segment.end):
            if end in sources:
                leaving.setdefault(sources[end], set()).add(segment.layer)
    for source, found in leaving.items():
        yield (
            f"net {routing.net(_TERMINAL + source)} leaves {source} on "
            f"{' '.join(sorted(found))}"
        )
    yield from _counted(f"net {line}" for line in routing.at(routing.vias))
    boundaries = {n.name: n.side for n in graph.nodes if isinstance(n, Boundary)}
    exports: list[str] = []
    for export in graph.exports:
        if export.segment not in routing.segments:
            on = f"on {sources.get(export.segment, export.segment)}"
            part = export.segment
        else:
            segment = routing.segments[export.segment]
            run = routing.run(segment.name)
            nodes = {n for s in run for n in (s.start, s.end)}
            on = f"on {segment.layer}"
            edges = sorted({boundaries[n] for n in nodes if n in boundaries})
            if edges:
                on += f" at {' '.join(edges)}"
            on += f", its run {routing.near(nodes)}"
            part = segment.start
        exports.append(f"net {routing.net(part)} exports {export.net} {on}")
    yield from _counted(exports)


@dataclass(frozen=True)
class Difference:
    """A kind of difference between what a diagram says and what its
    block's picture says that stays: what it is, why, the variants that
    show it (`stick_layouts.Variant.label`), and the patterns of the
    lines that it explains, those that only the picture says and those
    that only the diagram says, each matching a line whole
    (`re.fullmatch`). The lines that it explains in each variant are
    pinned whole in the golden file (`golden_text`)."""

    what: str
    why: str
    variants: tuple[str, ...]
    picture: tuple[str, ...] = ()
    diagram: tuple[str, ...] = ()


@dataclass(frozen=True)
class Sorted:
    """A variant's differences, sorted by the kinds that `EXPECTED` pins
    for it: by each kind's `what`, the lines that it explains, each
    "picture: " or "diagram: " and the line; and the lines that no kind
    pinned for the variant explains, in the same form."""

    pinned: Mapping[str, tuple[str, ...]]
    unexplained: tuple[str, ...]


def sort_out(
    label: str,
    only_picture: Iterable[str],
    only_diagram: Iterable[str],
    expected: Sequence[Difference],
) -> Sorted:
    """The differences of the variant `label`, the lines that only the
    picture says and those that only the diagram says, each explained by
    the first kind of `expected` that names the variant and has a pattern
    that matches it on its side."""
    kinds = [d for d in expected if label in d.variants]
    pinned: dict[str, list[str]] = {}
    unexplained: list[str] = []
    for side, lines in (("picture", only_picture), ("diagram", only_diagram)):
        for line in sorted(lines, key=natural):
            kind = next(
                (
                    d
                    for d in kinds
                    if any(re.fullmatch(pattern, line) for pattern in getattr(d, side))
                ),
                None,
            )
            (unexplained if kind is None else pinned.setdefault(kind.what, [])).append(
                f"{side}: {line}"
            )
    return Sorted(
        {d.what: tuple(pinned[d.what]) for d in kinds if d.what in pinned},
        tuple(unexplained),
    )


# The golden file's opening, before the variants' differences.
GOLDEN_HEADER = """\
# The differences between the stick diagrams and their blocks' pictures that
# stick_pictures_test pins, each variant's by the kind that explains it
# (stick_pictures.py, EXPECTED, which gives the reasons). Written by
#   bazel run //framework_tests:stick_pictures_test -- --update
# which writes only lines that a kind pinned for the variant explains.
"""


def golden_text(pinned: Mapping[str, Mapping[str, Sequence[str]]]) -> str:
    """The golden file's text of `pinned`, by variant's label, the lines
    of each kind of difference by its `what`, in their order: a paragraph
    for each kind in each variant, opened by the variant's label and the
    kind's `what`."""
    paragraphs = [GOLDEN_HEADER]
    for label, kinds in pinned.items():
        for what, lines in kinds.items():
            paragraphs.append(
                "".join([f"{label}: {what}\n", *(f"  {line}\n" for line in lines)])
            )
    return "\n".join(paragraphs)


# The kinds of difference that stay, each with its variants and reason.
EXPECTED: tuple[Difference, ...] = (
    Difference(
        "its two cuts",
        "The picture's layout states two cuts along x or y at 244 vias, the "
        "values that the lowering's solve chose for them with every via "
        "open, so that its solve decides none (`cut_statements`, "
        "ALONG_X and ALONG_Y, ddddec763, after the diagram's transcription). "
        "They pin a solve's choices on the picture's graph, as its orders "
        "do, and many of them are a contact's or a gate strap's in the "
        "middle of a set, which a diagram can't give `cuts` of its own "
        '(proposals/stick_blocks.md, "What a picture says that a stick '
        "diagram can't\"); a diagram leaves the room for cuts to the "
        "lowering where the design needs no other (stick_format.md, "
        '"Stating a choice"). The port decides whether the diagram states '
        "any of them.",
        ("folded_cascode on gf180mcuD",),
        picture=(r"states two_cuts along [xy] at via of .+",),
    ),
    Difference(
        "single cuts at a contact of a set",
        "The parameters keep one cut at single contacts of a set: two of "
        "sink1's accesses of f1 and two of f2, one of pcas's collector vias "
        "of p1 and one of p2, and two of quad2's of tail (gf180mcuD.txtpb, "
        "68ce3768d, before the transcription). A diagram can't give one "
        "contact of a set `cuts` of its own (proposals/stick_blocks.md, "
        '"What a picture says that a stick diagram can\'t"), and states '
        "the others of those nets' single cuts as the picture does.",
        ("folded_cascode on gf180mcuD",),
        picture=(r"states single_cuts at via of (f1|f2|p1|p2|tail) m1-m2 by \S+",),
    ),
    Difference(
        "f1's and f2's columns land between two inner contacts of the quads",
        "The picture lands each of f1's and f2's columns on its strap over "
        "a half of quad1 or quad2 between two of the half's three contacts, "
        "next to each other, not the middle one, which the diagram writes "
        "in brackets with the half's contacts, so that it lands anywhere "
        "from their first to their last, as the lowering chooses: brackets "
        "say first to last, and `over` the middle contact, or between the "
        'middle two (stick_format.md, "Where the joins stand", '
        '"Columns"); neither says two others. The places of the columns\' '
        "other ends read from these landings too.",
        ("folded_cascode on gf180mcuD",),
        picture=(r"net via of f[12] m2-m3 \d vias? from quad[12]\.f[12]\.sd\.\S+",),
        diagram=(r"net via of f[12] m2-m3 \d vias? from quad[12]\.f[12]\.sd\.\S+",),
    ),
    Difference(
        "M1.d's and M10.d's trunks land on the pair's outermost drains",
        "The picture stands M1.d's and M10.d's trunks (A and B) on the "
        "pair's outermost drains, each a stack from m1 to m3 on the "
        "contact, where the diagram writes each in brackets with the row's "
        "contacts of its net, so that it lands on the m2 strap anywhere "
        "from their first to their last: brackets say first to last, and "
        '`over` the middle contact (stick_format.md, "Where the joins '
        'stand", "Columns"), so no diagram stands a column on an outermost '
        "contact. The diagram's mirror_x pairs the two trunks. The places "
        "of the trunks' other vias read from these landings too.",
        tuple(
            f"{name} on {pdk}"
            for name in ("strongarm", "strongarm_four_tracks")
            for pdk in ("gf180mcuD", "sky130A")
        ),
        picture=(r"net via of M10?\.d .+",),
        diagram=(r"net via of M10?\.d .+",),
    ),
    Difference(
        "clk's column lands between the middle two of the PMOS row's gates",
        "On gf180mcuD the PMOS row has four gate straps of clk, and the "
        "picture's collector lands the clock's column between the middle "
        "two, where the diagram writes it in brackets with the row's gate "
        "straps, so that it lands anywhere from the first to the last: a "
        'gate strap has no `over` (stick_format.md, "Columns"). The '
        "diagram's mirror_x holds the column on the axis, between the "
        "middle two, as the picture draws it. The places of the column's "
        "other via and of its pin read from this landing too.",
        tuple(
            f"{name} on gf180mcuD" for name in ("strongarm", "strongarm_four_tracks")
        ),
        picture=(r"net via of clk m2-m3 .+", r"net clk exports clk on m3 at top, .+"),
        diagram=(r"net via of clk m2-m3 .+", r"net clk exports clk on m3 at top, .+"),
    ),
    Difference(
        "clkb's single cuts at two gate straps of the set",
        "On gf180mcuD the parameters keep one cut at MD7's and MD8's "
        "gate vias on clkb's track, two of the PMOS row's four gate "
        "straps of clkb, the middle ones (`single_cuts` at "
        "pmos.clkb.gate.collect.via1 and via2, gf180mcuD.txtpb, "
        "368f72071, before the transcription). A diagram can't give a "
        "gate strap in the middle of a set `cuts` of its own "
        '(proposals/stick_blocks.md, "What a picture says that a stick '
        'diagram can\'t"): `cuts` on `gate(pmos, "clkb")`, or on a '
        "half of the row, would keep one cut at the outer straps too.",
        tuple(
            f"{name} on gf180mcuD" for name in ("strongarm", "strongarm_four_tracks")
        ),
        picture=(r"states single_cuts at via of clkb m1-m2 by pmos\.clkb\.gate\.\d+",),
    ),
    Difference(
        "each head left by two landings",
        "On gf180mcuD the picture leaves each head of the chain by two "
        "landings, one each side of its label, joined over it on m2 "
        "(HEADS2_1_GF180MCUD, HEADS2_2_GF180MCUD), where the diagram lands "
        "each head once, and straps vin's on m3: two separately placed "
        "landing stacks on one terminal joined by overlays are what a "
        "diagram can't say (proposals/stick_blocks.md, \"What a picture "
        "says that a stick diagram can't\"). The other heads' nets have m2 "
        "in the diagram too, as the chain runs on it.",
        tuple(
            f"{name} on gf180mcuD"
            for name in ("voltage_divider", "voltage_divider_units2_2")
        ),
        picture=(
            r"net via of \w+ m1-m2( m2-m3)? by chain\.R\d\.[ab] ×2",
            r"net vin segments on m2 m3",
        ),
        diagram=(
            r"net via of \w+ m1-m2( m2-m3)? by chain\.R\d\.[ab]",
            r"net vin segments on m3",
        ),
    ),
    Difference(
        "vss's single cut at the rail's landing",
        "On gf180mcuD the parameters keep one cut at the landing of "
        "vss's m2 feed on the substrate tap's rail (`single_cuts` at "
        "chain.landing, gf180mcuD.txtpb, f2264449b, before the "
        "transcription). `cuts` on a strap or a rail says it of its joins "
        'with columns only (stick_format.md, "Stating a choice"), so no '
        "diagram can state a strap's landing on a rail single yet.",
        tuple(
            f"{name} on gf180mcuD"
            for name in ("voltage_divider", "voltage_divider_units2_2")
        ),
        picture=(r"states single_cuts at via of vss m1-m2 by chain\.rail",),
    ),
    Difference(
        "vss's strap to ground2 lands on ground too",
        "The picture's m2 strap of vss to ground2 starts at vss_right's "
        "landing on the ground rail's end, where the diagram's, "
        '`strap("vss", ground, vss_right, ground2, layer = "m2")`, lands on '
        "the ground rail too, by a via of its own beside the column's, as "
        "it lists the two rails that level the core's frame with the "
        "second's (proposals/stick_blocks.md, step 2f: the strap without "
        "vss_right left the proof finding vss's m1 unjoined, and lists both "
        "rails since).",
        ("miller_ota on gf180mcuD",),
        diagram=(r"net via of vss m1-m2 by ground\.rail",),
    ),
)

# The variants whose layout draws no picture, each with its reason: the
# test holds that it expands none, so that one that starts to is
# compared.
UNPICTURED: dict[tuple[str, str], str] = {
    (block, name): (
        "The authored construction draws its units with `layout.resistors` "
        "and joins them in Python (voltage_divider_authored_layout.py), its "
        "pins at the units' heads, where the diagram draws the pictures' "
        "construction in every variant, which only the parameters' "
        "`routing` sets apart: no picture says what to hold it to."
    )
    for block, name in (
        ("voltage_divider", "voltage_divider_authored"),
        ("voltage_divider", "voltage_divider_units2_2_authored"),
    )
}
