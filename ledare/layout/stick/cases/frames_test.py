# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the lowering does with the frames' cases on Stick (frames_*.stk), as
the pictures' frames_test's LowerTest and FreeGapsTest hold its pictures of
frames side by side (stick_blocks.md, 7e5): each row kept within its frame
as the frames are placed again, aligned, as far apart as the lowering
derives or the rules ask; a run between two frames' rails holding them at
one height; the room that a failed lowering needs between the frames; a
frame's rows kept clear and checked on their own; the frames abutting
their neighbours; gaps held equal only within a frame; named rows held as
the bottom rows are; pinned gaps between frames held, off the grid too; the
error naming only the pinned gaps that need room; and the room said by the
diagram's statement that pins a gap too narrow, at its line, and a gap
below 0 between frames refused at its statement (stick_blocks.md, 6d).
Drawn by the drawing program (`Fixture.drawn`, `Fixture.edited`, `TestEdits`),
with initial placements read from `place_rows`. The room checks, per-frame
`clear` statement checks (and recorded-statement check), and direct
`place_again_of` checks moved to
`ledare/layout/draw/lowering_cases/stick_frames_rooms_tests.rs`.

Usage: frames_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.drawers import diagram_drawer
from ledare.layout.drawers.diagram_edits import TestEdits
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.rows import placed_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements import Alike
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.diagram import DiagramError
from ledare.layout.stick.expansion import expansion_pb2
from ledare.runfiles import own_path
from third_party.python import sharded_unittest

_PDKS = ("gf180mcuD", "sky130A")
_PLACE_ROWS = own_path("ledare/layout/rows/place_rows")

Change = Callable[[expansion_pb2.Expanded], None]
Placing = Callable[[Declarations], None]

# The cases whose gaps between the frames the lowering derives: every gap
# `auto`, or, of BOTTOM's frames, at least as stated.
_FREE = ("top gaps=auto", "bottom gaps=at_least_2500_1000", "wide gaps=auto")

# The gaps that the lowering derives between each case's frames, left to
# right, and between each frame's rows, frame by frame, on each PDK, in its
# one solve with the frames' places (decisions/routing.md, "Frames side by
# side are placed in the one solve, ...").
DERIVED = {
    ("top gaps=auto", "gf180mcuD"): (
        (2260, 1610),
        (1115, 2735, 725, 965, 4170, 725, 835),
    ),
    ("top gaps=auto", "sky130A"): (
        (1620, 1515),
        (600, 6450, 405, 405, 7485, 405, 840),
    ),
    ("bottom gaps=at_least_2500_1000", "gf180mcuD"): (
        (2500, 1610),
        (630, 1590, 1970, 630, 2315, 965, 420),
    ),
    ("bottom gaps=at_least_2500_1000", "sky130A"): (
        (2500, 2130),
        (405, 1775, 405, 405, 370, 845, 840),
    ),
    ("wide gaps=auto", "gf180mcuD"): (
        (2260, 650),
        (1115, 3735, 725, 965, 5170, 725, 835),
    ),
    ("wide gaps=auto", "sky130A"): (
        (1620, 960),
        (600, 7450, 405, 405, 8485, 405, 840),
    ),
    ("level gaps=auto", "gf180mcuD"): (
        (2260, 1610),
        (965, 1520, 4250, 965, 2805, 965, 835),
    ),
    ("level gaps=auto", "sky130A"): (
        (1620, 1515),
        (600, 1930, 3255, 405, 2965, 415, 840),
    ),
}

# The gaps between TOP's and BOTTOM's frames and rows at composition.md's
# step 5's pinned gaps between the frames, 2000 and 2500 nm: the rules set
# the first on gf180mcuD, 2260 nm; the rows' are as the lowering derives
# them there.
PINNED = {
    ("top gaps=2000_2500", "gf180mcuD"): (
        (2260, 2500),
        (1115, 2735, 725, 965, 4170, 725, 835),
    ),
    ("top gaps=2000_2500", "sky130A"): (
        (2000, 2500),
        (600, 6450, 405, 405, 7485, 405, 840),
    ),
    ("bottom gaps=2000_2500", "gf180mcuD"): (
        (2260, 2500),
        (1135, 7670, 965, 630, 4670, 965, 420),
    ),
    ("bottom gaps=2000_2500", "sky130A"): (
        (2000, 2500),
        (405, 1575, 405, 405, 370, 645, 840),
    ),
}


# Exact located refusal raised when WIDE's second frame gap is pinned at 0
# (whether the first gap is pinned at 2260 or left auto) on gf180mcuD.
_WIDE_PINNED_REFUSAL = (
    "contradictory geometry constraints: these 4 can't all hold, as they add "
    "up to 0 >= 1.85 um:\n"
    "  frame compensation as stated from frame second, or as the rules "
    "between their shapes ask: $frame.second >= $frame.compensation - 9.74 um\n"
    "  left_of(source, out_pin): row.source (frames_top.stk:38:17) left of "
    "out_pin/t_out_source-cc (frames_top.stk:33:17): "
    "o_src.x >= $frame.second + 1.985 um\n"
    "  out_pin/t_out_source-cc (frames_top.stk:33:17): up alignment: "
    "o_cc.x = o_src.x\n"
    "  o_cc (frames_top.stk:68:22) left of row.rz (frames_top.stk:53:17): "
    "o_cc (frames_top.stk:68:22) left of row.rz (frames_top.stk:53:17): "
    "$frame.compensation >= o_cc.x + 9.605 um\n"
    "Where the diagram writes them:\n"
    "frames_top.stk:38:17: row.source: the bound of `source`, as the rows "
    "place it\n"
    '                source := row("MP2", sd = "up"),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top.stk:33:17: out_pin/t_out_source-cc: a piece of `out_pin`\n"
    '                out_pin := column("out", pin = True),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top.stk:68:22: o_cc: the via where `out_pin` joins the strap "
    "strap.out.o_cc-cc\n"
    '        strap("out", o_cc := via(out_pin), contacts(cc, "out"), '
    "layer = metal),\n"
    "                     ^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top.stk:53:17: row.rz: the bound of `rz`, as the rows place it\n"
    "                rz := resistors(\n"
    "                ^^^^^^^^^^^^^^^^\n"
    "More room between the rows and the frames would let them all hold, at "
    "the least power to load 415 nm (placed 160), load to input 530 nm "
    "(placed 240), input to ground 370 nm (placed 160), power2 to source "
    "370 nm (placed 160), source to driver 1600 nm (placed 240), driver to "
    "ground2 370 nm (placed 160), cc to rz 760 nm (placed 420) and frames "
    "second to compensation 1850 nm (placed 0, pinned): frames' "
    "gaps=[2260, 1850] nm, left to right, and the frames' own, top to bottom: "
    "first's gaps=[415, 530, 370]; second's gaps=[370, 1600, 370]; "
    "compensation's gaps=[760] nm."
)

# Exact located refusal raised when WIDE is pinned one grid step nearer than
# the room's minimum between second and compensation on gf180mcuD.
_WIDE_NEARER_REFUSAL = (
    "contradictory geometry constraints: these 4 can't all hold, as they add "
    "up to 0 >= 0.005 um:\n"
    "  left_of(source, out_pin): row.source (frames_top.stk:38:17) left of "
    "out_pin/t_out_source-cc (frames_top.stk:33:17): "
    "o_src.x >= $frame.second + 1.985 um\n"
    "  out_pin/t_out_source-cc (frames_top.stk:33:17): up alignment: "
    "o_cc.x = o_src.x\n"
    "  o_cc (frames_top.stk:68:22) left of row.rz (frames_top.stk:53:17): "
    "o_cc (frames_top.stk:68:22) left of row.rz (frames_top.stk:53:17): "
    "$frame.compensation >= o_cc.x + 9.605 um\n"
    "  frame compensation as stated from frame second, or as the rules "
    "between their shapes ask: $frame.second >= $frame.compensation - 11.585 um\n"
    "Where the diagram writes them:\n"
    "frames_top.stk:38:17: row.source: the bound of `source`, as the rows "
    "place it\n"
    '                source := row("MP2", sd = "up"),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top.stk:33:17: out_pin/t_out_source-cc: a piece of `out_pin`\n"
    '                out_pin := column("out", pin = True),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top.stk:68:22: o_cc: the via where `out_pin` joins the strap "
    "strap.out.o_cc-cc\n"
    '        strap("out", o_cc := via(out_pin), contacts(cc, "out"), '
    "layer = metal),\n"
    "                     ^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top.stk:53:17: row.rz: the bound of `rz`, as the rows place it\n"
    "                rz := resistors(\n"
    "                ^^^^^^^^^^^^^^^^\n"
    "More room between the frames would let them all hold, at the least "
    "frames second to compensation 1850 nm (placed 1845): "
    "frames' gaps=[2260, 1850] nm, left to right, and the "
    "frames' own, top to bottom: first's gaps=[1115, 3735, 725]; second's "
    "gaps=[965, 5170, 725]; compensation's gaps=[835] nm."
)

# Exact refusal raised when `alike` names a pair spanning two frames of WIDE.
_ALIKE_ACROSS_FRAMES_REFUSAL = (
    "two_stages_10dc129ec443: "
    "alike(('power', 'load'), ('ground', 'power2'), why='the test\\'s subject'): "
    "ground and power2 aren't two adjacent rows of one frame, the first above "
    "the second"
)

# Exact located refusal raised when TOP's second frame gap is narrowed to
# 1000 nm in `frames_top_narrow.stk` on sky130A.
_NARROW_STATEMENT_REFUSAL = (
    "contradictory geometry constraints: these 3 can't all hold, as they add "
    "up to 0 >= 0.5 um:\n"
    "  left_of(source, out_pin): row.source (frames_top_narrow.stk:38:17) "
    "left of out_pin/t_out_source-cc (frames_top_narrow.stk:33:17): "
    "o_src.x >= $frame.second + 0.71 um\n"
    "  order completed: o_src (frames_top_narrow.stk:37:76) left of row.cc "
    "(frames_top_narrow.stk:52:17): o_src (frames_top_narrow.stk:37:76) left "
    "of row.cc (frames_top_narrow.stk:52:17) on m3, 1.2 um apart on m3 by "
    "row.cc (frames_top_narrow.stk:52:17)'s own space: "
    "$frame.compensation >= o_src.x + 5.04 um\n"
    "  frame compensation as stated from frame second, or as the rules "
    "between their shapes ask: $frame.second >= $frame.compensation - 5.25 um\n"
    "Where the diagram writes them:\n"
    "frames_top_narrow.stk:38:17: row.source: the bound of `source`, as the "
    "rows place it\n"
    '                source := row("MP2", sd = "up"),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top_narrow.stk:33:17: out_pin/t_out_source-cc: a piece of "
    "`out_pin`\n"
    '                out_pin := column("out", pin = True),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top_narrow.stk:37:76: o_src: the via where `out_pin` joins the "
    'wire of "out" on `t_out_source`\n'
    '                t_out_source := track(wire("out", contacts(source, '
    '"out"), o_src := via(out_pin))),\n'
    "                                                                           "
    "^^^^^^^^^^^^^^^^^^^^^\n"
    "frames_top_narrow.stk:52:17: row.cc: the bound of `cc`, as the rows "
    "place it\n"
    '                cc := capacitors("CC", contacts = "left"),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "More room between the rows and the frames would let them all hold, at "
    "the least these, which the diagram pins nearer: raise each, or remove it "
    "to let the lowering derive the gap:\n"
    "frames_top_narrow.stk:81:9: exact_gap(second, compensation, 1000, "
    "when = pinned): 1515 nm at the least (placed 1000)\n"
    "        exact_gap(second, compensation, 1000, when = pinned),\n"
    "        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "The lowering widens the others itself, at the least: power to load "
    "245 nm (placed 65), input to ground 245 nm (placed 65), power2 to source "
    "245 nm (placed 65), source to driver 1210 nm (placed 370) and driver to "
    "ground2 245 nm (placed 65)."
)

# Exact placement refusal raised when TOP's first frame gap is pinned at
# -1 nm in `frames_top_negative.stk` on gf180mcuD.
_NEGATIVE_GAP_REFUSAL = (
    "//ledare/layout/stick/cases:frames_top_negative: the rows that its stick "
    "diagram declares can't be placed:\n"
    "two_stages_01d8e8884e84: frames_top_negative.stk:80: place_frames: the "
    "gap between frames 'first' and 'second' is -1; a gap between frames is a "
    "nonnegative whole number of nm, pinned, or at least one (auto, "
    "at_least(n))"
)


def _place_rows_bin() -> Path:
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(_PLACE_ROWS)
    assert located is not None and Path(located).exists(), f"{_PLACE_ROWS} missing"
    return Path(located)


def _placed(
    name: str, pdk_name: str, placing: Placing | None = None
) -> placed_pb2.Rows:
    """The initial rows of frames case ``name`` on ``pdk_name`` as `place_rows`
    places them before lowering, with ``placing`` applied to declarations."""
    fixture = fixture_goldens.case("frames", name)
    pdk = fixture.pdk(pdk_name)
    parameters = fixture.on(pdk_name)
    block = fixture.schematic(parameters, pdk)
    programs = fixture_goldens.programs()
    stick = fixture.stick()
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(
            block, pdk, parameters, work, fixture.schematic.name
        )
        declared_path = work / "declarations.binpb"
        statements_path = work / "statements.binpb"
        diagram.declarations(programs, stick, variant, declared_path, statements_path)
        if placing is not None:
            declared = Declarations.FromString(declared_path.read_bytes())
            placing(declared)
            declared_path.write_bytes(declared.SerializeToString())
        parameters_text = diagram_drawer.parameters_text(
            variant, parameters, work / "parameters.txtpb"
        )
        rows_path = work / "rows.binpb"
        ran = subprocess.run(
            [
                str(_place_rows_bin()),
                f"--block={stick.block}",
                f"--pdk={pdk.name}",
                f"--diagram={stick.path}",
                f"--descriptors={stick.descriptors}",
                f"--parameters-text={parameters_text}",
                f"--parameters={variant.parameters}",
                f"--circuit={variant.circuit}",
                f"--pdk-descriptor={variant.descriptor}",
                f"--declarations={declared_path}",
                f"--statements={statements_path}",
                f"--output={rows_path}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if ran.returncode != 0:
            raise RuntimeError(
                f"place_rows on {name} ({pdk_name}) exited {ran.returncode}: "
                f"{(ran.stderr or ran.stdout).strip()}"
            )
        return placed_pb2.Rows.FromString(rows_path.read_bytes())


def _edits(change: Change | None = None, placing: Placing | None = None) -> TestEdits:
    def declarations(declared: Declarations) -> Declarations:
        assert placing is not None
        placing(declared)
        return declared

    def expanded(found: expansion_pb2.Expanded) -> expansion_pb2.Expanded:
        assert change is not None
        change(found)
        return found

    return TestEdits(
        declarations=declarations if placing is not None else None,
        expanded=expanded if change is not None else None,
    )


def _draw(
    name: str,
    pdk: str,
    change: Change | None = None,
    placing: Placing | None = None,
) -> diagram_drawer.DrawnLayout:
    fixture = fixture_goldens.case("frames", name)
    if change is None and placing is None:
        return fixture.drawn(pdk)
    return fixture.edited(pdk, _edits(change, placing))


def _rows(drawing: diagram_drawer.DrawnLayout) -> placed_pb2.Rows:
    assert drawing.lowered_rows is not None
    return drawing.lowered_rows


def _points(drawing: diagram_drawer.DrawnLayout) -> dict[str, tuple[int, int]]:
    return {name: (x, y) for name, x, y in drawing.lowered.points}


def _gaps(rows: placed_pb2.Rows) -> tuple[tuple[int, ...], tuple[int, ...]]:
    """The gaps between ``rows``'s frames, left to right, and between each
    frame's rows, frame by frame, as placed."""
    envelopes = [f.envelope for f in rows.frames]
    return (
        tuple(b.x0 - a.x1 for a, b in zip(envelopes, envelopes[1:], strict=False)),
        tuple(
            a.envelope.y0 - b.envelope.y1
            for a, b in zip(rows.rows, rows.rows[1:], strict=False)
            if a.frame == b.frame
        ),
    )


def _frames_free(rows: placed_pb2.Rows) -> tuple[bool, ...]:
    return tuple(g.WhichOneof("gap") == "at_least" for g in rows.frame_gaps)


def _stated_text(rows: placed_pb2.Rows) -> str:
    parts = [
        (
            ("auto" if g.at_least == 0 else f"at_least({g.at_least})")
            if g.WhichOneof("gap") == "at_least"
            else str(g.nm)
        )
        for g in rows.frame_gaps
    ]
    return f"({', '.join(parts)})"


def _gap_least(gap: placed_pb2.Gap) -> int:
    return gap.at_least if gap.WhichOneof("gap") == "at_least" else gap.nm


def _between(*gaps: int | None) -> Placing:
    """The gaps between the frames stated as ``gaps``, left to right: each
    pinned at its nm, or None, `auto`."""

    def placing(declared: Declarations) -> None:
        del declared.gaps[:]
        for gap in gaps:
            if gap is None:
                declared.gaps.add(at_least=0)
            else:
                declared.gaps.add(nm=gap)

    return placing


def _pinned(frames: Sequence[int], rows: Sequence[Sequence[int]]) -> Placing:
    """Every gap pinned: ``frames`` between the frames, and ``rows`` each
    frame's between its rows, frame by frame."""

    def placing(declared: Declarations) -> None:
        _between(*frames)(declared)
        for frame, gaps in zip(declared.frames, rows, strict=True):
            del frame.gaps[:]
            for gap in gaps:
                frame.gaps.add(nm=gap)

    return placing


def _between_frames(expanded: expansion_pb2.Expanded) -> None:
    """WIDE's routing with what stands between its second stage and its
    compensation, as the picture's O's via did (`_RIGHT_OF_THE_RAIL`): the
    out column, which stands right of the second stage's rows, 2 um wide,
    and its via at the capacitor's strap, o_cc, ordered left of the
    compensation's rows."""
    for row in ("row.cc", "row.rz"):
        expanded.graph.orders.add(
            direction=graph_pb2.SpatialOrder.LEFT_TO_RIGHT,
            items=["o_cc", row],
            name=f"o_cc.{row}",
            label=f"o_cc left of {row}",
        )
    for segment in expanded.graph.segments:
        if segment.name.startswith("out_pin/"):
            segment.width = 2000


def _wide(placing: Placing | None = None) -> diagram_drawer.DrawnLayout:
    """WIDE drawn on gf180mcuD with what stands between its frames
    (`_between_frames`), its declarations as ``placing`` changes them."""
    return _draw("wide gaps=auto", "gf180mcuD", change=_between_frames, placing=placing)


def _refused(placing: Placing) -> diagram_drawer.DrawingRefused:
    """`_wide` with ``placing``, which the lowering refuses: its refusal."""
    try:
        _wide(placing)
    except diagram_drawer.DrawingRefused as error:
        assert isinstance(error.lowering, ConstraintError), type(error.lowering)
        return error
    raise AssertionError("wide drew")


class LowerTest(unittest.TestCase):
    def test_every_rows_x_is_kept_within_its_frame(self) -> None:
        # The lowering widens the frames' rows and the gaps between them:
        # each frame is placed again, its rows' x within it as placed, the
        # frames aligned and as far apart as the lowering derives (DERIVED)
        # or as the rules ask, the gaps kept as stated, and what lands on a
        # row moves with it.
        for name in (*_FREE, "level gaps=auto"):
            for pdk in _PDKS:
                with self.subTest(name=name, pdk=pdk):
                    native = _placed(name, pdk)
                    drawing = _draw(name, pdk)
                    after = _rows(drawing)
                    self.assertNotEqual(after, native)
                    self.assertEqual(_gaps(after), DERIVED[(name, pdk)])
                    self.assertEqual(list(after.frame_gaps), list(native.frame_gaps))
                    self.assertEqual(_frames_free(after), (True, True))
                    self.assertIn(
                        f"gaps between them (nm): {DERIVED[(name, pdk)][0]}, "
                        f"stated as {_stated_text(native)}",
                        drawing.describe(),
                    )
                    before_active = {o.name: o.rect for o in native.objects}
                    after_active = {o.name: o.rect for o in after.objects}
                    for before, now in zip(native.rows, after.rows, strict=True):
                        frame = next(f for f in native.frames if f.name == before.frame)
                        moved = next(f for f in after.frames if f.name == now.frame)
                        self.assertEqual(
                            before_active[f"row.{before.name}"].x0 - frame.offset,
                            after_active[f"row.{now.name}"].x0 - moved.offset,
                        )
                        self.assertEqual(
                            before.envelope.x0 - frame.offset,
                            now.envelope.x0 - moved.offset,
                        )
                    self.assertGreater(sum(_gaps(after)[1]), sum(_gaps(native)[1]))
                    top = after.align.side == placed_pb2.Align.TOP
                    rows = {r.name: r for r in after.rows}
                    aligned = {
                        rows[f.rows[0]].envelope.y1
                        if top
                        else rows[f.rows[-1]].envelope.y0
                        for f in after.frames
                    }
                    self.assertEqual(len(aligned), 1)
                    envelopes = [f.envelope for f in after.frames]
                    for gap, (a, b) in zip(
                        after.frame_gaps, zip(envelopes, envelopes[1:], strict=False)
                    ):
                        self.assertGreaterEqual(b.x0 - a.x1, _gap_least(gap))
                    # The routing drew its vias on the rows as placed again:
                    # the access to the first stage's input lands on its gate.
                    pins = {p.name: p.shape.rect for p in after.pins}
                    (gate,) = [
                        pins[c.name]
                        for c in rows["input"].contacts
                        if c.kind == placed_pb2.Contact.GATE
                    ]
                    x, _ = _points(drawing)["t_inp.inp/input.inp.gate.0.via"]
                    self.assertTrue(gate.x0 <= x <= gate.x1)

    def test_a_run_between_two_frames_rails_holds_them_at_one_height(
        self,
    ) -> None:
        # LEVEL: TOP's frames, aligned at their tops, the stages' ground
        # rails strapped by a run between them. As placed, the second
        # stage's stands 2 um lower. The lowering keeps the strap's ends
        # within their rails, so it widens the first stage's gaps until the
        # two stand at one height, the alignment's top rails still level.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                first = _placed("level gaps=auto", pdk)
                drawing = _draw("level gaps=auto", pdk)

                def middles(rows: placed_pb2.Rows) -> dict[str, int]:
                    return {
                        r.name: (r.rail.shape.rect.y0 + r.rail.shape.rect.y1) // 2
                        for r in rows.rows
                        if r.HasField("rail")
                    }

                before = middles(first)
                self.assertGreater(before["ground"], before["ground2"])
                after = middles(_rows(drawing))
                self.assertEqual(after["ground"], after["ground2"])
                self.assertEqual(after["power"], after["power2"])

    def test_the_error_gives_the_room_between_the_frames(self) -> None:
        # WIDE's second gap pinned at 0, where the rules let the frames
        # stand at 650 nm, too narrow for the routing between them
        # (`_between_frames`), which the lowering widens to 1850 nm when it
        # is free: the error, its room counting the orders that the failed
        # lowering stated, names that gap, pinned, beside the rows' gaps
        # that the routing needs, and says how to state them.
        wide = _wide()
        self.assertEqual(_gaps(_rows(wide))[0], (2260, 1850))
        error = _refused(_between(2260, 0))
        found = error.room
        assert found is not None and found.gaps is not None
        self.assertTrue(found.framed)
        self.assertFalse(found.widens)
        (gap,) = [g for g in found.frames if g.least > g.placed]
        self.assertEqual(
            (gap.left, gap.right, gap.least, gap.placed, gap.free),
            ("second", "compensation", 1850, 0, False),
        )
        self.assertEqual(str(error), _WIDE_PINNED_REFUSAL)
        # Stated so, the frames pinned where the room puts them (the room's
        # own rows' gaps are the single-cut pass's, before the decide pass's
        # multi-cut end pads, decisions/routing.md "A lowering that can't
        # hold on native rows ..."), the frames hold the routing at those
        # gaps; pinning those derived rows' gaps with them holds every gap
        # where stated, and the compensation a grid step nearer doesn't.
        frames = [g.least for g in found.frames]
        self.assertEqual(frames, [2260, 1850])
        free_rows = _wide(_between(*frames))
        self.assertEqual(_gaps(_rows(free_rows))[0], tuple(frames))
        rows = [
            [
                a.envelope.y0 - b.envelope.y1
                for a, b in zip(
                    _rows(free_rows).rows, _rows(free_rows).rows[1:], strict=False
                )
                if a.frame == f.name and b.frame == f.name
            ]
            for f in _rows(free_rows).frames
        ]
        drawing = _wide(_pinned(frames, rows))
        self.assertEqual(
            _gaps(_rows(drawing)), (tuple(frames), tuple(g for r in rows for g in r))
        )
        nearer = [frames[0], frames[1] - drawing.tech.grid]
        with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
            _wide(_pinned(nearer, rows))
        self.assertIsInstance(caught.exception.lowering, ConstraintError)
        self.assertEqual(str(caught.exception), _WIDE_NEARER_REFUSAL)

    def test_frames_abut_their_neighbours_at_their_edges(self) -> None:
        # The cell's left edge, which inp's run reaches, beyond the first
        # frame's shapes by their margins, and its top, beyond the tops of
        # every frame's: the cell, abutting its neighbour on the left,
        # finishes.
        def abutting(expanded: expansion_pb2.Expanded) -> None:
            expanded.abut.append("left")

        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = _draw("top gaps=auto", pdk, change=abutting)
                (inp,) = [p for p in drawing.cell.pins if p.net == "inp"]
                self.assertEqual(inp.rect.x0, drawing.cell.bbox.x0)


class FreeGapsTest(unittest.TestCase):
    def test_gaps_held_equal_are_each_of_one_frame(self) -> None:
        # The last row of WIDE's first frame and the first of its second
        # stand next to each other in the rows' order, but no gap of one
        # frame is between them.
        native = _placed("wide gaps=auto", "gf180mcuD")
        first, second = native.frames[:2]
        last = [r for r in native.rows if r.frame == first.name][-1]
        top = next(r for r in native.rows if r.frame == second.name)
        gap = (first.rows[0], first.rows[1])
        across = (last.name, top.name)
        fixture = fixture_goldens.case("frames", "wide gaps=auto")
        with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
            fixture.edited(
                "gf180mcuD",
                TestEdits(statements=(Alike((gap, across), "the test's subject"),)),
            )
        self.assertEqual(str(caught.exception), _ALIKE_ACROSS_FRAMES_REFUSAL)

    def test_named_rows_are_held_as_the_bottom_rows_are(self) -> None:
        # MIRRORED's frames aligned at their taps' rails, each its frame's
        # bottom row and as tall as the other, draw as aligned at their
        # bottoms: the lowering holds the named rows where they stand, as
        # it holds the bottom rows, and widens the gaps above them.
        def named(declared: Declarations) -> None:
            declared.align.Clear()
            for name in ("ground", "ground2"):
                declared.align.tuple.items.add(str=name)

        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                cells = []
                for placing in (None, named):
                    first = _placed("mirrored gaps=auto", pdk, placing=placing)
                    drawing = _draw("mirrored gaps=auto", pdk, placing=placing)
                    self.assertNotEqual(_gaps(_rows(drawing)), _gaps(first))
                    cells.append(
                        sorted(
                            (s.layer, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1, s.net)
                            for s in drawing.cell.shapes
                        )
                    )
                self.assertEqual(cells[0], cells[1])

    def test_a_pinned_gap_between_frames_holds(self) -> None:
        # Pinned, a gap is the stated least, or what the rules at the
        # frames' heights ask, while the free ones widen: TOP's stages 2000
        # nm apart at least, which the wells make 2260 on gf180mcuD, and the
        # compensation as far as the routing needs. And at composition.md's
        # step 5's pinned gaps, the frames and their rows draw as PINNED
        # says.
        placing = _between(2000, None)
        first = _placed("top gaps=auto", "gf180mcuD", placing=placing)
        drawing = _draw("top gaps=auto", "gf180mcuD", placing=placing)
        self.assertEqual(_frames_free(first), (False, True))
        self.assertEqual(_gaps(_rows(drawing))[0], (2260, 1610))
        for (name, pdk), pinned in PINNED.items():
            with self.subTest(name=name, pdk=pdk):
                first = _placed(name, pdk)
                drawing = _draw(name, pdk)
                self.assertEqual(_frames_free(first), (False, False))
                self.assertEqual(_gaps(_rows(drawing)), pinned)

    def test_a_pinned_gap_off_the_grid_draws_where_placement_snaps_it(
        self,
    ) -> None:
        # TOP's stages pinned 2501 nm apart on a 5 nm grid, more than the
        # rules ask there: placement snaps the second's offset up, 2505 nm,
        # and the solve holds that one distance as the pinned gap's least
        # and its stated alternative.
        placing = _between(2501, None)
        first = _placed("top gaps=auto", "gf180mcuD", placing=placing)
        drawing = _draw("top gaps=auto", "gf180mcuD", placing=placing)
        self.assertEqual(_gaps(first)[0][0], 2505)
        self.assertEqual(_gaps(_rows(drawing))[0][0], 2505)

    def test_the_error_names_only_the_pinned_gaps_that_need_room(self) -> None:
        # WIDE's second gap pinned too narrow for the routing between the
        # frames (`_between_frames`), the first free: the room holds the
        # pinned gap, so the lowering can't widen it, and the error names
        # it, pinned, and not the free one as pinned.
        error = _refused(_between(None, 0))
        found = error.room
        assert found is not None and found.gaps is not None
        self.assertFalse(found.widens)
        self.assertEqual(
            [(g.left, g.right, g.least, g.placed, g.free) for g in found.frames],
            [
                ("first", "second", 2260, 2260, True),
                ("second", "compensation", 1850, 0, False),
            ],
        )
        self.assertEqual(str(error), _WIDE_PINNED_REFUSAL)


class GapStatementsTest(unittest.TestCase):
    def test_a_pinned_gap_too_narrow_is_said_by_its_statement(self) -> None:
        # TOP with its gaps pinned at 2000 and 1000 nm, as lowering.md's
        # example of frames pins them, on sky130A, where the rules stand the
        # second at 1515 nm, too narrow for out's column beside the
        # capacitor's plate (on gf180mcuD they stand it at 1610 nm, which
        # holds it): the error says the room by the diagram's statement that
        # pins it, at its line, with the least that the room finds and where
        # it stands placed, in place of frames' gaps, and the
        # rows' gaps that the lowering widens itself, which no statement
        # states, after it.
        text = fixture_goldens.diagram_text("frames_top.stk")
        statement = "exact_gap(second, compensation, 2500, when = pinned)"
        self.assertEqual(text.count(statement), 1)
        narrowed = statement.replace("2500", "1000")
        with tempfile.TemporaryDirectory() as directory:
            name = fixture_goldens.written(
                "frames_top_narrow.stk",
                text.replace(statement, narrowed),
                Path(directory),
            )
            fixture = fixture_goldens.case("frames", "top gaps=2000_2500").with_diagram(
                name
            )
            with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                fixture.drawn("sky130A")
        self.assertIsInstance(raised.exception.lowering, ConstraintError)
        found = raised.exception.room
        assert found is not None and found.gaps is not None
        (gap,) = [g for g in found.frames if g.least > g.placed]
        self.assertEqual(
            (gap.left, gap.right, gap.least, gap.placed, gap.free),
            ("second", "compensation", 1515, 1000, False),
        )
        self.assertEqual(str(raised.exception), _NARROW_STATEMENT_REFUSAL)

    def test_a_gap_between_frames_below_0_is_refused_at_its_statement(self) -> None:
        # TOP with the gap between its first two frames pinned at -1 nm,
        # which the rows' crate refuses as it reads the request, before it
        # places a frame (rows/messages.rs, `declared`): at the statement's
        # line, in place_frames' words, as the drawing step's placement
        # names it.
        text = fixture_goldens.diagram_text("frames_top.stk")
        statement = "exact_gap(first, second, 2000, when = pinned)"
        self.assertEqual(text.count(statement), 1)
        with tempfile.TemporaryDirectory() as directory:
            name = fixture_goldens.written(
                "frames_top_negative.stk",
                text.replace(statement, statement.replace("2000", "-1")),
                Path(directory),
            )
            fixture = fixture_goldens.case("frames", "top gaps=2000_2500").with_diagram(
                name
            )
            with self.assertRaises(DiagramError) as raised:
                fixture.drawn("gf180mcuD")
        self.assertEqual(raised.exception.stage, "placement")
        self.assertEqual(str(raised.exception), _NEGATIVE_GAP_REFUSAL)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
