# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's lowering on the procedural double tail's graph
(blocks/double_tail/double_tail.stk.star, the block
`double_tail_procedural`'s layout): the drawing program draws the host's graph
the same whatever its routing objects are called (through the shared lowering
stand-in, `ledare/layout/routing/renaming.py`), with the dummy switches' routes
and without them.

The block's own tests of its layout are in
blocks/double_tail/double_tail_procedural_layout_test.py.

    double_tail_procedural_test --script=<rlocation> --descriptors=<rlocation>
        --host=<rlocation> --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import dataclasses
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import block as block_lib
from ledare.layout.drawers import script_drawer
from ledare.layout.routing.renaming import fingerprints
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks
from ledare.pdk import testing as pdk_testing

DOUBLE_TAIL_PROCEDURAL = block_lib.load("//blocks/double_tail:double_tail_procedural")
double_tail = block_lib.load("//blocks/double_tail:double_tail").generator

_BLOCK = "//blocks/double_tail:double_tail_procedural"


class _Files:
    """What draws the script, from the test's arguments."""

    layout: script_drawer.ScriptLayout
    draw_bin: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def params(name: str, dummy_switches: bool) -> DoubleTailParameters:
    """The block's, which state the dummy switches, or without them."""
    p = DOUBLE_TAIL_PROCEDURAL.parameters(name, DoubleTailParameters)
    if not dummy_switches:
        p.ClearField("dummy_switches")
    return p


class DoubleTailProceduralTest(unittest.TestCase):
    def test_reversed_names_draw_the_same(self) -> None:
        # The drawing program draws the host's graph the same whatever its
        # routing objects are called (ledare/layout/routing/renaming.py), with
        # the dummy switches' routes and without them.
        for pdk_name in DOUBLE_TAIL_PROCEDURAL.processes:
            pdk = pdk_testing.load(pdk_name)
            for dummy_switches in (True, False):
                p = params(pdk_name, dummy_switches)
                with self.subTest(pdk=pdk_name, dummy_switches=dummy_switches):

                    def run(
                        wrapped: Path,
                        p: DoubleTailParameters = p,
                        pdk: pdks.Pdk = pdk,
                    ) -> str:
                        replaced = dataclasses.replace(
                            _Files.layout, draw_program=wrapped
                        )
                        return replaced.drawn(p, pdk).cell.fingerprint()

                    first, renamed = fingerprints(run, draw_bin=_Files.draw_bin)
                    self.assertEqual(renamed, first)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--script", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--draw", required=True)
    arguments, rest = parser.parse_known_args()
    _Files.draw_bin = _runfile(arguments.draw)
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
        draw_program=_Files.draw_bin,
    )
    unittest.main(argv=[sys.argv[0], *rest])
