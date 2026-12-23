# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The procedural double tail's layout (double_tail.stk.star):
the cells that its layout actions drew place the rows that the double
tail's stick diagram routes, as the double tail's own actions drew them,
at the gaps that its own routing needs, and at its tap rows' own rails; the host's run in the test's process
writes what its host's actions wrote; it draws mirror images but for its
crossing, of the graph that its host's action wrote, with its single cuts
and without them; and it draws without the dummy switches. Its golden pins
what it draws; that it draws the same whatever its objects are called is
//framework_tests/private:double_tail_procedural_test's.

The rows are read from the cells that the actions drew, and the graph from
the host's `Expanded`; the host's run and the mirror images are in the
test's process, through `ScriptLayout`
(ledare/layout/drawers/script_drawer.py), as a tool runs it and the
inspection draws them, as what the lowering drew of each thing, which they
compare, is in no action's output.

    double_tail_procedural_layout_test --script=<rlocation>
        --descriptors=<rlocation> --host=<rlocation>
        --cells=<block>:<pdk>=<rlocation> --circuit=<block>:<pdk>=<rlocation>
        ... --layout-script <pdk> <rlocation> ... ...

each `--layout-script` the files that the host's action wrote on the PDK
(`<block>_<pdk>_layout_script`), among them its rows and its `Expanded`.
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import block as block_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.drawers import script_drawer
from ledare.layout.geometry import Rect
from ledare.layout.procedural import script_layout
from ledare.layout.routing.graph_pb2 import Graph
from ledare.layout.routing.inspection import Frame, difference, inspect
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

DOUBLE_TAIL_PROCEDURAL = block_lib.load("//blocks/double_tail:double_tail_procedural")
double_tail = block_lib.load("//blocks/double_tail:double_tail").generator

_BLOCK = "//blocks/double_tail:double_tail_procedural"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: each block's cells and circuit
    on each PDK as its layout action wrote them, by block and PDK; what the
    procedural layout's host's action wrote on each PDK, read; and what
    draws the script in the test's process."""

    cells: dict[tuple[str, str], Path] = {}
    circuits: dict[tuple[str, str], Path] = {}
    written: dict[str, script_layout.Written] = {}
    layout: script_drawer.ScriptLayout


def _top(block: str, pdk: str) -> cell_pb2.Cell:
    """The top cell that `block`'s layout action drew on `pdk`."""
    library = cell_pb2.Library.FromString(_Files.cells[(block, pdk)].read_bytes())
    (top,) = (cell for cell in library.cells if cell.name == library.top)
    return top


def _across(cell: cell_pb2.Cell) -> tuple[list[str], list[str]]:
    """`cell`'s rows as it records them, its transistor rows and its tap
    rows, each but for where it stands up and down, which the gaps that
    its routing needs set, and a tap row's rail's height, which the double
    tail's diagram widens on its ground rail, where the straps from the
    rows on both its sides land (double_tail.stk): their plans, and where
    they stand across."""
    transistors = []
    for row in cell.geometry.transistor_rows:
        copy = cell_pb2.TransistorRow()
        copy.CopyFrom(row)
        copy.active.ClearField("y0")
        copy.active.ClearField("y1")
        transistors.append(str(copy))
    taps = []
    for tap in cell.geometry.tap_rows:
        copied = cell_pb2.TapRow()
        copied.CopyFrom(tap)
        copied.tap.ClearField("y0")
        copied.tap.ClearField("y1")
        copied.ClearField("rail_height_nm")
        taps.append(str(copied))
    return transistors, taps


def _vias(graph: Graph) -> set[str]:
    """The names of `graph`'s vias."""
    return {n.via.name for n in graph.nodes if n.WhichOneof("kind") == "via"}


class DoubleTailProceduralLayoutTest(unittest.TestCase):
    def test_places_the_rows_that_the_diagram_routes(self) -> None:
        # Both blocks place the double tail's rows, whose gaps are auto, so
        # that each lowering widens them to the room that its own routing
        # needs: the procedural layout's rows, as its cells record them,
        # are the double tail's diagram's, but for where they stand up and
        # down and its tap rows' rails' heights. The rows draw nothing on m2
        # and above, which is the routing's.
        for pdk in DOUBLE_TAIL_PROCEDURAL.processes:
            with self.subTest(pdk=pdk):
                procedural = _top("double_tail_procedural", pdk)
                drawn = _top("double_tail", pdk)
                self.assertTrue(procedural.geometry.transistor_rows)
                self.assertEqual(_across(procedural), _across(drawn))
                self.assertEqual(
                    list(procedural.geometry.dummies), list(drawn.geometry.dummies)
                )
                package = circuit_pb2.Package.FromString(
                    _Files.circuits[("double_tail_procedural", pdk)].read_bytes()
                )
                (module,) = (m for m in package.modules if m.name == package.top)
                self.assertEqual(
                    {pin.net for pin in procedural.geometry.pins},
                    {port.name for port in module.ports},
                )
                rows = _Files.written[pdk].rows
                self.assertTrue(rows.shapes)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "m4") for s in rows.shapes)
                )

    def test_writes_in_its_process_what_its_actions_wrote(self) -> None:
        # The host's run in the test's process, as a tool runs it
        # (`ScriptLayout.written`), writes at the block's parameters what its
        # `LedareScriptLayout` actions wrote, byte for byte: the rows'
        # declarations, their statements, the rows placed and the
        # `Expanded`, so that what a tool or a test draws in its process is
        # the build's.
        for pdk_name in DOUBLE_TAIL_PROCEDURAL.processes:
            with self.subTest(pdk=pdk_name):
                p = DOUBLE_TAIL_PROCEDURAL.parameters(pdk_name, DoubleTailParameters)
                written = _Files.layout.written(p, pdk_testing.load(pdk_name))
                action = _Files.written[pdk_name]
                for field in ("declarations", "statements", "rows", "expanded"):
                    self.assertEqual(
                        getattr(written, field).SerializeToString(deterministic=True),
                        getattr(action, field).SerializeToString(deterministic=True),
                        field,
                    )

    def test_mirrors_its_routes(self) -> None:
        self._mirrors(stated=True)

    def test_mirrors_its_doubled_vias_without_single_cuts(self) -> None:
        self._mirrors(stated=False)

    def _mirrors(self, *, stated: bool) -> None:
        # Each route pair is its mirror image but for the outputs' crossing.
        # Check paired vias' pads and cuts directly, with the block's single
        # cuts, which its parameters state, and without them. The complete
        # outputs, crossing pads included, must have equal areas on every
        # layer too.
        for pdk_name in DOUBLE_TAIL_PROCEDURAL.processes:
            with self.subTest(pdk=pdk_name):
                pdk = pdk_testing.load(pdk_name)
                p = DOUBLE_TAIL_PROCEDURAL.parameters(pdk_name, DoubleTailParameters)
                if not stated:
                    p.ClearField("single_cuts")
                # The drawing program's drawing, read back from what it
                # wrote: what its lowering drew (`--drawn`) and the rows
                # that it drew on (`--lowered-rows`), which the inspection
                # reads.
                drawn = _Files.layout.drawn(p, pdk)
                graph = drawn.expanded.graph
                if stated:
                    # The graph that the host's action wrote, at the
                    # block's parameters.
                    action = _Files.written[pdk_name].expanded
                    self.assertEqual(
                        graph.SerializeToString(deterministic=True),
                        action.graph.SerializeToString(deterministic=True),
                    )
                vias = _vias(graph)
                frame = Frame("mirror_x", 0, 0)
                shapes = drawn.lowered.shapes
                paired = 0
                for correspondence in graph.correspondences:
                    for pair in correspondence.pairs:
                        a, b = pair.first, pair.second
                        if a not in vias or b not in vias:
                            continue
                        paired += 1
                        left = [
                            (s.layer, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
                            for owner, s in shapes
                            if owner == a
                        ]
                        right = []
                        for owner, s in shapes:
                            if owner == b:
                                r = frame.rect(s.rect)
                                right.append((s.layer, r.x0, r.y0, r.x1, r.y1))
                        self.assertTrue(left, a)
                        self.assertEqual(sorted(left), sorted(right), (a, b))
                self.assertGreater(paired, 0)
                if not stated and pdk_name == "gf180mcuD":
                    for via in ("feedback_high_lift", "outn_gates.feedback_high_lift"):
                        self.assertGreaterEqual(
                            sum(
                                owner == via and s.layer == "via2"
                                for owner, s in shapes
                            ),
                            2,
                            via,
                        )
                rows = drawn.lowered_rows
                assert rows is not None
                reports = {
                    net: inspect(
                        drawn.schematic,
                        drawn.lowered,
                        rows,
                        net=net,
                        frame=Frame("mirror_x", 0, 0),
                        layers=("m1", "m2", "m3", "m4", "via1", "via2", "via3"),
                        radius_nm=1000,
                    )
                    for net in ("inp", "fn", "outp")
                }
                added = 0
                for net, report in reports.items():
                    self.assertFalse(report.unmapped_nets, net)
                    self.assertFalse(
                        any(
                            c.differences
                            for c in report.comparisons
                            if c.role == c.ROUTE and c.net not in ("outp", "outn")
                        ),
                        net,
                    )
                    # Each route's area on a layer is the union's of the
                    # rows' shapes of its net there and of what the lowering
                    # drew of it, the rows' adding to some route's, so that
                    # rows that the inspection dropped would show.
                    for c in report.comparisons:
                        if c.role != c.ROUTE:
                            continue
                        own = [
                            Rect.of(s.rect)
                            for s in rows.shapes
                            if s.net == c.net and s.layer == c.layer
                        ]
                        drew = [
                            s.rect
                            for _, s in drawn.lowered.shapes
                            if s.net == c.net and s.layer == c.layer
                        ]
                        whole = sum(r.area for r in difference([*own, *drew]))
                        self.assertEqual(c.area_nm2, whole, (net, c.layer))
                        if whole > sum(r.area for r in difference(drew)):
                            added += 1
                self.assertGreater(added, 0)
                owners = {
                    owner
                    for comparison in reports["outp"].comparisons
                    if comparison.net in ("outp", "outn")
                    for residual in comparison.differences
                    for owner in residual.owners
                }
                self.assertTrue(owners & {"cross_p", "cross_n"})
                cell = drawn.cell
                for layer in {
                    s.layer for s in cell.shapes if s.net in ("outp", "outn")
                }:
                    a = [
                        s.rect
                        for s in cell.shapes
                        if s.net == "outp" and s.layer == layer
                    ]
                    b = [
                        s.rect
                        for s in cell.shapes
                        if s.net == "outn" and s.layer == layer
                    ]
                    self.assertEqual(
                        sum(r.area for r in difference(a)),
                        sum(r.area for r in difference(b)),
                        layer,
                    )

    def test_draws_without_the_dummy_switches(self) -> None:
        # As a sweep's variant that clears them draws it, with the block's
        # single cuts: the script declares the rows without them, and routes
        # those rows, a pin of each port among them.
        for pdk_name in DOUBLE_TAIL_PROCEDURAL.processes:
            with self.subTest(pdk=pdk_name):
                p: DoubleTailParameters = DOUBLE_TAIL_PROCEDURAL.parameters(
                    pdk_name, DoubleTailParameters
                )
                p.ClearField("dummy_switches")
                layout = _Files.layout.draw(p, pdk_testing.load(pdk_name))
                self.assertEqual(
                    {pin.net for pin in layout.cell.pins},
                    set(layout.schematic.connections),
                )


def _by_block_and_pdk(given: list[str]) -> dict[tuple[str, str], Path]:
    found = {}
    for argument in given:
        key, _, rlocation = argument.partition("=")
        block, _, pdk = key.partition(":")
        found[(block, pdk)] = _runfile(rlocation)
    return found


def _written(given: list[list[str]]) -> dict[str, script_layout.Written]:
    """What the host's action wrote on each PDK, its files read."""

    def file(rlocations: list[str], suffix: str) -> Path:
        (found,) = (r for r in rlocations if r.endswith(suffix))
        return _runfile(found)

    return {
        pdk: script_layout.Outputs(
            file(rlocations, "_layout_script_declarations.binpb"),
            file(rlocations, "_layout_script_rows_statements.binpb"),
            file(rlocations, "_layout_script_rows.binpb"),
            file(rlocations, "_layout_script_expanded.binpb"),
        ).read()
        for pdk, *rlocations in given
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--script", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--draw", required=True)
    for flag in ("--cells", "--circuit"):
        parser.add_argument(flag, action="append", default=[])
    parser.add_argument("--layout-script", action="append", nargs="+", default=[])
    arguments, rest = parser.parse_known_args()
    _Files.cells = _by_block_and_pdk(arguments.cells)
    _Files.circuits = _by_block_and_pdk(arguments.circuit)
    _Files.written = _written(arguments.layout_script)
    _Files.layout = script_drawer.ScriptLayout(
        double_tail,
        diagram.Diagram(
            _runfile(arguments.script),
            _runfile(arguments.descriptors),
            tuple(DOUBLE_TAIL_PROCEDURAL.processes),
            _BLOCK,
            script=True,
        ),
        _runfile(arguments.host),
        draw_program=_runfile(arguments.draw),
    )
    unittest.main(argv=[sys.argv[0], *rest])
