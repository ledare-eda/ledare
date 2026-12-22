# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural layouts with subcells drawn in the test's process, as a tool
draws them (ledare/layout/drawers/script_drawer.py, `ScriptLayout`,
`drawn_by_program`), on both PDKs, at the block `drawn`'s schematic and
parameters: the host's plan, each subcell's run and drawing, the deepest
first, then the block's own layout, placing its level 1's cells, each
drawing the drawing program's.

- drawn_cut.stk.star draws the pair of drawn.stk.star apart, as the subcell
  `pair`, which its own layout places mirrored and whose pins it passes
  through: its cell draws, its pins the block's ports, the pair's pins
  standing at their mirror places, M1's gate right of M2's, where the
  block's own script stands it left;
- drawn_nested.stk.star places `pair` one level deeper, in the subcell
  `outer`, which the block places in its turn, its own layout stating the
  same metal over the pair's gates, which a subcell draws: at a
  `subcell_depth` of 2, at a schematic like drawn's whose matched group asks
  for the same metal too (`matched`), it draws the cell's pins where
  drawn_cut's stand and records the same metal, and at 1 the plan refuses
  it, naming the depth that the block needs;
- split_group.stk.star draws a matched group split across two subcells,
  M1 in `upper` and M2 in `lower`, on both PDKs: each one's statement of its
  part at "none" keeps its columns off its member's gate, where without it a
  column stands over it, and the cell records it; at "equal" the subcell's
  run refuses it; and where the block's own layout doesn't state the group
  whole, its `finish` refuses each, of `upper` one level deep and two;
- cut_across.stk.star, at its block's schematic on gf180mcuD, states the
  parameters' single cuts of each via in the drawing that draws it, a
  subcell's by its path, refuses an unknown via in the drawing that its
  entry names, and refuses an entry whose path names no subcell that it
  draws as stale.

    subcells_test --host=<rlocation> --descriptors=<rlocation>
        --script=<rlocation> ... --parameters=<pdk>=<rlocation> ...
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout import subcells, techniques
from ledare.layout.cell import PartialSameMetalStatement
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.procedural import script_layout
from ledare.layout.statements import SameMetal, mosfets
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Generator
from ledare.tests.script_layout_test.drawn_pb2 import DrawnParameters

cut_across = block_lib.load("//ledare/tests/script_layout_test:cut_across").generator
drawn = block_lib.load("//ledare/tests/script_layout_test:drawn").generator

_BLOCK = "//ledare/tests/script_layout_test:drawn"

_PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments."""

    host: Path
    draw: Path
    descriptors: Path
    scripts: dict[str, Path]
    parameters: dict[str, Path]


@schematic_script(parameters=DrawnParameters)
def matched(p: DrawnParameters, pdk: Pdk) -> str:
    """drawn's pair, its matched group asking for the same metal over its
    gates too, which a statement of the same metal serves."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")])
    unit = dict(w = p().w, l = {least}, fingers = p().fingers)
    nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), **unit)
    nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), **unit)
    intents([
        symmetric(part("M1"), part("M2")),
        minimal_match([part("M1"), part("M2")]),
        equal_metal_coverage([part("M1"), part("M2")]),
    ])
    """


@schematic_script(parameters=DrawnParameters)
def split(p: DrawnParameters, pdk: Pdk) -> str:
    """M1 and M2, each of its own gate and drain, a matched group that asks
    for the same metal and is no pair, which split_group.stk.star splits
    across two subcells."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("ga"), inp("gb"), inout("a"), inout("b"), ground("vss")])
    unit = dict(w = p().w, l = {least}, fingers = p().fingers)
    nmos("M1", "core", d = net("a"), g = net("ga"), s = net("vss"), b = net("vss"), **unit)
    nmos("M2", "core", d = net("b"), g = net("gb"), s = net("vss"), b = net("vss"), **unit)
    intents([
        minimal_match([part("M1"), part("M2")]),
        equal_metal_coverage([part("M1"), part("M2")]),
    ])
    """


def _layout(
    name: str,
    subcell_depth: int = 1,
    schematic: Generator[DrawnParameters] = drawn,
    script: Path | None = None,
) -> script_drawer.ScriptLayout:
    """The script `name`.stk.star, or `script` where given, as the
    procedural layout of `schematic`'s block, at the block's
    `subcell_depth`."""
    return script_drawer.ScriptLayout(
        schematic,
        diagram.Diagram(
            script or _Files.scripts[name],
            _Files.descriptors,
            _PDKS,
            _BLOCK,
            script=True,
        ),
        _Files.host,
        subcell_depth,
        draw_program=_Files.draw,
    )


def _parameters(pdk: str) -> DrawnParameters:
    """The block's built parameters on `pdk`."""
    return DrawnParameters.FromString(_Files.parameters[pdk].read_bytes())


# A pin as the test compares it: its net, its layer and its rectangle.
type _Pin = tuple[str, str, int, int, int, int]


def _pins(layout: diagram_drawer.DrawnLayout) -> list[_Pin]:
    """The cell's pins, sorted."""
    return sorted(
        (p.net, p.layer, p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1)
        for p in layout.cell.pins
    )


def _x(layout: diagram_drawer.DrawnLayout, net: str) -> int:
    """The centre across of the cell's leftmost pin of `net`."""
    return min(p.rect.cx for p in layout.cell.pins if p.net == net)


class SubcellsTest(unittest.TestCase):
    def test_a_subcell_is_drawn_apart_and_placed_mirrored(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                leaf = _layout("drawn").draw(_parameters(name), pdk)
                cut = _layout("drawn_cut").draw(_parameters(name), pdk)
                self.assertEqual(
                    sorted({p.net for p in cut.cell.pins}),
                    ["inn", "inp", "outn", "outp", "vss"],
                )
                # The block's own script stands M1's gate left of M2's; the
                # mirrored subcell stands it right.
                self.assertLess(_x(leaf, "inp"), _x(leaf, "inn"))
                self.assertGreater(_x(cut, "inp"), _x(cut, "inn"))

    def test_a_subcell_two_levels_deep_is_drawn_where_one_level_deep_stands(
        self,
    ) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                cut = _layout("drawn_cut").draw(_parameters(name), pdk)
                nested = _layout("drawn_nested", 2, matched).drawn(
                    _parameters(name), pdk
                )
                self.assertEqual(_pins(nested), _pins(cut))
                # The block's own layout's same metal of the pair that its
                # subcell draws, in its `Expanded`, which the drawing stated
                # and `finish` held on the cell.
                self.assertEqual(
                    [list(s.members) for s in nested.expanded.graph.same_metals],
                    [["M1", "M2"]],
                )

    def test_a_subcell_deeper_than_the_blocks_depth_is_refused(self) -> None:
        with self.assertRaises(script_layout.ScriptError) as raised:
            _layout("drawn_nested").draw(
                _parameters("gf180mcuD"), pdk_testing.load("gf180mcuD")
            )
        self.assertIn(
            "the subcell `pair` is placed by the subcell `outer`, at level 2 of the "
            "block's subcells, but the block's `subcell_depth` is 1",
            str(raised.exception),
        )
        self.assertIn("needs `subcell_depth = 2` on the block", str(raised.exception))


def _split(part: str, whole: bool, depth: int) -> script_drawer.ScriptLayout:
    """split_group.stk.star with its constants rewritten: `unit`'s part at
    `part` ("" for none), the block's group whole where `whole`, `unit` at
    level `depth`, at that `subcell_depth`, as `split`'s layout."""
    text = _Files.scripts["split_group"].read_text()
    for name, value in (
        ("PART", f'"{part}"'),
        ("WHOLE", str(whole)),
        ("DEPTH", str(depth)),
    ):
        text = re.sub(rf"^{name} = .*$", f"{name} = {value}", text, count=1, flags=re.M)
    script = Path(tempfile.mkdtemp()) / "split_group.stk.star"
    script.write_text(text)
    return _layout("split_group", depth, split, script)


def _gates(layout: diagram_drawer.DrawnLayout, member: str) -> list[Rect]:
    """`member`'s gates in the cell that the drawing program drew,
    recognised in the drawing that drew them, by the schematic's MOSFETs, as
    `finish` recognises them."""
    found = techniques.drawn_gates(
        subcells.drawings(layout.cell),
        SameMetal((member,), "none"),
        mosfets(layout.schematic.module),
    )
    return found[member]


def _columns(layout: diagram_drawer.DrawnLayout) -> list[Rect]:
    """What the subcells draw of vss on m4: their columns across their rows,
    and the columns' vias' pads on their rails."""
    return [
        s.rect
        for s in layout.cell.shapes
        if s.layer == "m4" and s.net == "vss" and s.scope
    ]


def _crossed(layout: diagram_drawer.DrawnLayout) -> bool:
    """Whether a column of vss on m4 stands over M1's or M2's gates."""
    gates = _gates(layout, "M1") + _gates(layout, "M2")
    return any(c.overlaps(g) for c in _columns(layout) for g in gates)


class SplitGroupTest(unittest.TestCase):
    def test_each_subcells_part_keeps_its_columns_off_its_members_gate(self) -> None:
        for name in _PDKS:
            for depth in (1, 2):
                with self.subTest(pdk=name, depth=depth):
                    layout = _split("none", True, depth).drawn(
                        _parameters(name), pdk_testing.load(name)
                    )
                    self.assertTrue(_columns(layout))
                    self.assertTrue(_gates(layout, "M1") and _gates(layout, "M2"))
                    self.assertFalse(_crossed(layout))
                    upper = "upper" if depth == 1 else "outer/upper"
                    self.assertEqual(
                        sorted(layout.cell.partial_same_metal, key=str),
                        sorted(
                            [
                                PartialSameMetalStatement(
                                    ("M1",), upper, (("M1", "M2"),)
                                ),
                                PartialSameMetalStatement(
                                    ("M2",), "lower", (("M1", "M2"),)
                                ),
                            ],
                            key=str,
                        ),
                    )

    def test_unstated_a_column_stands_over_a_gate(self) -> None:
        # What the statements hold: without them, the solve stands the
        # second column of a subcell over its member's gate on gf180mcuD.
        layout = _split("", False, 1).drawn(
            _parameters("gf180mcuD"), pdk_testing.load("gf180mcuD")
        )
        self.assertTrue(_crossed(layout))

    def test_a_subcells_part_at_equal_is_refused(self) -> None:
        with self.assertRaises(script_layout.ScriptError) as raised:
            _split("equal", True, 1).draw(
                _parameters("gf180mcuD"), pdk_testing.load("gf180mcuD")
            )
        # Refused at the statement, in the run of the subcell drawn first.
        self.assertIn(
            'same_metal("M2", coverage="equal"): names part of the matched group '
            'M1+M2, which a subcell states at coverage "none" alone',
            str(raised.exception),
        )

    def test_a_block_that_doesnt_state_the_group_whole_is_refused(self) -> None:
        for depth, path in ((1, "upper"), (2, "outer/upper")):
            with self.subTest(depth=depth):
                with self.assertRaises(LayoutError) as raised:
                    _split("none", False, depth).draw(
                        _parameters("gf180mcuD"), pdk_testing.load("gf180mcuD")
                    )
                for subcell in (path, "lower"):
                    self.assertIn(
                        f'same_metal("{"M1" if subcell == path else "M2"}", '
                        f'coverage="none"), of the subcell `{subcell}`: it names part '
                        "of the matched group M1+M2, which the block's own layout "
                        'doesn\'t state at coverage "none"',
                        str(raised.exception),
                    )


def _across(pdk: pdk_lib.Pdk, *at: str) -> DrawnParameters:
    """cut_across's parameters on `pdk`, as its BUILD states them, with
    the single cuts of vss at the vias `at`."""
    l_nm = pdk.device_class("core").min_length_nm
    parameters = text_format.Parse(
        f"w {{ um: 1.76 }} l {{ nm: {l_nm} }} fingers: 2", DrawnParameters()
    )
    parameters.single_cuts.add(nets=["vss"], at=list(at), why="a regression")
    return parameters


class SingleCutsTest(unittest.TestCase):
    """The parameters' single cuts of a script with subcells, each via of
    `at` stated in the drawing that draws it alone, a subcell's by its path
    and the block's by its name (procedural_layouts.md, "Subcells"), drawn
    from cut_across.stk.star, whose block lands on its subcells' ground
    columns by `vss_above`, and whose subcell `upper` lands its tap's rail
    on its ground column by `vss_landing`."""

    def _drawn(self, *at: str) -> diagram_drawer.DrawnLayout:
        pdk = pdk_testing.load("gf180mcuD")
        return _layout("cut_across", schematic=cut_across).drawn(_across(pdk, *at), pdk)

    @staticmethod
    def _stated(layout: diagram_drawer.DrawnLayout) -> dict[str, list[tuple[str, ...]]]:
        """The vias that each drawing's statements name, by its scope, ""
        for the block's own."""
        found = {"": [s.at for s in layout.cell.single_cuts]}
        for scope in layout.cell.subcells:
            found[scope.path] = [s.at for s in scope.single_cuts]
        return found

    def test_a_blocks_via_is_stated_in_the_blocks_drawing_alone(self) -> None:
        stated = self._stated(self._drawn("vss_above", "right.vss_above"))
        self.assertEqual(
            stated,
            {"": [("right.vss_above", "vss_above")], "upper": [], "lower": []},
        )

    def test_a_subcells_via_is_stated_in_its_drawing_alone_by_its_path(
        self,
    ) -> None:
        # Both subcells' landings, of one name in each, which each subcell's
        # drawing states of its own alone; both, so that their ground
        # columns stand alike, where the block joins them straight down.
        stated = self._stated(
            self._drawn(
                "upper/vss_landing",
                "upper/right.vss_landing",
                "lower/vss_landing",
                "lower/right.vss_landing",
                "vss_above",
                "right.vss_above",
            )
        )
        landings = [("right.vss_landing", "vss_landing")]
        self.assertEqual(
            stated,
            {
                "": [("right.vss_above", "vss_above")],
                "upper": landings,
                "lower": landings,
            },
        )

    def test_an_unknown_via_is_refused_by_the_drawing_that_its_entry_names(
        self,
    ) -> None:
        # Each drawing told by the rows that it describes: `upper`'s pair, or
        # the block's own rows of cells.
        for at, drawing in (
            ("upper/nonesuch", 'row("M1 | M2"'),
            ("nonesuch", "instances('upper'"),
        ):
            with self.subTest(at=at):
                with self.assertRaises(LayoutError) as raised:
                    self._drawn(at)
                # The statement as the drawing that refuses it states it,
                # its via by its name there.
                via = at.removeprefix("upper/")
                said = str(raised.exception)
                self.assertIn(f'at="{via}"', said)
                self.assertIn(f"{via} is no routing object of the layout", said)
                self.assertIn(drawing, said)

    def test_an_entry_whose_path_names_no_subcell_is_refused_as_stale(
        self,
    ) -> None:
        """A via named by the path of a subcell that the variant doesn't
        draw, as a variant whose parameters change its call tree may leave
        out, is a stale parameter, which the host refuses before anything
        draws, rather than a via of another drawing's."""
        with self.assertRaises(script_layout.ScriptError) as raised:
            self._drawn("outer/vss_landing")
        said = str(raised.exception)
        self.assertIn("the via `outer/vss_landing`, of the subcell `outer`", said)
        self.assertIn("its subcells' paths being lower, upper: a stale entry", said)


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--host", "--draw", "--descriptors"):
        parser.add_argument(flag, required=True)
    parser.add_argument("--script", action="append", default=[])
    parser.add_argument("--parameters", action="append", default=[])
    args, rest = parser.parse_known_args()
    _Files.host = _runfile(args.host)
    _Files.draw = _runfile(args.draw)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.scripts = {
        Path(f).name.removesuffix(".stk.star"): _runfile(f) for f in args.script
    }
    _Files.parameters = {
        pdk: _runfile(path)
        for pdk, _, path in (given.partition("=") for given in args.parameters)
    }
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
