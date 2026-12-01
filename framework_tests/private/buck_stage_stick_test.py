# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the buck
stage (blocks/buck_stage), which draws from its own diagram,
buck_stage.stk: the counterparts on Stick of what its pictures' test held
(proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram
or from a copy changed in memory:

- MN's row in its guard ring of the substrate's taps, and on gf180mcuD
  that ring in a second ring of n-well taps, which its parameters choose
  (`second_ring`), as the pictures' stack of MP's rows over `MN_RING` or
  `MN_SECOND_RING` chose: the rings named by their top rails, as a
  diagram names a ring;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell, its widths included.

The test draws four times, the diagram and the relabelled copy on each
PDK, and each Bazel shard draws one of them (`Shard`), so that no
shard draws on sky130A twice. The two are compared through the cell that
the block's layout action drew from the diagram on the PDK
(`buck_stage_<pdk>_cells.binpb`): the diagram's draw in the test's process
draws that cell, and so does the relabelled copy's, so the copy draws what
the diagram draws, as when the two were compared in one process, and a
built cell drawn otherwise, at other parameters or by another lowering,
fails rather than passing.

What it says elsewhere is held elsewhere: its routing as expanded by
stick_expansions_golden, the cells that the harness lowers, with DRC and
LVS, by stick_buck_stage_check_test_<pdk>, the expansions and declarations
of the build's actions by stick_chain_test, the points that its symmetry
statements leave without an image, none as it states no symmetry, by
stick_diagrams_test (stick/buck_stage_unpaired.commented.txt), its layout's cells by
the block's own golden, and the voltage check's holding of its statement of
MN's drain by buck_stage_forward_bias_test.

    buck_stage_stick_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --built-cells <rlocation> ...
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
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks
from third_party.python.shard import Shard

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
    # The cells that the block's layout action drew, by PDK.
    built: dict[str, Path]
    # This shard's draws (`_DRAWS`).
    draws: tuple[tuple[str, str], ...]


# The test's draws, each a kind, the diagram's or the relabelled copy's, on
# a PDK, which the shards take round robin, one each.
_DIAGRAM = "diagram"
_RELABELLED = "relabelled"
_DRAWS = tuple(
    (kind, name)
    for kind in (_DIAGRAM, _RELABELLED)
    for name in buck_stage_parameters.PROCESSES
)


def _drawing(kind: str) -> tuple[str, ...]:
    """The PDKs that this shard draws `kind` on."""
    return tuple(name for k, name in _Files.draws if k == kind)


def params(name: str) -> BuckStageParameters:
    return buck_stage_parameters.parameters(name)


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _layout(text: str | None = None) -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "buck_stage.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        buck_stage,
        diagram.Diagram(
            path, _Files.descriptors, tuple(buck_stage_parameters.PROCESSES), _BLOCK
        ),
        _Files.programs,
    )


@functools.cache
def _drawn(name: str) -> diagram_drawer.DrawnLayout:
    """The block drawn from its diagram on `name`, at its parameters."""
    return _layout().draw(params(name), pdks.load(name))


def _built(name: str) -> str:
    """The fingerprint of the cell that the block's layout action drew on
    `name`."""
    library = cell_pb2.Library.FromString(_Files.built[name].read_bytes())
    return from_library(library).fingerprint()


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
        self.assertEqual(set(expected), set(buck_stage_parameters.PROCESSES))
        for name in _drawing(_DIAGRAM):
            with self.subTest(pdk=name):
                self.assertEqual(params(name).second_ring, name == "gf180mcuD")
                found = {
                    (r.name, r.net, r.well, r.devices, r.around)
                    for r in _drawn(name).cell.guard_rings
                }
                self.assertEqual(found, expected[name])


class BuiltTest(unittest.TestCase):
    def test_diagram_draws_the_built_cell(self) -> None:
        # The diagram drawn in the test's process draws the cell that the
        # block's layout action drew, which the relabelled copy's draw is
        # compared with.
        for name in _drawing(_DIAGRAM):
            with self.subTest(pdk=name):
                self.assertEqual(_drawn(name).cell.fingerprint(), _built(name))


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
        # statements give the nets included: the cell that the block's
        # layout action drew, which the diagram draws (`BuiltTest`).
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        for name in _drawing(_RELABELLED):
            with self.subTest(pdk=name):
                layout = _layout(relabelled).draw(params(name), pdks.load(name))
                self.assertEqual(layout.cell.fingerprint(), _built(name))


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    # Each `<block>_<pdk>_cells.binpb`.
    p.add_argument("--built-cells", nargs="+", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    _Files.built = {
        name: _runfile(
            next(
                path
                for path in args.built_cells
                if path.endswith(f"_{name}_cells.binpb")
            )
        )
        for name in buck_stage_parameters.PROCESSES
    }
    _Files.draws = tuple(Shard.from_env().select(_DRAWS))
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
