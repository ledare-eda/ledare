# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The frame fill fixture's diagrams that the drawing refuses, as it writes
a layout of several frames' strips, drawn in the test's process as a tool
draws a diagram (diagram_drawer.py, `DiagramLayout`), of their schematics'
fixtures' blocks, on both PDKs:

- no_source.stk: a frame whose `mirror_y` pairs no node, makes no rail its
  own image and holds no rows of a capacitor, so that nothing establishes
  its axis height: refused, saying what to draw;
- sources_disagree.stk: a frame whose `mirror_y` pairs its rows' gates and
  their sources' pins on a tie that is its own image, its rows of two
  heights, so that its correspondence's centre would stand off the tie's:
  Stick's expansion refuses the unequal image rows (`check_image_heights`)
  first, before lowering and before the drawing would compare the two
  heights (as expansion or lowering refuses any frame whose sources would
  disagree while its statement pairs nodes; the drawing's own refusal of
  disagreeing sources is held by ledare/layout/draw/strips_tests.rs).

    refusals_test --no-source=<rlocation> --disagree=<rlocation>
        --loads-descriptors=<rlocation> --heights-descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Generator
from ledare.tests.frame_fill_test.frame_fill_pb2 import FrameFillParameters

_PDKS = ("gf180mcuD", "sky130A")
_LOADS = "//ledare/tests/frame_fill_test:rail_axis"
_HEIGHTS = "//ledare/tests/frame_fill_test:heights"
_CAPS = "//ledare/tests/frame_fill_test:capacitors_beside"
_CELLS = "//ledare/tests/frame_fill_test:cells_axis"
_COMP = "//ledare/tests/frame_fill_test:different_net_rails"
_SUBCELL_MOS = "//ledare/tests/frame_fill_test:subcell_mirror_y_mos"
_SUBCELL_CAPS = "//ledare/tests/frame_fill_test:subcell_mirror_y_caps_script"


class _Files:
    """The test's files, from its arguments."""

    no_source: Path
    disagree: Path
    parity: Path
    pair_only: Path
    unsettled_subcell: Path
    unchecked_mos: Path
    borrowed_axis: Path
    borrowed_vertical_axis: Path
    nested_caps_no_axis: Path
    off_axis_caps: Path
    different_diffusion: Path
    different_mos_geometry: Path
    half_turn_caps: Path
    loads_descriptors: Path
    heights_descriptors: Path
    caps_descriptors: Path
    cells_descriptors: Path
    comp_descriptors: Path
    subcell_mos_descriptors: Path
    subcell_caps_descriptors: Path
    script_host: Path
    draw: Path
    programs: diagram.Programs


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@schematic_script(parameters=FrameFillParameters)
def different_diffusion_schematic(p: FrameFillParameters, pdk: Pdk) -> str:
    """M1+M2, L1+L2, R1+R2 symmetric pairs plus bias M5 for the diffusion-sharing refusal."""
    return """
    ports([
        inp("inp"),
        inp("inn"),
        out("outn"),
        out("outp"),
        inp("bias"),
        ground("vss"),
    ])
    nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("M5", "core", d = net("bias"), g = net("bias"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("L1", "core", d = net("vss"), g = net("inp"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("R1", "core", d = net("vss"), g = net("inp"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("L2", "core", d = net("vss"), g = net("inn"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("R2", "core", d = net("vss"), g = net("inn"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    intents([symmetric(part("M1"), part("M2")), symmetric(part("L1"), part("L2")), symmetric(part("R1"), part("R2")), parasitic_symmetry()])
    """


@schematic_script(parameters=FrameFillParameters)
def different_mos_geometry_schematic(p: FrameFillParameters, pdk: Pdk) -> str:
    """Symmetric M1+M2 paired alongside unpaired L1 (2f) and L2 (4f) sharing `.` marks."""
    return """
    ports([
        inp("inp"),
        inp("inn"),
        out("outn"),
        out("outp"),
        inp("bias"),
        ground("vss"),
    ])
    nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("M5", "core", d = net("bias"), g = net("bias"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
    nmos("L1", "core", d = net("vss"), g = net("vss"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 2)
    nmos("L2", "core", d = net("vss"), g = net("vss"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 4)
    intents([symmetric(part("M1"), part("M2")), parasitic_symmetry()])
    """


def _diagram(
    path: Path,
    block: str,
    descriptors: Path,
    *,
    generator: Generator[FrameFillParameters] | None = None,
) -> diagram_drawer.DiagramLayout:
    """The layout of the diagram at `path`, of `block`'s schematic."""
    return diagram_drawer.DiagramLayout(
        block_lib.load(block).generator if generator is None else generator,
        diagram.Diagram(path, descriptors, _PDKS, block),
        _Files.programs,
    )


def _refusal(
    path: Path,
    block: str,
    descriptors: Path,
    pdk: str,
    *,
    generator: Generator[FrameFillParameters] | None = None,
) -> str:
    """The words with which the diagram at `path`, of `block`'s schematic,
    is refused on `pdk`."""
    layout = _diagram(path, block, descriptors, generator=generator)
    try:
        layout.draw(FrameFillParameters(), pdk_testing.load(pdk))
    except LayoutError as error:
        return " ".join(str(error).split())
    raise AssertionError(f"{path.name} draws on {pdk}")


def _script_refusal(
    path: Path,
    block: str,
    descriptors: Path,
    pdk: str,
    *,
    depth: int = 1,
    expected: type[Exception] = script_layout.ScriptError,
) -> str:
    """The words with which the script at `path`, of `block`'s schematic, is
    refused on `pdk` with exception class `expected`."""
    layout = script_drawer.ScriptLayout(
        block_lib.load(block).generator,
        diagram.Diagram(path, descriptors, _PDKS, block, script=True),
        _Files.script_host,
        depth,
        draw_program=_Files.draw,
    )
    try:
        layout.draw(FrameFillParameters(), pdk_testing.load(pdk))
    except expected as error:
        if expected is LayoutError and isinstance(error, script_layout.ScriptError):
            raise AssertionError(
                f"{path.name} failed at host (ScriptError) instead of draw "
                f"(LayoutError) on {pdk}: {error}"
            ) from error
        return " ".join(str(error).split())
    raise AssertionError(f"{path.name} did not raise {expected.__name__} on {pdk}")


class RefusalsTest(unittest.TestCase):
    def test_a_frame_whose_mirror_y_has_no_source_is_refused(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.no_source, _LOADS, _Files.loads_descriptors, pdk
                )
                self.assertIn(
                    "tap.mirror_y() asks for the frame `tap`'s fill mirrored top "
                    "to bottom, but nothing establishes the height about which: it "
                    "pairs no node, makes no rail its own image, and makes no two "
                    "passive rows each other's images; pair something under it, or "
                    "draw a rail or a pair of capacitor or resistor rows on its axis",
                    words,
                )

    def test_sources_that_would_disagree_are_refused_by_expansion_first(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.disagree, _HEIGHTS, _Files.heights_descriptors, pdk
                )
                self.assertIn(
                    "Stick's expansion refuses its diagram on the rows placed",
                    words,
                )
                self.assertIn(
                    "this mirror_y holds image gaps between its bands equal, "
                    "so `upper_a`/`lower_a` and `tie_a` can't share a mirror "
                    "height while its image rows differ in height:",
                    words,
                )
                self.assertRegex(
                    words,
                    r"`upper_a` \(\d+ nm\) and `lower_a` \(\d+ nm\)",
                )
                self.assertIn(
                    'mirror_y(nets = {net("inp1"): net("inp2"), net("outn1"): net("outn2")})',
                    words,
                )

    def test_a_subcells_pinned_gap_that_puts_its_axis_off_the_grid_is_named(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(_Files.parity, _CELLS, _Files.cells_descriptors, pdk)
                self.assertRegex(
                    words,
                    r"the axis of subcell `odd_quad` in row 'stage' of frame 'left' "
                    r"\(y = \d+\.5 nm in it\) and the middle of rail 'ground_c' of frame "
                    r"'bias' \(y = \d+ nm in it\) can't stand level: every shape stands on "
                    r"the 5 nm grid, and the axis of subcell `odd_quad` in row 'stage' "
                    r"stands half a grid step off it, since it halves the gap that "
                    r"`exact_gap\(upper, lower, 3005\)` pins in its layout: make that "
                    r"gap 3010 nm or, where the rules allow it, 3000 nm$",
                )

    def test_a_free_gap_stands_a_subcells_axis_on_the_grid(self) -> None:
        """The diagram that a pinned gap of 3005 nm refuses draws where the
        gap is at least that, a grid step wider: as one of at least 3010 nm."""
        pinned = "exact_gap(upper, lower, 3005)"
        text = _Files.parity.read_text()
        self.assertEqual(text.count(pinned), 1)
        with tempfile.TemporaryDirectory() as directory:
            for pdk in _PDKS:
                with self.subTest(pdk=pdk):
                    drawn = []
                    for nm in (3005, 3010):
                        path = Path(directory, f"free_{nm}.stk")
                        path.write_text(
                            text.replace(pinned, f"least_gap(upper, lower, {nm})")
                        )
                        layout = _diagram(path, _CELLS, _Files.cells_descriptors)
                        cell = layout(FrameFillParameters(), pdk_testing.load(pdk))
                        drawn.append(cell.library(pdk).SerializeToString())
                    self.assertEqual(drawn[0], drawn[1])

    def test_align_lines_refuses_passive_row_pair_only_frame(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(_Files.pair_only, _CAPS, _Files.caps_descriptors, pdk)
                self.assertIn("only by a pair of passive rows", words)
                self.assertIn("subcell", words)

    def test_align_lines_refuses_subcell_without_recorded_axis(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.unsettled_subcell,
                    _CELLS,
                    _Files.cells_descriptors,
                    pdk,
                )
                self.assertIn(
                    "whose own layout has no whole-frame `mirror_y` (without "
                    "`within`) on one frame, so its drawing records no axis height",
                    words,
                )

    def test_script_subcell_gets_no_mos_pair_credit_from_mirrored_fill_alone(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _script_refusal(
                    _Files.unchecked_mos,
                    _SUBCELL_MOS,
                    _Files.subcell_mos_descriptors,
                    pdk,
                )
                self.assertIn(
                    'the subcell `core` draws the pair "M1" and "M2", but has no axis',
                    words,
                )

    def test_script_wrapper_borrows_no_mirrored_fill_from_callee(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _script_refusal(
                    _Files.borrowed_axis,
                    _SUBCELL_MOS,
                    _Files.subcell_mos_descriptors,
                    pdk,
                    depth=2,
                )
                self.assertIn(
                    'the subcell `core` draws the pair "M1" and "M2", but has no axis',
                    words,
                )

    def test_script_wrapper_cannot_borrow_vertical_axis_for_unmirrored_pair(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _script_refusal(
                    _Files.borrowed_vertical_axis,
                    _SUBCELL_MOS,
                    _Files.subcell_mos_descriptors,
                    pdk,
                    depth=2,
                )
                self.assertIn(
                    'the subcell `core` draws the pair "M1" and "M2", '
                    "but its vertical axis (`|`) does not mirror them as images",
                    words,
                )

    def test_wrapper_without_own_mirrored_fill_is_refused_as_axis_at_host(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _script_refusal(
                    _Files.nested_caps_no_axis,
                    _SUBCELL_CAPS,
                    _Files.subcell_caps_descriptors,
                    pdk,
                    depth=2,
                    expected=script_layout.ScriptError,
                )
                self.assertIn(
                    "the frame `left`'s `axis` names `stage`, whose subcell "
                    "`wrapper` declares no top-to-bottom axis of its own",
                    words,
                )

    def test_script_axis_disagreeing_with_passive_images_is_refused_before_height(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _script_refusal(
                    _Files.off_axis_caps,
                    _SUBCELL_CAPS,
                    _Files.subcell_caps_descriptors,
                    pdk,
                    expected=LayoutError,
                )
                self.assertIn(
                    "`mirrored_fill` asks for the subcell `caps`'s fill mirrored "
                    "top to bottom, but what establishes its axis gives 2 heights",
                    words,
                )
                self.assertIn(
                    "the correspondence off_axis's centre, between the pins "
                    "c1.C1.b and c1.C1.b at y = ",
                    words,
                )
                self.assertIn(
                    "the midpoint of the rows c1 and c2, each other's images at y = ",
                    words,
                )
                heights = re.findall(r"at y = (-?\d+(?:\.\d+)?) nm", words)
                self.assertEqual(len(heights), 2, words)
                self.assertNotEqual(heights[0], heights[1], words)
                if pdk == "sky130A":
                    self.assertIn("y = 8980 nm", words)
                    self.assertIn("y = 5740 nm", words)

    def test_stick_mirror_y_subcell_refuses_different_diffusion_sharing(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.different_diffusion,
                    _SUBCELL_MOS,
                    _Files.subcell_mos_descriptors,
                    pdk,
                    generator=different_diffusion_schematic,
                )
                self.assertIn(
                    "each other's images under a symmetry statement of their frame, "
                    "but not as drawn on",
                    words,
                )
                self.assertIn("turned top to bottom aren't", words)

    def test_stick_mirror_y_subcell_refuses_different_placed_mos_geometry(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.different_mos_geometry,
                    _SUBCELL_MOS,
                    _Files.subcell_mos_descriptors,
                    pdk,
                    generator=different_mos_geometry_schematic,
                )
                self.assertIn(
                    "each other's images under a symmetry statement of their frame, "
                    "but not as drawn on",
                    words,
                )
                self.assertIn("turned top to bottom aren't", words)

    def test_script_subcell_refuses_half_turn_images_under_mirrored_fill(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _script_refusal(
                    _Files.half_turn_caps,
                    _SUBCELL_CAPS,
                    _Files.subcell_caps_descriptors,
                    pdk,
                    expected=script_layout.ScriptError,
                )
                self.assertIn(
                    "`images` makes `c1` and `c2` each other's images under "
                    "`half_turn` in a subcell",
                    words,
                )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--no-source", required=True)
    p.add_argument("--disagree", required=True)
    p.add_argument("--parity", required=True)
    p.add_argument("--pair-only", required=True)
    p.add_argument("--unsettled-subcell", required=True)
    p.add_argument("--unchecked-mos", required=True)
    p.add_argument("--borrowed-axis", required=True)
    p.add_argument("--borrowed-vertical-axis", required=True)
    p.add_argument("--nested-caps-no-axis", required=True)
    p.add_argument("--off-axis-caps", required=True)
    p.add_argument("--different-diffusion", required=True)
    p.add_argument("--different-mos-geometry", required=True)
    p.add_argument("--half-turn-caps", required=True)
    p.add_argument("--loads-descriptors", required=True)
    p.add_argument("--heights-descriptors", required=True)
    p.add_argument("--caps-descriptors", required=True)
    p.add_argument("--cells-descriptors", required=True)
    p.add_argument("--comp-descriptors", required=True)
    p.add_argument("--subcell-mos-descriptors", required=True)
    p.add_argument("--subcell-caps-descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--script-host", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.no_source = _runfile(args.no_source)
    _Files.disagree = _runfile(args.disagree)
    _Files.parity = _runfile(args.parity)
    _Files.pair_only = _runfile(args.pair_only)
    _Files.unsettled_subcell = _runfile(args.unsettled_subcell)
    _Files.unchecked_mos = _runfile(args.unchecked_mos)
    _Files.borrowed_axis = _runfile(args.borrowed_axis)
    _Files.borrowed_vertical_axis = _runfile(args.borrowed_vertical_axis)
    _Files.nested_caps_no_axis = _runfile(args.nested_caps_no_axis)
    _Files.off_axis_caps = _runfile(args.off_axis_caps)
    _Files.different_diffusion = _runfile(args.different_diffusion)
    _Files.different_mos_geometry = _runfile(args.different_mos_geometry)
    _Files.half_turn_caps = _runfile(args.half_turn_caps)
    _Files.loads_descriptors = _runfile(args.loads_descriptors)
    _Files.heights_descriptors = _runfile(args.heights_descriptors)
    _Files.caps_descriptors = _runfile(args.caps_descriptors)
    _Files.cells_descriptors = _runfile(args.cells_descriptors)
    _Files.comp_descriptors = _runfile(args.comp_descriptors)
    _Files.subcell_mos_descriptors = _runfile(args.subcell_mos_descriptors)
    _Files.subcell_caps_descriptors = _runfile(args.subcell_caps_descriptors)
    _Files.script_host = _runfile(args.script_host)
    _Files.draw = _runfile(args.draw)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _Files.draw,
    )
    ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
