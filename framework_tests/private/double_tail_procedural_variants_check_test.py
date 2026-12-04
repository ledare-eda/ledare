# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""DRC and LVS of the procedural double tail's layout
(blocks/double_tail/double_tail.stk.star, the block
`double_tail_procedural`'s) at the size variants of its sizes, the double
tail's, that take the other side of each of its routes that depend on the
parameters (`VARIANTS`), which those sizes don't reach: a procedural
layout's branches by the sizes, at sizes that no target of it uses, each
drawn through `ScriptLayout` (ledare/layout/drawers/script_drawer.py)
and checked to take the branches that it is for, which the host's graph
names. Some clear the dummy switches, as with them MD11's tail2 contacts
end the PMOS row and the rail always has room for vdd_top's landing. The
block's own suite checks the layout at its sizes.

The layouts are drawn and checked one after the other (tests run with one
worker, LEDARE_WORKERS=1 in .bazelrc).

    double_tail_procedural_variants_check_test <pdk> <magic> <netgen>
        <script> <descriptors> <host> <draw>

each a program's or a file's rlocation path but the PDK.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import block as block_lib
from ledare.layout import dummies, gds
from ledare.layout.block_golden import CHANGES
from ledare.layout.drawers import script_drawer
from ledare.layout.routing.graph_pb2 import Graph
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.signoff.drc import drc_check
from ledare.toolbox.lvs import lvs_check

DOUBLE_TAIL_PROCEDURAL = block_lib.load("//blocks/double_tail:double_tail_procedural")
double_tail = block_lib.load("//blocks/double_tail:double_tail").generator

PDK = MAGIC = NETGEN = SCRIPT = DESCRIPTORS = HOST = DRAW = ""

# The smallest set of size variants of the block's sizes that takes the
# other side of each choice that those sizes take one side of (a
# variant as block_golden names it: a size field and a change, with the
# dummy switches or without them), by PDK, each with the branches that
# it takes. Those sizes land each supply's via on its rail, beside the
# outer strap, approach the latch's gates between them, and join two
# rows' ground straps at one point on the axis.
EXTENSION = "m1 rail extension"
AXIS_SIDE = "axis-side feedback"
JOINTS = "ground joints off the axis"
VARIANTS: dict[str, dict[tuple[str, str, bool], set[str]]] = {
    "gf180mcuD": {
        # Without the dummy switches the rail has no room beyond the PMOS
        # row's outer strap: an m1 extension to a landing beyond it,
        # beside which the lowering fills a notch; and the feedback's
        # branches from the axis side.
        ("latch_p", "fingers*2", False): {EXTENSION, AXIS_SIDE},
        # With them, the axis-side branches beside the dummies' clocks.
        ("latch_p", "fingers*2", True): {AXIS_SIDE},
        # The extension with the feedback's branches between the gates.
        ("tail2", "fingers*2", False): {EXTENSION},
        # Three pairs of the two stages' ground straps meet the rail at one
        # x, two of them off the axis. Without the dummy switches: with them,
        # MD11's clk riser crosses the input pair's gates by more than MP.10's
        # 1 %, which the lowering's keep-off refuses, as at some size
        # variants (framework_tests/private/BUILD.bazel, above
        # double_tail_size_variants_golden).
        ("tail1", "multiplier*2", False): {JOINTS},
    },
    "sky130A": {
        # Without the dummy switches, a width that the pictures can't draw:
        # an m1 rail extension. No variant of one change takes the
        # axis-side branches on sky130A; gf180mcuD's do.
        ("tail2", "width*3/2", False): {EXTENSION},
    },
}


def branches(graph: Graph) -> set[str]:
    """The branches by the sizes that the host's graph takes, by its
    segments' names, which the script gives as the Python did: a supply's
    m1 extension, the feedback's high branch fed from its lift on the axis
    side, and a ground joint off the axis, where a latch_n strap meets the
    pin of an input row's strap rather than ground_center."""
    found = set()
    for segment in graph.segments:
        if segment.name.endswith("rail_extension"):
            found.add(EXTENSION)
        if segment.name.endswith("feedback_high_feed") and segment.start.endswith(
            "feedback_high_lift"
        ):
            found.add(AXIS_SIDE)
        if "latch_n.supply" in segment.name and "input.rail" in segment.end:
            found.add(JOINTS)
    return found


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class DoubleTailProceduralVariantsCheckTest(unittest.TestCase):
    def test_variants_pass_drc_and_lvs(self) -> None:
        pdk = pdk_testing.load(PDK)
        layout = script_drawer.ScriptLayout(
            double_tail,
            diagram.Diagram(
                runfile(SCRIPT),
                runfile(DESCRIPTORS),
                tuple(DOUBLE_TAIL_PROCEDURAL.processes),
                "//blocks/double_tail:double_tail_procedural",
                script=True,
            ),
            runfile(HOST),
            draw_program=runfile(DRAW),
        )
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for (field, change, dummy_switches), taken in VARIANTS[PDK].items():
            with self.subTest(
                variant=f"{field} {change}", dummy_switches=dummy_switches
            ):
                p = DOUBLE_TAIL_PROCEDURAL.parameters(PDK, DoubleTailParameters)
                CHANGES[change](getattr(p, field), pdk.grid_nm)
                if not dummy_switches:
                    p.ClearField("dummy_switches")
                # The host states the parameters' single cuts, as the
                # block's actions do.
                drawn = layout.drawn(p, pdk)
                self.assertEqual(branches(drawn.expanded.graph), taken)
                block = drawn.schematic
                cell = drawn.cell
                name = f"{field}_{change}_{dummy_switches}".replace("*", "x")
                name = name.replace("/", "_")
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                spice = directory / "schematic.spice"
                gds.write(cell, Tech(pdk), drawing)
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                self.assertEqual(drc.violations, 0, drc)
                lvs = lvs_check.lvs_report(
                    runfile(MAGIC),
                    runfile(NETGEN),
                    pdk,
                    drawing,
                    spice,
                    directory / "lvs",
                    config=pdk_testing.lvs_config_path(pdk.name),
                )
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN, SCRIPT, DESCRIPTORS, HOST, DRAW = sys.argv[1:8]
    del sys.argv[1:8]
    unittest.main()
