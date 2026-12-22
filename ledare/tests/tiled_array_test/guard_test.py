# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The centroid guard over tiles, subcells that draw some units of a matched
group of capacitors (docs/proposals/done/parallel_passives.md, step 3a), drawn in
the test's process by the build's programs (`ScriptLayout`) from
guard.stk.star's cases on gf180mcuD:

- two rows of tiles with CA's and CB's units in unequal shares across a gap
  that the lowering derives, refused, naming the group and the gap; and
  drawn whole with the gap pinned, the block's waiver of the group's
  keep-off recorded in its cell;
- two rows of tiles across a pinned gap, all of C7_0's units in one and all
  of C7_2's in the other, C7_0 and C7_2 in parallel, with C6's in both:
  each plate the device that the block's cell records of it, by its tile,
  where the nets alone refuse them, and the group measured by the matching
  test;
- a gap that the lowering derives inside a tile, refused at the tile, and a
  tile's two frames, refused at the tile for its frames;
- a subcell that places two tiles of all of CA's units, beside a tile of
  CB's, refused for its gap that the lowering derives;
- CW in a row of its own between a row of one of CT's units and a tile of
  the other, counted, its units in the row and the tile's in its row of
  cells, refused across the gaps;
- a waiver of the group's keep-off in a tile, and in a subcell that holds
  the whole group through its tiles, each refused when it runs, as a group
  drawn in tiles is the block's own layout's to waive;
- a precise pair of MOSFETs, one in each of two subcells, a subcell's gap
  that the lowering derives refused at the subcell; and M1 in a subcell,
  its gap pinned, its row of cells between two rows of M2's fingers, the
  gaps between them refused at the block.

    guard_test --host=<rlocation> --draw=<rlocation> --descriptors=<rlocation>
        --script=<rlocation> --parameters=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.cell import from_library
from ledare.layout.cell_pb2 import Library
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script
from ledare.signoff import passive_units
from ledare.signoff.matching import matching_program
from ledare.tests.tiled_array_test.tiled_pb2 import TiledParameters

_BLOCK = "//ledare/tests/tiled_array_test:tiled"


class _Files:
    """The test's files, from its arguments."""

    host: Path
    draw: Path
    descriptors: Path
    script: Path
    parameters: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@schematic_script(parameters=TiledParameters)
def paired(p: TiledParameters, pdk: Pdk) -> str:
    """CA and CB, four units each, one precise group."""
    return """
    ports([inout("top"), inout("ba"), inout("bb"), ground("vss", no_connect = True)])
    unit = dict(l = p().unit_length, w = p().unit_width)
    capacitor("CA", "mim", a = net("top"), b = net("ba"), multiplier = 4, **unit)
    capacitor("CB", "mim", a = net("top"), b = net("bb"), multiplier = 4, **unit)
    intents([precise_match([part("CA"), part("CB")])])
    """


@schematic_script(parameters=TiledParameters)
def split(p: TiledParameters, pdk: Pdk) -> str:
    """C6, four units, and C7_0 and C7_2, two each, in parallel from top to
    b7, one precise group, as a DAC's bit split into two capacitors."""
    return """
    ports([inout("top"), inout("b6"), inout("b7"), ground("vss", no_connect = True)])
    unit = dict(l = p().unit_length, w = p().unit_width)
    capacitor("C6", "mim", a = net("top"), b = net("b6"), multiplier = 4, **unit)
    capacitor("C7_0", "mim", a = net("top"), b = net("b7"), multiplier = 2, **unit)
    capacitor("C7_2", "mim", a = net("top"), b = net("b7"), multiplier = 2, **unit)
    intents([precise_match([part("C6"), part("C7_0"), part("C7_2")])])
    """


@schematic_script(parameters=TiledParameters)
def whole(p: TiledParameters, pdk: Pdk) -> str:
    """CW and CT, two units each, one precise group."""
    return """
    ports([inout("top"), inout("bw"), inout("bt"), ground("vss", no_connect = True)])
    unit = dict(l = p().unit_length, w = p().unit_width)
    capacitor("CW", "mim", a = net("top"), b = net("bw"), multiplier = 2, **unit)
    capacitor("CT", "mim", a = net("top"), b = net("bt"), multiplier = 2, **unit)
    intents([precise_match([part("CW"), part("CT")])])
    """


@schematic_script(parameters=TiledParameters)
def pair(p: TiledParameters, pdk: Pdk) -> str:
    """M1 and M2, two fingers each, one precise group."""
    return """
    ports([inout("da"), inout("db"), inp("g"), ground("vss")])
    size = dict(w = 2000, l = 1000, fingers = 2)
    nmos("M1", "core", d = net("da"), g = net("g"), s = net("vss"), b = net("vss"), **size)
    nmos("M2", "core", d = net("db"), g = net("g"), s = net("vss"), b = net("vss"), **size)
    intents([precise_match([part("M1"), part("M2")])])
    """


def _drawn(case: str, depth: int = 1) -> diagram_drawer.DrawnLayout:
    """guard.stk.star's case `case` drawn on gf180mcuD at `depth`, of the
    schematic that the case draws."""
    text = re.sub(
        r"^CASE = .*$",
        f'CASE = "{case}"',
        _Files.script.read_text(),
        count=1,
        flags=re.M,
    )
    script = Path(tempfile.mkdtemp()) / "guard.stk.star"
    script.write_text(text)
    layout = script_drawer.ScriptLayout(
        {"whole": whole, "half": pair, "halves": pair, "split": split}.get(
            case, paired
        ),
        diagram.Diagram(
            script, _Files.descriptors, ("gf180mcuD",), _BLOCK, script=True
        ),
        _Files.host,
        depth,
        draw_program=_Files.draw,
    )
    parameters = TiledParameters.FromString(_Files.parameters.read_bytes())
    return layout.draw(parameters, pdk_testing.load("gf180mcuD"))


class GuardTest(unittest.TestCase):
    def _refused(self, case: str, words: str, depth: int = 1) -> None:
        with self.assertRaises(script_layout.ScriptError) as raised:
            _drawn(case, depth)
        self.assertIn(words, " ".join(str(raised.exception).split()))

    def test_tiles_across_a_derived_gap_in_unequal_shares_are_refused(self) -> None:
        self._refused(
            "rows",
            "CA+CB stand in rows `t0` to `t1` in unequal shares, and the lowering "
            "derives the gap t0 to t1, which could move the members' centroids apart",
        )

    def test_tiles_across_a_pinned_gap_are_drawn_the_blocks_waiver_recorded(
        self,
    ) -> None:
        library = _drawn("rows_pinned").library
        top = next(c for c in library.cells if c.name == library.top).geometry
        self.assertEqual(
            [(list(w.members), w.why) for w in top.allow_unrelated_conductors],
            [(["CA", "CB"], "the tiles' columns")],
        )

    def test_capacitors_in_parallel_in_tiles_are_each_their_own(self) -> None:
        """C7_0's units in the upper tile and C7_2's in the lower, beside
        C6's in both, on the same columns: the recognition gives each plate
        the device that the block's cell records of it, as its tile drew
        it, and the matching test measures the group of the three, which
        the nets alone refuse."""
        drawn = _drawn("split")
        pdk = pdk_testing.load("gf180mcuD")
        package = drawn.schematic.package
        found = passive_units.units(drawn.cell, package, pdk.descriptor.layout)
        rows: dict[int, list[passive_units.Unit]] = {}
        for unit in found:
            rows.setdefault(unit.body.y0, []).append(unit)
        self.assertEqual(
            [
                [u.device for u in sorted(rows[y], key=lambda u: u.body.x0)]
                for y in sorted(rows, reverse=True)
            ],
            [["C7_0", "C6", "C6", "C7_0"], ["C7_2", "C6", "C6", "C7_2"]],
        )
        report = matching_program.report(
            drawn.cell, package, pdk, filled=matching_program.answers(pdk)
        )
        self.assertEqual(report.error, "")
        (group,) = report.groups
        self.assertEqual((group.name, group.unchecked), ("C6+C7_0+C7_2", ""))
        rules = {r.rule: r for r in group.rules}
        self.assertEqual(
            (rules["unit_devices"].passed, rules["unit_devices"].detail),
            (True, "every plate 5 x 5 um"),
        )
        bare = Library()
        bare.CopyFrom(drawn.library)
        for cell in bare.cells:
            if cell.WhichOneof("body") == "geometry":
                del cell.geometry.passives[:]
        with self.assertRaisesRegex(
            passive_units.UnitError,
            "is C7_0 or C7_2, which are on the same nets",
        ):
            passive_units.units(from_library(bare), package, pdk.descriptor.layout)

    def test_a_derived_gap_inside_a_tile_is_refused_at_the_tile(self) -> None:
        self._refused(
            "tile",
            "the subcell `tile(2)` draws 4 of the 8 units of the group CA+CB, some and "
            "not all, and the lowering derives the gap r0 to r1",
        )

    def test_a_tile_of_two_frames_is_refused_for_its_frames(self) -> None:
        self._refused(
            "frames",
            "the subcell `framed` draws 4 of the 8 units of the group CA+CB, some and "
            "not all, and it places frames side by side",
        )

    def test_a_subcell_of_all_of_a_members_tiles_pins_its_gaps(self) -> None:
        self._refused(
            "outer",
            "the subcell `outer` draws 4 of the 8 units of the group CA+CB, some and "
            "not all, and the lowering derives the gap a0 to a1",
            depth=2,
        )

    def test_a_whole_capacitors_row_and_a_tile_are_counted(self) -> None:
        self._refused(
            "whole",
            "CT+CW stand in rows `units` to `t6` in unequal shares, and the lowering "
            "derives the gaps units to whole, whole to t6",
        )

    def test_a_tiles_waiver_of_its_group_is_refused(self) -> None:
        self._refused(
            "waive_tile",
            "`allow_unrelated_conductors` in the subcell `tile(0)` waives a matched "
            'group whose "CA" the subcell `tile(1)` draws',
        )

    def test_a_waiver_of_a_group_drawn_through_callees_is_refused(self) -> None:
        self._refused(
            "waive_outer",
            "`allow_unrelated_conductors` in the subcell `whole_group` waives a "
            'matched group whose "CA" the subcell `tile(8)` draws',
            depth=2,
        )

    def test_a_subcell_of_one_of_a_pair_of_mosfets_pins_its_gaps(self) -> None:
        self._refused(
            "half",
            "the subcell `half(M1)` draws 2 of the 4 fingers of the group M1+M2, "
            "some and not all, and the lowering derives the gap m to tie",
        )

    def test_a_row_of_cells_counts_its_subcells_fingers(self) -> None:
        self._refused(
            "halves",
            "M1+M2 stand in rows `top` to `bottom` in unequal shares, and the lowering "
            "derives the gaps top to h1, h1 to bottom, which could move the members' "
            "centroids apart",
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for flag in ("host", "draw", "descriptors", "script", "parameters"):
        parser.add_argument(f"--{flag}", required=True)
    parsed, rest = parser.parse_known_args(sys.argv[1:])
    _Files.host = _runfile(parsed.host)
    _Files.draw = _runfile(parsed.draw)
    _Files.descriptors = _runfile(parsed.descriptors)
    _Files.script = _runfile(parsed.script)
    _Files.parameters = _runfile(parsed.parameters)
    unittest.main(argv=[sys.argv[0], *rest])
