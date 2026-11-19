"""Ledare's stick diagrams, their expansion and the lowering on the buck
stage (blocks/buck_stage), which draws from its own diagram,
buck_stage.stk: the counterparts on Stick of what its pictures' test held
(proposals/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block (ledare/layout/stick/diagram.py,
`DiagramLayout`), from the diagram or from a copy changed in memory:

- MN's row in its guard ring of the substrate's taps, and on gf180mcuD
  that ring in a second ring of n-well taps, which its parameters choose
  (`second_ring`), as the pictures' stack of MP's rows over `MN_RING` or
  `MN_SECOND_RING` chose: the rings named by their top rails, as a
  diagram names a ring;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell, its widths included.

What it says elsewhere is held elsewhere: its routing as expanded by
stick_expansions_golden, the cells that the harness lowers, with DRC and
LVS, by stick_buck_stage_check_test_<pdk>, the expansions and declarations
of the build's actions by stick_chain_test, the points that its symmetry
statements leave without an image, none as it states no symmetry, by
stick_diagrams_test (stick/buck_stage_unpaired.txt), its layout's cells by
the block's own golden, and the voltage check's holding of its statement of
MN's drain by buck_stage_forward_bias_test.

    buck_stage_stick_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import functools
import re
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.buck_stage import buck_stage_parameters
from blocks.buck_stage.buck_stage import buck_stage
from blocks.buck_stage.buck_stage_pb2 import BuckStageParameters
from ledare.layout.layout import Layout
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks

_BLOCK = "//blocks/buck_stage:buck_stage"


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


def params(name: str) -> BuckStageParameters:
    return buck_stage_parameters.parameters(name)


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _layout(text: str | None = None) -> diagram.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "buck_stage.stk"
        path.write_text(text)
    return diagram.DiagramLayout(
        buck_stage,
        diagram.Diagram(
            path, _Files.descriptors, tuple(buck_stage_parameters.PROCESSES), _BLOCK
        ),
        _Files.programs,
    )


@functools.cache
def _drawn(name: str) -> Layout:
    """The block drawn from its diagram on `name`, at its parameters."""
    return _layout().draw(params(name), pdks.load(name))


class RingsTest(unittest.TestCase):
    def test_mn_in_its_rings(self) -> None:
        # MN's row in a guard ring of vss's substrate taps, which its top
        # rail names; on gf180mcuD, whose parameters state `second_ring`,
        # in a second ring of vdd's n-well taps around it, which IO.1 (a2)
        # asks around the forward-biased NCOMP that the schematic states.
        # MP's rows stand in no ring.
        expected = {
            "gf180mcuD": {
                ("ringtop", "vss", False, ("MN",), ""),
                ("outer_top", "vdd", True, ("MN",), "ringtop"),
            },
            "sky130A": {("ringtop", "vss", False, ("MN",), "")},
        }
        for name, rings in expected.items():
            with self.subTest(pdk=name):
                self.assertEqual(params(name).second_ring, name == "gf180mcuD")
                found = {
                    (r.name, r.net, r.well, r.devices, r.around)
                    for r in _drawn(name).cell.guard_rings
                }
                self.assertEqual(found, rings)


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
        # way round, which names every object of the graph otherwise, its
        # rows, rails and rings, draw the same cell, the widths that its
        # statements give the nets included.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        for name in buck_stage_parameters.PROCESSES:
            with self.subTest(pdk=name):
                layout = _layout(relabelled).draw(params(name), pdks.load(name))
                self.assertEqual(
                    layout.cell.fingerprint(), _drawn(name).cell.fingerprint()
                )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
    )
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
