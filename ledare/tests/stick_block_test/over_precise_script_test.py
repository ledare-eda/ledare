# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The statements that a procedural layout states of a placed block's matched
group by its members' paths, held to those that the stick diagram that draws
the same block states: over_precise.stk.star's and over_precise.stk's, in
each of the block's variants on both PDKs, as their actions wrote them (the
host's `Expanded` and Stick's expansion's). The layout's statements are the
same messages, a waiver's and a same metal's members by their paths among
them, in their order, as are the graph's same metals but for their names,
each format's text of its statement. And each twin that `--drawn` names,
whose columns cross X1 held within its row (`within`), as the diagram writes
them between the row's ends, draws what the diagram draws: its golden file's
entries are the diagram's, each file held to its drawing by its own golden
test.

    over_precise_script_test <pdk>|<variant>|<script's Expanded>|<diagram's Expanded> ...
        --drawn=<script's golden file>|<diagram's golden file> ...
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import golden_pb2
from ledare.layout.routing import graph_pb2
from ledare.layout.stick.expansion import expansion_pb2

_DRAWN = "--drawn="


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _expanded(rlocation: str) -> expansion_pb2.Expanded:
    return expansion_pb2.Expanded.FromString(_runfile(rlocation).read_bytes())


def _golden(rlocation: str) -> golden_pb2.GoldenFile:
    return text_format.Parse(_runfile(rlocation).read_text(), golden_pb2.GoldenFile())


def _unnamed(expanded: expansion_pb2.Expanded) -> list[graph_pb2.SameMetal]:
    """The graph's same metals of `expanded`, each without its name."""
    found = []
    for same in expanded.graph.same_metals:
        copy = graph_pb2.SameMetal()
        copy.CopyFrom(same)
        copy.ClearField("name")
        found.append(copy)
    return found


class OverPreciseScriptTest(unittest.TestCase):
    def test_the_script_states_what_the_diagram_states(self) -> None:
        stated = 0
        for argument in sys.argv[1:]:
            if argument.startswith(_DRAWN):
                continue
            pdk, variant, script, diagram = argument.split("|")
            ours = _expanded(script)
            theirs = _expanded(diagram)
            with self.subTest(pdk=pdk, variant=variant):
                self.assertEqual(list(ours.statements), list(theirs.statements))
                self.assertEqual(_unnamed(ours), _unnamed(theirs))
                members = [
                    list(s.same_metal.members or s.allow_unrelated_conductors.members)
                    for s in ours.statements
                ]
                stated += ["X1/M1", "X1/M2"] in members
        # Each of the three variants that state X1's group, on each PDK.
        self.assertEqual(stated, 6)

    def test_the_twins_whose_columns_cross_x1_draw_what_the_diagram_draws(self) -> None:
        drawn = [a.removeprefix(_DRAWN) for a in sys.argv[1:] if a.startswith(_DRAWN)]
        for pair in drawn:
            script, diagram = pair.split("|")
            ours = _golden(script)
            theirs = _golden(diagram)
            with self.subTest(script=script):
                self.assertEqual(
                    [(e.name, e.drawn) for e in ours.entries],
                    [(e.name, e.drawn) for e in theirs.entries],
                )
                self.assertTrue(all(e.HasField("drawn") for e in ours.entries))
        # The default, the waiver and the same metal at "none".
        self.assertEqual(len(drawn), 3)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
