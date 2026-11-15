"""The stick diagrams' harness's own functions, without a block
(stick_layouts.py, stick_layouts_compare.py): what it takes of netgen's
reports of LVS that fails, real ones, of netlists that don't match and of
property errors; the vias and segments that the comparison counts per net,
on a graph whose pins' names differ from their terminals'; and that the failure list (stick_layouts_failures.py)
names only variants that the harness draws, each of its block, whose keys
the test's arguments give, `--variant=block:name:pdk` each."""

from __future__ import annotations

import argparse
import inspect
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from typing import Any, cast
from unittest import mock

from python.runfiles import runfiles

from ic.framework_tests import stick_layouts
from ic.framework_tests.stick_layouts_compare import counts
from ic.framework_tests.stick_layouts_failures import FAILURES
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import (
    Export,
    Graph,
    Junction,
    NativeAccess,
    Pin,
    Segment,
    Via,
)

# The test's arguments: each variant that the harness draws, by its block,
# its name and its PDK.
DRAWN: list[tuple[str, str, str]] = []

# Real reports of netgen, in netgen_reports/, of LVS of the voltage
# divider's cell on gf180mcuD drawn from its diagram (2026-11-15) against
# its schematic's netlist edited: one resistor left out, which netgen finds
# a mismatch of the netlists; and one resistor 2 um wide where it is 1 um,
# and one 3 um wide with another 8 um long where it is 6 um, which it finds
# property errors of netlists that match.
_REPORTS = "_main/ic/framework_tests/netgen_reports"


def _report(name: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(f"{_REPORTS}/{name}.report")
    assert found is not None, name
    return Path(found).read_text()


def _box(net: str) -> Shape:
    return Shape("m1", Rect(0, 0, 100, 100), net)


class StickLayoutsTest(unittest.TestCase):
    def test_lvs_mismatches_are_netgens_marked_lines(self) -> None:
        self.assertEqual(
            stick_layouts.mismatches(
                "Netlists do not match.", _report("divider_missing_resistor")
            ),
            "Final result: Netlists do not match.\n"
            "Cell voltage_divider_23ceb2d91843 (1) disconnected node: out\n"
            "Cell voltage_divider_23ceb2d91843 (1) disconnected node: out\n"
            "ppolyf_u_1k (3->2) |ppolyf_u_1k (2->1) **Mismatch**\n"
            "Number of devices: 2 **Mismatch** |Number of devices: 1 **Mismatch**\n"
            "Number of nets: 3 **Mismatch** |Number of nets: 2 **Mismatch**\n"
            "Net: vss |(no matching net)\n"
            "Instance: ppolyf_u_1k:1 |(no matching instance)\n",
        )

    def test_lvs_property_errors_keep_the_devices_and_their_values(self) -> None:
        wider = stick_layouts.mismatches(
            "Circuits match uniquely.", _report("divider_wider_resistor")
        )
        both = stick_layouts.mismatches(
            "Circuits match uniquely.", _report("divider_wider_longer_resistors")
        )
        self.assertEqual(
            both,
            "Final result: Circuits match uniquely.\n"
            "Netlists match uniquely with property errors.\n"
            "ppolyf_u_1k:0 vs. ppolyf_u_1k:R0:\n"
            "r_length circuit1: 1.2e-05 circuit2: 8e-06 (delta=40%, cutoff=1%)\n"
            "Circuit 1 parallel/series network does not match Circuit 2\n"
            "Circuit 1 instance ppolyf_u_1k:0 network:\n"
            "r_length = 1.2e-05\n"
            "r_width = 1e-06\n"
            "S = 1\n"
            "Circuit 2 instance ppolyf_u_1k:R0 network:\n"
            "m = 1\n"
            "r_length = 8e-06\n"
            "r_width = 1e-06\n"
            "+\n"
            "m = 1\n"
            "r_length = 6e-06\n"
            "r_width = 3e-06\n"
            "The following cells had property errors:\n"
            "voltage_divider_23ceb2d91843\n",
        )
        # Another size is another failure, which the list tells apart.
        self.assertIn("r_width = 2e-06\n", wider)
        self.assertNotEqual(wider, both)

    def test_counts_join_the_graphs_nodes_and_its_pins_to_their_terminals(
        self,
    ) -> None:
        # Each pin's name differs from its source, the terminal that it
        # stands for, as the expansion's names do; a via stands at a pin
        # and an access joins one, by their names in the graph.
        terminals = {
            "pair.x.sd.1": _box("x"),
            "pair.x.sd.2": _box("x"),
            "pair.y.gate.1": _box("y"),
        }
        graph = Graph(
            nodes=(
                Pin("t.x/pair.x.sd.1", "pair.x.sd.1"),
                Pin("t.x/pair.x.sd.2", "pair.x.sd.2"),
                Pin("t.y/pair.y.gate.1", "pair.y.gate.1"),
                Via("t.x/pair.x.sd.1.via", "m1", "m2"),
                Via("t.x/pair.x.sd.2.via", "m1", "m2", at="t.x/pair.x.sd.2"),
                Junction("t.y.left", "m2"),
                Via("col@t.y", "m2", "m3"),
                Junction("col.top", "m3"),
                Via("lone", "m2", "m3"),
                Junction("lone.top", "m3"),
            ),
            segments=(
                Segment("a", "m1", "t.x/pair.x.sd.1", "t.x/pair.x.sd.1.via", "up"),
                Segment(
                    "b", "m2", "t.x/pair.x.sd.1.via", "t.x/pair.x.sd.2.via", "right"
                ),
                Segment("c", "m2", "t.y.left", "col@t.y", "right"),
                Segment("d", "m3", "col@t.y", "col.top", "up"),
                Segment("e", "m3", "lone", "lone.top", "up"),
            ),
            accesses=(NativeAccess("t.y/acc", "t.y/pair.y.gate.1", "t.y.left", "up"),),
            exports=(Export("y", "d"),),
        )
        found = {
            net: (c.vias, dict(c.segments))
            for net, c in counts(graph, terminals).items()
        }
        self.assertEqual(
            found,
            {
                "x": (2, {"m1": 1, "m2": 1}),
                "y": (1, {"m2": 1, "m3": 1}),
                "(no pin)": (1, {"m3": 1}),
            },
        )

    def test_a_lowering_past_its_cpu_deadline_is_stopped(self) -> None:
        # A loop of Python's, as the folded cascode's discovery is, stopped
        # once it has spent a second of CPU time; and the timer cleared
        # where what runs within the deadline ends before it.
        start = time.process_time()
        with self.assertRaises(stick_layouts.LoweringOverrun):
            with stick_layouts._cpu_deadline(1):
                while True:
                    pass
        self.assertLess(time.process_time() - start, 5)
        with stick_layouts._cpu_deadline(1):
            pass
        self.assertEqual(signal.getitimer(signal.ITIMER_PROF), (0.0, 0.0))

    def test_the_harnesss_expansion_frees_nothing_unless_asked(self) -> None:
        # The harness's draw expands with no `--free`, the search's own mode
        # (decisions/authored_routing.md, "The expansion's freeing is the
        # search's own mode, ..."); only the draw report's program asks.
        variant = stick_layouts.Variant(
            "b", "v", "gf180mcuD", "", "", "p", "c", "i", "d"
        )
        diagram = stick_layouts.Diagram("b", "b.stk", "set", "m", "gf180mcuD")
        programs = stick_layouts.Programs("stick_expand", "pdk")
        rows = SimpleNamespace(SerializeToString=lambda: b"")
        native = cast(Any, SimpleNamespace(placed=SimpleNamespace(rows=rows)))
        ran: list[list[str]] = []

        def run(
            command: list[str], **kwargs: object
        ) -> subprocess.CompletedProcess[str]:
            ran.append(command)
            return subprocess.CompletedProcess(command, 0, "", "")

        with (
            tempfile.TemporaryDirectory() as work,
            mock.patch.object(stick_layouts.subprocess, "run", run),
        ):
            stick_layouts._expand(variant, diagram, programs, native, Path(work))
            stick_layouts._expand(
                variant, diagram, programs, native, Path(work), "t1,t2"
            )
        self.assertFalse([a for a in ran[0] if a.startswith("--free")], ran[0])
        self.assertIn("--free=t1,t2", ran[1])
        # The harness's own draws give no `free`, which `draw` defaults to
        # none.
        self.assertIsNone(
            inspect.signature(stick_layouts.draw).parameters["free"].default
        )

    def test_the_failure_list_names_only_variants_that_are_drawn(self) -> None:
        drawn = {(name, pdk): block for block, name, pdk in DRAWN}
        self.assertEqual(
            sorted(k for k in FAILURES if k not in drawn),
            [],
            "entries of variants that the harness doesn't draw",
        )
        self.assertEqual(
            sorted(
                k
                for k, entry in FAILURES.items()
                if drawn.get(k, entry.block) != entry.block
            ),
            [],
            "entries of another block than their variant's",
        )
        for key, entry in FAILURES.items():
            with self.subTest(key):
                self.assertIn(entry.stage, stick_layouts.STAGES)
                self.assertTrue(entry.why)
                self.assertTrue(entry.fails_with)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--variant", action="append", default=[])
    args, rest = parser.parse_known_args()
    for given in args.variant:
        block, name, pdk = given.split(":")
        DRAWN.append((block, name, pdk))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
