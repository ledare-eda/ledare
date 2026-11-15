"""Compares each variant's layout drawn from its stick diagram by the
harness (stick_layouts.py) with its block's picture layout, as the layout
action draws it (proposals/stick_blocks.md, "The harness"): for each
variant, the cell's area, and per net, the graph's vias and its segments
by layer. The diagram's graph is the one that `stick_expand` makes on the
placed rows, whether or not it lowers; the picture's is the graph of its
layout's first request of the lowering, as lowering_requests.py takes it.
A net's vias and segments are those of the parts of the graph that join
its pins (`counts`). Each MR from step 2c on gives its table in its
description.

Run it with `bazel run //ic/framework_tests:stick_layouts_compare`, which
writes the table, in Markdown, to its standard output; its arguments,
which its target gives, are stick_layouts_check_test's, a `--diagram=`
for each block, without the golden's and the checks' tools."""

from __future__ import annotations

import argparse
import sys
from collections import Counter
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ic.framework_tests import stick_layouts
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph, Pin, Via
from ic.ledare.layout.routing.lowering import passes
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.pdk import pdk as pdk_lib


@dataclass
class NetCounts:
    """A net's vias in a graph, and its segments by layer."""

    vias: int = 0
    segments: Counter[str] = field(default_factory=Counter)

    def layers(self) -> str:
        """Its segments by layer, "m1 4, m2 2", "-" for none."""
        return ", ".join(f"{k} {n}" for k, n in sorted(self.segments.items())) or "-"


class _Parts:
    """The parts of a graph: each name's part, by union."""

    def __init__(self) -> None:
        self._parent: dict[str, str] = {}

    def find(self, name: str) -> str:
        parent = self._parent.setdefault(name, name)
        if parent != name:
            parent = self.find(parent)
            self._parent[name] = parent
        return parent

    def join(self, a: str, b: str) -> None:
        self._parent[self.find(a)] = self.find(b)


def counts(graph: Graph, pins: Mapping[str, Shape]) -> dict[str, NetCounts]:
    """`graph`'s vias and segments, by the net of the rows' terminals that
    each part of it joins, `pins` the rows' terminals by name. A part is
    what its segments join, with each via's node that it stands at
    (`Via.at`) and the two that it lands between (`Via.on`), and each
    access's pin node and landing (`NativeAccess.pin`, `landing`), all
    graph nodes by name; a `Pin` node stands for the terminal that its
    `source` names, the one bridge from the graph to the rows' terminals,
    whose name may differ from its own. A part that joins the terminals of
    several nets, or exports, is counted under their names joined by "+";
    one that joins none, under "(no pin)"."""
    parts = _Parts()
    nets: dict[str, set[str]] = {}

    def add(name: str, net: str) -> None:
        nets.setdefault(name, set()).add(net)

    for node in graph.nodes:
        parts.find(node.name)
        if isinstance(node, Pin) and node.source in pins:
            add(node.name, pins[node.source].net)
        elif isinstance(node, Via):
            if node.at is not None:
                parts.join(node.name, node.at)
            if node.on is not None:
                parts.join(node.name, node.on[0])
                parts.join(node.name, node.on[1])
    for segment in graph.segments:
        parts.join(segment.start, segment.end)
    for access in graph.accesses:
        parts.join(access.landing, access.pin)
    starts = {s.name: s.start for s in graph.segments}
    for export in graph.exports:
        if export.segment in starts:
            add(starts[export.segment], export.net)
    by_part: dict[str, set[str]] = {}
    for name, found in nets.items():
        by_part.setdefault(parts.find(name), set()).update(found)

    def net(name: str) -> str:
        return "+".join(sorted(by_part.get(parts.find(name), ()))) or "(no pin)"

    found: dict[str, NetCounts] = {}
    for node in graph.nodes:
        if isinstance(node, Via):
            found.setdefault(net(node.name), NetCounts()).vias += 1
    for segment in graph.segments:
        found.setdefault(net(segment.start), NetCounts()).segments[segment.layer] += 1
    return found


def area(box: Rect) -> float:
    """`box`'s area in square micrometres."""
    return (box.x1 - box.x0) * (box.y1 - box.y0) / 1e6


@dataclass(frozen=True)
class Picture:
    """A variant's picture layout, as the layout action draws it: its
    cell's area in µm², its first request's graph and that request's
    pins."""

    area: float
    graph: Graph
    pins: Mapping[str, Shape]


def picture(variant: stick_layouts.Variant) -> Picture:
    """`variant`'s block's layout, drawn from its parameters as the layout
    action draws it, with its first request of the lowering."""
    requests: list[Request] = []
    first = passes.first

    def recorded(request: Request) -> Any:
        requests.append(request)
        return first(request)

    with mock.patch.object(passes, "first", recorded):
        layout = stick_layouts.generator(variant.block).draw(
            stick_layouts.parameters(variant), pdk_lib.load(variant.pdk)
        )
    request = requests[0]
    return Picture(area(layout.cell.bbox), request.graph, request.pins)


def _cell(vias: int | None, layers: str | None) -> tuple[str, str]:
    if vias is None or layers is None:
        return "-", "-"
    return str(vias), layers


def table(outcome: stick_layouts.Outcome, drawn: Picture) -> Iterable[str]:
    """The lines of `outcome`'s variant's comparison with its picture
    layout `drawn`, in Markdown."""
    variant = outcome.variant
    yield f"### {variant.label}\n\n"
    layout = outcome.layout
    if outcome.drawn and layout is not None:
        mine = f"{area(layout.cell.bbox):.1f} µm²"
    else:
        mine = f"not drawn, as it fails at the {outcome.stage}"
    shown = (
        "passes `finish`" if outcome.stage is None else f"fails at the {outcome.stage}"
    )
    without = (
        f"lowered without {', '.join(outcome.left_out)}"
        if outcome.left_out
        else "lowered whole"
    )
    yield (
        f"Area: from the diagram {mine}; from the picture {drawn.area:.1f} µm². "
        f"The diagram's variant {shown}, {without}.\n\n"
    )
    ours = counts(outcome.graph, outcome.pins) if outcome.graph is not None else {}
    theirs = counts(drawn.graph, drawn.pins)
    yield "| Net | Vias, diagram | Vias, picture | Segments, diagram | Segments, picture |\n"
    yield "| -- | --: | --: | -- | -- |\n"
    for net in sorted(set(ours) | set(theirs)):
        a, b = ours.get(net), theirs.get(net)
        va, la = _cell(a.vias if a else None, a.layers() if a else None)
        vb, lb = _cell(b.vias if b else None, b.layers() if b else None)
        yield f"| {net} | {va} | {vb} | {la} | {lb} |\n"
    yield "\n"


def _runfile(rlocation: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(rlocation)
    assert found is not None, rlocation
    return found


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stick_expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--diagram", action="append", default=[])
    parser.add_argument("--variant", action="append", default=[])
    args = parser.parse_args()
    programs = stick_layouts.Programs(
        _runfile(args.stick_expand), _runfile(args.pdk_descriptors)
    )
    diagrams = {
        d.block: d.located(_runfile)
        for d in map(stick_layouts.Diagram.parse, args.diagram)
    }
    for given in args.variant:
        variant = stick_layouts.Variant.parse(given).located(_runfile)
        outcome = stick_layouts.draw(variant, diagrams[variant.block], programs)
        sys.stdout.writelines(table(outcome, picture(variant)))
        sys.stdout.flush()


if __name__ == "__main__":
    main()
