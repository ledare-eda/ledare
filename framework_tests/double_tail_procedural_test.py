"""Ledare's lowering on the procedural double tail's graph
(blocks/double_tail/double_tail_procedural_layout.star, the block
`double_tail_procedural`'s layout): the lowering draws the graph that the
host writes the same whatever its objects are called, the graph read from
the host's `Expanded` (graph_messages.py's `graph_of_message`) and lowered
on the rows that the script declares, placed as the drawing step places
them, with the dummy switches' routes and without them.

The block's own tests of its layout are in
blocks/double_tail/double_tail_procedural_layout_test.py.

    double_tail_procedural_test --script=<rlocation> --descriptors=<rlocation>
        --host=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail import double_tail_procedural_parameters
from blocks.double_tail.double_tail import double_tail
from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.procedural import script_layout
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.renaming import fingerprints
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks

_BLOCK = "//blocks/double_tail:double_tail_procedural"


class _Files:
    """What draws the script, from the test's arguments."""

    layout: script_layout.ScriptLayout


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def params(name: str, dummy_switches: bool) -> DoubleTailParameters:
    """The block's, which state the dummy switches, or without them."""
    p = double_tail_procedural_parameters.parameters(name)
    if not dummy_switches:
        p.ClearField("dummy_switches")
    return p


class DoubleTailProceduralTest(unittest.TestCase):
    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the host's graph the same whatever its objects
        # are called (ledare/layout/routing/renaming.py), with the dummy
        # switches' routes and without them.
        for pdk_name in double_tail_procedural_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            for dummy_switches in (True, False):
                p = params(pdk_name, dummy_switches)
                with self.subTest(pdk=pdk_name, dummy_switches=dummy_switches):
                    written = _Files.layout.written(p, pdk)

                    def placed(
                        p: DoubleTailParameters = p,
                        written: script_layout.Written = written,
                    ) -> tuple[Layout, NativeRows]:
                        # The script's rows, placed afresh as the drawing
                        # step places them, its statements stated.
                        layout = Layout(double_tail(p, pdk), pdk)
                        native = script_layout.placed(
                            layout, p, written.declarations, written.statements, _BLOCK
                        )
                        layout.state(
                            *(
                                statement_of_message(m)
                                for m in written.expanded.statements
                            )
                        )
                        return layout, native

                    first, renamed = fingerprints(
                        placed, graph_of_message(written.expanded.graph)
                    )
                    self.assertEqual(renamed, first)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--script", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--host", required=True)
    arguments, rest = parser.parse_known_args()
    _Files.layout = script_layout.ScriptLayout(
        double_tail,
        diagram.Diagram(
            _runfile(arguments.script),
            _runfile(arguments.descriptors),
            tuple(double_tail_procedural_parameters.PROCESSES),
            _BLOCK,
            script=True,
        ),
        _runfile(arguments.host),
    )
    unittest.main(argv=[sys.argv[0], *rest])
