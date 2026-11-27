"""Ledare's stick diagrams, their expansion and the lowering on the power
switch (blocks/power_switch), which draws from its own diagram,
power_switch.stk: the counterparts on Stick of what its picture's test held
(proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block (ledare/layout/stick/diagram.py,
`DiagramLayout`), from the diagram or from a copy changed in memory:

- the parameters' widths, the diagram's `width(["vdd", "vvdd"], ...)`, a
  width in the graph and nothing else of it, which a sweep that clears
  them leaves out;
- what the lowering draws of them: arrays of cuts where the wide wires
  meet, and two cuts at each contact's via, where at least width vdd's and
  vvdd's columns meet the tracks and rails by two cuts each;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell.

What it says elsewhere is held elsewhere: its routing as expanded by
stick_expansions_golden, the cells that the harness lowers, with DRC and
LVS, by stick_power_switch_check_test_<pdk>, the expansions and
declarations of the build's actions by stick_chain_test, its cells at its
derived gaps against those gaps by derived_gaps_test, its substrate tie,
pins and its diagram's refusals by the block's own layout test, and its
layout's cells by the block's own golden. Its picture's test of the edit
tools has none: they go with the pictures (stick_blocks.md, Acceptance).

    power_switch_stick_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import dataclasses
import functools
import re
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from blocks.power_switch import power_switch_parameters
from blocks.power_switch.power_switch import power_switch
from blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
from ledare.layout.cell import Cell
from ledare.layout.layout import Layout
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk import pdk as pdks

_BLOCK = "//blocks/power_switch:power_switch"
_PDKS = power_switch_parameters.PROCESSES


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments, and a directory for the
    diagram's changed copies."""

    diagram: Path
    descriptors: Path
    programs: diagram.Programs
    copies: Path


def params(name: str) -> PowerSwitchParameters:
    return power_switch_parameters.parameters(name)


def _without_wire_width(p: PowerSwitchParameters) -> PowerSwitchParameters:
    """`p` with its wires' width cleared, as a sweep clears it, at least
    width; the rail keeps its width, without which the diagram doesn't
    lower (the MR of the port: "A sweep-only regression")."""
    least = PowerSwitchParameters()
    least.CopyFrom(p)
    least.ClearField("wire_width")
    return least


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _diagram(path: Path | None = None) -> diagram.Diagram:
    return diagram.Diagram(
        path or _Files.diagram, _Files.descriptors, tuple(_PDKS), _BLOCK
    )


def _layout(text: str | None = None) -> diagram.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = None
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "power_switch.stk"
        path.write_text(text)
    return diagram.DiagramLayout(power_switch, _diagram(path), _Files.programs)


@functools.cache
def _drawn(name: str, least: bool = False) -> Cell:
    """The block drawn from its diagram on `name`, at its parameters, or
    at least wire width where `least`."""
    p = params(name)
    return _layout().draw(_without_wire_width(p) if least else p, pdks.load(name)).cell


def _graphs(name: str) -> tuple[Graph, Graph]:
    """The diagram's graph at the parameters on `name`, and at least
    widths, both widths cleared, each expanded on the rows that the
    parameters place, as the picture's test expanded its picture twice on
    one placement."""
    pdk = pdks.load(name)
    stated = params(name)
    least = PowerSwitchParameters()
    least.CopyFrom(stated)
    least.ClearField("wire_width")
    least.ClearField("rail_width")
    found: list[Graph] = []
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        block = power_switch(stated, pdk)
        variant = diagram.variant_files(block, pdk, stated, work, "power_switch")
        declared, statements = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(_Files.programs, _diagram(), variant, declared, statements)
        native = diagram.place(
            Layout(block, pdk),
            stated,
            Declarations.FromString(declared.read_bytes()),
            Statements.FromString(statements.read_bytes()),
            _BLOCK,
        )
        rows = work / "rows.binpb"
        rows.write_bytes(diagram.rows_of(native))
        for k, p in enumerate((stated, least)):
            files = work / str(k)
            files.mkdir()
            each = diagram.variant_files(block, pdk, p, files, "power_switch")
            output = files / "expanded.binpb"
            diagram.expand(_Files.programs, _diagram(), each, rows, output)
            expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
            found.append(graph_of_message(expanded.graph))
    return found[0], found[1]


def _cuts(cell: Cell) -> Counter[tuple[str, str]]:
    """The cell's cuts of via1 and via2 on vdd and vvdd, by layer and net."""
    return Counter(
        (s.layer, s.net)
        for s in cell.shapes
        if s.layer in ("via1", "via2") and s.net in ("vdd", "vvdd")
    )


class WidthsTest(unittest.TestCase):
    def test_widths_size_the_same_graph(self) -> None:
        # The statement is a width of the supplies in the graph, which the
        # lowering draws, and changes nothing else of it; with the widths
        # cleared, a `None` that removes the statement, there is none.
        for name in _PDKS:
            with self.subTest(pdk=name):
                stated, least = _graphs(name)
                self.assertEqual(
                    [
                        (tuple(sorted(w.nets)), w.nm, tuple(sorted(w.layers)))
                        for w in stated.widths
                    ],
                    [(("vdd", "vvdd"), 1500, ("m2", "m3"))],
                )
                self.assertEqual(least.widths, ())
                self.assertEqual(dataclasses.replace(stated, widths=()), least)

    def test_arrays_where_the_wide_wires_meet(self) -> None:
        # With the widths, arrays of cuts where the wide wires meet: on m2
        # and m3, vvdd's column on each track and vdd's on the rail between
        # the rows, whose pads on m2 the width sizes though vdd has no run
        # there; but at the contacts, whose vias take two cuts each, and at
        # W's three landings, which on m4, which the width leaves out, keep
        # two at each layer. At least wire width, the rail at its own,
        # two cuts where a column meets a track: no single cut, so that the
        # picture's single cuts at the drains' tracks' ends on sky130A at
        # least width aren't stated (the port's MR).
        for name in _PDKS:
            with self.subTest(pdk=name):
                stated, least = _cuts(_drawn(name)), _cuts(_drawn(name, least=True))
                contacts = {"gf180mcuD": 26, "sky130A": 60}[name]
                self.assertEqual(least[("via2", "vvdd")], 2 * 2)
                self.assertGreaterEqual(stated[("via2", "vvdd")], 2 * 9)
                self.assertGreaterEqual(stated[("via2", "vdd")], 9 + 3 * 2)
                self.assertGreater(stated[("via2", "vvdd")], least[("via2", "vvdd")])
                self.assertEqual(stated[("via1", "vvdd")], contacts * 2)
                self.assertEqual(least[("via1", "vvdd")], contacts * 2)


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"[^"]*"')


def _relabelled(text: str) -> str:
    """`text` with each of its labels renamed, wherever it names one
    outside a string, so that the names sort the other way round."""
    labels = sorted(set(_LABEL.findall(text)))
    renamed = {label: f"z{len(labels) - k:03d}" for k, label in enumerate(labels)}
    word = re.compile(r"\b(" + "|".join(map(re.escape, labels)) + r")\b")
    parts = []
    start = 0
    for string in _STRING.finditer(text):
        parts.append(word.sub(lambda m: renamed[m[1]], text[start : string.start()]))
        parts.append(string[0])
        start = string.end()
    parts.append(word.sub(lambda m: renamed[m[1]], text[start:]))
    return "".join(parts)


class NamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, the
        # widths' segments and their arrays of cuts among them, draw the
        # same cell.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = _layout(relabelled).draw(params(name), pdks.load(name))
                self.assertEqual(layout.cell.fingerprint(), _drawn(name).fingerprint())


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
