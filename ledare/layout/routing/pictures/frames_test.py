"""Frames side by side in a picture (pictures.md, "Frames side by side"):
one picture of them all, the margin a field per frame, each row's rail its
own; what the expansion makes of the frames' rows, labels and orders;
the lowering on frames side by side, every row's x kept within its frame,
the gaps between the frames derived where the layout lets them widen and
held where it pins them, the frames placed again by the rules at their new
heights, and the room between frames in its error; and every edit of the
fixtures' pictures (frame_cases.py)."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence
from dataclasses import replace

from ledare import units
from ledare.layout.layout import (
    Gap,
    Layout,
    LayoutError,
    NativeRows,
    alike,
    auto,
    capacitors,
    clear,
    frame,
    no_end_pads,
    order,
    resistors,
    row,
    single_cuts,
    tap,
)
from ledare.layout.routing.lowered import objects_of, room
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    derived_gaps,
    draw,
    expand,
    frame_cases,
    parse,
)
from ledare.layout.routing.pictures.editing import move_column, swap_columns
from ledare.layout.routing.pictures.expansion import _check_mirrored_rows
from ledare.layout.routing.pictures.frame_cases import (
    CASES,
    MIRRORED,
    two_stages,
)
from ledare.layout.routing.pictures.naming import Names
from ledare.layout.routing.pictures.sources import Source
from ledare.layout.routing.pictures.testing import (
    Composition,
    edit_outcomes,
    summary,
)
from ledare.layout.rows import facing
from ledare.layout.rows import testing as rows_testing
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import CommonCentroid
from ledare.schematic.schematic import Netlist, ground, inp, out, supply

_PDKS = ("gf180mcuD", "sky130A")

# Two frames' rows on shared lines: the margin's first field the first
# frame's, the second the second's; `deep` names a line where the first
# frame starts no row and the second's goes on, and `, low` starts a row in
# the second frame only.
FRAMES = """
                 A                    B
top, top2   [─── vdd ──]─•━━━━━━━━━━━━•─[─── @vdd ───]
                                      ║    y.sd↑ ━•
mid, mid2   [  x.sd↑   ]              ║ [            ]
            [          ]              ║ [            ]
deep          x.sd↓ ━━━━━•            ║ [            ]
, low                                 •─[─── vss ────]
"""


def _parsed(text: str = FRAMES) -> Picture:
    return parse(text)


def _cell(text: str, mark: str, line: int) -> tuple[int, int]:
    """Where ``mark`` first stands on picture line ``line`` (from 0, below
    the header) of ``text``."""
    lines = text.strip("\n").split("\n")[1:]
    return line, lines[line].index(mark)


class MarginTest(unittest.TestCase):
    def test_each_field_names_its_frames_row(self) -> None:
        p = _parsed()
        self.assertEqual(
            [(b.name, b.lines, b.frame) for b in p.bands],
            [
                ("top", (0,), 0),
                ("top2", (0,), 1),
                ("mid", (2, 3), 0),
                ("mid2", (2, 3, 4), 1),
                ("low", (5,), 1),
            ],
        )
        self.assertEqual(len(p.frames), 2)
        (left, right), (left2, right2) = p.frames
        self.assertLess(right, left2)
        self.assertEqual(p.line_names, {4: "deep"})

    def test_a_row_is_found_by_its_line_and_its_frames_columns(self) -> None:
        p = _parsed()
        first, second = p.frames
        for line, col, name in (
            (0, first[0] + 1, "top"),
            (0, second[0] + 1, "top2"),
            (3, first[0] + 1, "mid"),
            (3, second[0] + 1, "mid2"),
            (4, first[0] + 1, None),
            (4, second[1] - 1, "mid2"),
        ):
            with self.subTest(line=line, col=col):
                band = p.band_of(line, col)
                self.assertEqual(band.name if band is not None else None, name)
        # Between the frames' spans, no frame's.
        self.assertIsNone(p.frame_at(first[1] + 1))
        self.assertEqual(p.frame_at(second[0]), 1)

    def test_a_line_is_named_by_its_first_field(self) -> None:
        names = Names(_parsed())
        self.assertEqual(
            [names.line(line) for line in range(6)],
            ["top", "top+1", "mid", "mid+1", "deep", "low"],
        )

    def test_one_frame_pictures_have_none(self) -> None:
        p = parse("""
        top  [── vss ──]
        """)
        self.assertEqual(p.frames, ())
        self.assertEqual(p.band_of(0, 1000), p.bands[0])

    def test_what_the_margin_cant_say(self) -> None:
        lines = FRAMES.split("\n")

        def redrawn(line: int, old: str, new: str) -> str:
            # Line ``line`` of the picture, from 0 below the header.
            assert old in lines[line + 2], (lines[line + 2], old)
            changed = lines[line + 2].replace(old, new, 1)
            return "\n".join([*lines[: line + 2], changed, *lines[line + 3 :]])

        refused = {
            # A trailing empty field is left out.
            redrawn(0, "top, top2  ", "top, top2, "): "a margin leaves its trailing "
            "empty fields out",
            # The second frame's row goes on in other columns.
            redrawn(3, "║ [            ]", "║  [           ]"): "line 4, column 42: "
            "mid2: brackets move between lines: its \\[ stands in column 42, where "
            "the row's first line, line 3, has it in column 41",
            # A row of the first frame, in its columns, with no field naming it.
            redrawn(5, ", low       ", ", low     [ ]"): "a row's first line needs "
            "its name, in its frame's field of the margin",
            # The second frame's row named, but drawn nowhere.
            redrawn(2, "║ [            ]", "║               "): "its margin starts row "
            "mid2, but the line draws no brackets for it",
            # Two rows of one frame on one line.
            redrawn(3, "[            ]", "[    ] [    ]"): "two rows of one frame "
            "stand on this line",
            # A row named twice.
            redrawn(5, ", low", ", mid"): "row mid appears twice",
        }
        for text, message in refused.items():
            with (
                self.subTest(message=message),
                self.assertRaisesRegex(PictureError, message),
            ):
                parse(text)
        # A pair in a frame's columns beside its row going on unmoved: a row
        # that the margin doesn't name, not the row's brackets moving.
        with self.assertRaisesRegex(
            PictureError,
            "^line 3, column 22: a row's first line needs its name, in its "
            "frame's field of the margin$",
        ):
            parse(
                "top, top2   [─── vdd ──────]   [── vdd ──]\n"
                "mid, mid2   [      ]           [         ]\n"
                "            [      ] [ ]       [         ]\n"
            )
        with self.assertRaisesRegex(
            PictureError, "the margin's field 2 names no row: each frame starts a row"
        ):
            parse("a, , c   [   ]   [   ]")

    def test_a_missing_pair_that_could_be_the_first_frames_is_refused(self) -> None:
        # A pair fewer than the rows that the fields start, the first pair
        # left of every other frame's rows: it could be the first frame's,
        # its field a row's name, or the next named frame's, its field the
        # line's, which the count of pairs alone would decide.
        for text, named, first, second, pairs in (
            # The first rows' line: top's brackets left out.
            ("top, top2   [   ]", "top, top2", "top", "top2", "1 pair"),
            # The second frame's rows above it, the pair left of them.
            (
                ",    top2              [   ]\nmid, mid2   [   ]",
                "mid, mid2",
                "mid",
                "mid2",
                "1 pair",
            ),
            # Below the first frame's rows, the pair outside their columns.
            (
                "top, top2   [   ]          [   ]\nx, y              [ ]",
                "x, y",
                "x",
                "y",
                "1 pair",
            ),
            ("a, b, c   [  ]  [  ]", "a, b, c", "a", "b", "2 pairs"),
        ):
            with (
                self.subTest(text=text),
                self.assertRaisesRegex(
                    PictureError,
                    re.escape(
                        f"its margin starts rows {named}, but the line draws "
                        f"{pairs} of brackets for them, the first of which could "
                        f"be {first}'s or {second}'s: draw each row's brackets, "
                        f"or, where {first} names the line, leave its field "
                        f"empty, and the line is named after {second}"
                    ),
                ),
            ):
                parse(text)
        # Left of a frame's rows that stands between the two, the pair is the
        # first frame's, and the row that the next field names has none.
        with self.assertRaisesRegex(
            PictureError,
            "its margin starts rows a, c, but the line draws no brackets for "
            "some of them",
        ):
            parse(", b                  [   ]\na, , c      [   ]")
        # Where the pair stands right of another frame's rows, or in their
        # columns, it can't be the first frame's, and the first field names
        # the line.
        for text in (
            ", top2          [   ]\ndeep, mid2            [   ]\nlow        [ ]",
            ", top2          [   ]\ndeep, mid2      [   ]\nlow        [ ]",
        ):
            with self.subTest(text=text):
                self.assertEqual(parse(text).line_names, {1: "deep"})

    def test_frames_stand_left_to_right_apart(self) -> None:
        # The first frame's row reaching into the columns of the second's
        # above it: a pair in them is the second frame's, its row going on
        # in other columns.
        text = """
        , top2           [─── @vdd ───]
        top         [──── vdd ────]
        """
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 2, column 13: top2: brackets move between lines: its [ and ] "
                "stand in columns 13 and 27, where the row's first line, line 1, has "
                "them in columns 18 and 31"
            ),
        ):
            parse(text)
        overlapping = """
        a, b   [   ]       [    ]
        , c      [           ]
        """
        with self.assertRaisesRegex(
            PictureError,
            "the frame of b stands in columns .*, which the frame before it, to "
            "column .*, reaches: each frame's rows stand in columns of their own",
        ):
            parse(overlapping)

    def test_a_label_names_its_own_frames_rows(self) -> None:
        # One outside every frame's columns, in the gap between them, is
        # refused.
        text = FRAMES.replace(
            "deep          x.sd↓ ━━━━━•            ║",
            "deep          x.sd↓ ━━━━━•   y.sd↑ •  ║",
        )
        with self.assertRaisesRegex(
            PictureError, "y.sd stands outside every frame's columns"
        ):
            parse(text)


class RailTest(unittest.TestCase):
    def test_each_rows_rail_is_its_own(self) -> None:
        # Both rails on one line, each named by its own word, the second a
        # port's; each taken on beyond its bracket to a landing in the gap,
        # and the m2 run between the landings no rail.
        p = _parsed()
        rails = {}
        for cell, owner in p.rail_rows.items():
            rails.setdefault((owner, cell[0]), set()).add(p.rails[cell])
        self.assertEqual(
            rails,
            {("top", 0): {"vdd"}, ("top2", 0): {"vdd"}, ("low", 5): {"vss"}},
        )
        first, second = p.frames
        beyond = [c for c, r in p.rail_rows.items() if r == "top" and c[1] > first[1]]
        self.assertEqual(len(beyond), 1)  # the ─ between ] and its landing
        self.assertTrue(
            any(r.layer == "m2" and r.horizontal and r.first[0] == 0 for r in p.runs)
        )

    def test_another_frame_may_draw_m1_on_a_rails_line(self) -> None:
        # The second frame's row on the first's rail's line holds an m1 run
        # between its labels; the first frame's columns hold none.
        p = parse("top, mid    [ == vss == ]   [ a.sd-1-b.sd ]")
        self.assertTrue(any(r.layer == "m1" for r in p.runs))
        self.assertEqual(set(p.rail_rows.values()), {"top"})
        with self.assertRaisesRegex(PictureError, "m1 shares a line with a rail"):
            parse("top, mid    [ == vss == a.sd-1-b.sd ]   [   ]")

    def test_m1_in_a_gap_beside_a_rail_is_refused(self) -> None:
        # A wire beside the rail on its line, which a one-frame picture would
        # read as the rail, broken: in the gap beside the rail's row's frame,
        # on either side, in the kept form or in ASCII.
        message = "m1 in the gap beside top's rail, on its line, would stand beside"
        for text, column in (
            ("top, mid    [── vss ──]  •──•     [ a.sd ]", 27),
            ("mid, top    [ a.sd ]  •──•     [── vss ──]", 25),
            ("top, mid    [== vss ==]  *-1-*    [ a.sd ]", 27),
        ):
            with (
                self.subTest(text=text),
                self.assertRaisesRegex(
                    PictureError, f"line 1, column {column}: {re.escape(message)}"
                ),
            ):
                parse(text)
        # A run that goes on from the bracket of the other frame's row, which
        # has no rail on the line, is that row's, a column crossing it or
        # not, as written or in the kept form; and a gap that isn't beside
        # the rail's frame may hold m1.
        crossed = """
                                    •
                                    ║
        top, mid    [── vss ──]  •──{}──[─a.sd ]
                                    ║
                                    •
        """
        for text in (
            "top, mid    [── vss ──]   •───[─a.sd ]",
            crossed.format("║"),
            crossed.format("╫"),
            "top, mid, low    [── vss ──]   [ a.sd ]   •──•   [ b.sd ]",
        ):
            with self.subTest(text=text):
                p = parse(text)
                self.assertEqual(set(p.rail_rows.values()), {"top"})
        p = parse("top, mid    [── vss ──]   •───[─a.sd ]")
        gap = {(0, col) for col in range(27, 30)}
        self.assertTrue(any(r.layer == "m1" and gap <= set(r.cells) for r in p.runs))
        self.assertFalse(gap & set(p.rail_rows))

    def test_rails_of_two_rows_dont_meet(self) -> None:
        text = """
        top, top2   [── vss ──]────────[── vss ──]
        """
        with self.assertRaisesRegex(
            PictureError,
            "the rails of top2 and top meet|the rails of top and top2 meet",
        ):
            parse(text)

    def test_an_arrow_takes_on_only_a_rows_rail(self) -> None:
        # An arrow beside an ASCII rail that is no row's, in a gap or in
        # the columns of a frame with no row on its line, takes nothing on:
        # the rail is refused where it stands.
        for text, cell in (
            ("top, mid    [== vss ==]  ←=   [ a.sd ]", "line 1, column 27"),
            ("top, mid    [== vss ==]  ←•=   [ a.sd ]", "line 1, column 28"),
            (
                "top, mid    [== vss ==]   [ a.sd ]\n, low       ←=            [ b.sd ]",
                "line 2, column 14",
            ),
        ):
            with (
                self.subTest(text=text),
                self.assertRaisesRegex(
                    PictureError,
                    re.escape(f"{cell}: = draws a tap's rail, inside a row's brackets"),
                ),
            ):
                parse(text)
        # Beside a row's rail it takes that rail on.
        p = parse("top, mid    ←[== vss ==]   [ a.sd ]")
        ((cell, side),) = p.rail_edges.items()
        self.assertEqual((p.rail_rows[cell], side), ("top", "left"))

    def test_the_first_frames_rail_goes_on_to_the_left_edge(self) -> None:
        text = """
        top, top2   ←[── @vss ──]       [── vss ──]
        """
        p = parse(text)
        (cell,) = p.rail_edges
        self.assertEqual(p.rail_rows[cell], "top")


# A placement and a picture of the fixtures' frames.
# O's via at the resistor, which WIDE's picture draws right of the second
# stage's ground rail and of its landing, as `order` states it: the
# completion, which reads nothing of the picture, stands it left of them,
# where the frames need less room between them, and a test whose subject
# is that room states the relation that the picture draws.
_RIGHT_OF_THE_RAIL = tuple(
    order(rail, "via.O+9.rz+1", "left of", layers="m1")
    for rail in ("native.ground2.rail", "ground2.landing")
)


def _placed(
    name: str = "top",
    pdk: str = "gf180mcuD",
    gaps: Sequence[Gap] | None = None,
    single: Sequence[str] = (),
    drawn: bool = False,
) -> tuple[Layout, NativeRows]:
    """Case `name` placed, the nets of `single` keeping single cuts; with
    `drawn`, WIDE with O's via right of the second stage's ground rail, as
    its picture draws it (`_RIGHT_OF_THE_RAIL`)."""
    loaded = pdks.load(pdk)
    layout = Layout(CASES[name].block(loaded), loaded)
    # The rooms of the end pads move what the test measures, which
    # is not their subject (decisions/authored_routing.md, "The
    # lowering keeps the room of the end pad ...").
    layout.state(no_end_pads(why="the test's subject isn't the rooms"))
    if single:
        layout.state(
            single_cuts(single, why="the test's subject is the frames, not the cuts")
        )
    if drawn:
        layout.state(*_RIGHT_OF_THE_RAIL)
    if gaps is None:
        return layout, CASES[name].place(layout)
    return layout, frame_cases.PLACES[name](layout, list(gaps))


# The nets of the cases' block (frame_cases.two_stages).
_NETS = ("inp", "x", "bias", "out", "z", "vdd", "vss")


def _expanded(
    name: str = "top",
    pdk: str = "gf180mcuD",
    text: str | None = None,
    symmetry: Sequence[Symmetry] = (),
    native: NativeRows | None = None,
) -> Expansion:
    if native is None:
        _, native = _placed(name, pdk)
    picture = parse(CASES[name].texts[pdk] if text is None else text)
    return expand(picture, native, name=name, symmetry=symmetry)


def _gaps(native: NativeRows) -> tuple[tuple[int, ...], tuple[int, ...]]:
    """The gaps between ``native``'s frames, left to right, and between
    each frame's rows, frame by frame, as placed."""
    envelopes = [f.envelope for f in native.frames]
    return (
        tuple(b.x0 - a.x1 for a, b in zip(envelopes, envelopes[1:])),
        tuple(
            native.rows[u].envelope.y0 - native.rows[v].envelope.y1
            for u, v in native.adjacent
        ),
    )


class ExpandTest(unittest.TestCase):
    def test_the_picture_draws_the_frames_placed(self) -> None:
        # A picture of frames over rows placed as one.
        loaded = pdks.load("gf180mcuD")
        layout = Layout(two_stages(loaded), loaded)
        placed = layout.place_rows(
            tap("vdd", name="power"),
            row("MP1", name="load", sd="up"),
            row("MN1", name="input", sd="down"),
            tap("vss", name="ground"),
        )
        with self.assertRaisesRegex(
            PictureError,
            "the picture draws 3 frames side by side, but the rows are placed as one",
        ):
            expand(parse(CASES["top"].texts["gf180mcuD"]), placed, name="top")
        # One picture of rows placed in frames.
        _, native = _placed()
        with self.assertRaisesRegex(
            PictureError,
            r"the rows are placed in 3 frames side by side \(first, second, "
            r"compensation\), but the picture draws one",
        ):
            expand(parse("power  [── vdd ──]"), native, name="top")

    def test_each_frames_rows_are_drawn_in_its_columns_as_placed(self) -> None:
        text = CASES["top"].texts["gf180mcuD"]
        for old, new, message in (
            (
                "load, source",
                "source, load",
                "row source is drawn in the columns of frame first, field 1 of the "
                "margin, but placed in frame second",
            ),
        ):
            with (
                self.subTest(message=message),
                self.assertRaisesRegex(PictureError, re.escape(message)),
            ):
                _expanded(text=text.replace(old, new))

    def test_a_label_on_a_channel_line_names_its_frames_rows(self) -> None:
        # x.g↑, in the second frame's columns, names the driver row below
        # it, not the first frame's input row, which stands nearer below.
        expansion = _expanded()
        notes = "\n".join(text for _, text in expansion.notes)
        self.assertIn("access driver.x.gate.access: driver's x gate", notes)
        self.assertIn("access input.inp.gate.access: input's inp gate", notes)


# The gaps between TOP's and BOTTOM's frames and rows at composition.md's
# step 5's pinned gaps between the frames (frame_cases.PINNED): the rules
# set the first on gf180mcuD, 2260 nm; the rows' are as the lowering
# derives them there, on gf180mcuD at the space that the layout draws two
# nets' metal apart (`Tech.drawn_space`), as DERIVED's are.
PINNED = {
    ("top", "gf180mcuD"): ((2260, 2500), (1115, 2325, 935, 965, 4325, 935, 1200)),
    ("bottom", "gf180mcuD"): ((2260, 2500), (1195, 4865, 935, 935, 4655, 935, 1200)),
    ("top", "sky130A"): ((2000, 2500), (1040, 3090, 660, 685, 4690, 660, 1200)),
    ("bottom", "sky130A"): ((2000, 2500), (900, 5495, 660, 860, 4490, 860, 1200)),
}

# The gaps that the lowering derives between each case's frames, left to
# right, and between each frame's rows, frame by frame, on each PDK, in
# its one solve with the frames' places (decisions/authored_routing.md,
# "Frames side by side are placed in the one solve, ..."): every via two
# cuts, the rows as far apart as their second cuts and the line ends ask,
# before their span ("The lowering's objective is lexicographic: ..."), and
# the frames as far apart as the rules between their shapes at those
# heights, the routing between them, or BOTTOM's stated least ask; on
# gf180mcuD at the layout's drawn space between two nets
# (`Tech.drawn_space`).
DERIVED = {
    ("top", "gf180mcuD"): ((2260, 2105), (1115, 2325, 935, 965, 4325, 935, 1200)),
    ("bottom", "gf180mcuD"): ((3330, 2020), (935, 5385, 935, 935, 5175, 935, 1200)),
    ("wide", "gf180mcuD"): ((2260, 650), (1115, 3325, 935, 965, 5325, 935, 1200)),
    ("top", "sky130A"): ((1620, 1550), (1240, 2690, 660, 885, 4290, 860, 1200)),
    ("bottom", "sky130A"): ((2500, 2180), (660, 5695, 660, 860, 4690, 860, 1200)),
    ("wide", "sky130A"): ((1620, 960), (1040, 4090, 660, 685, 5690, 660, 1200)),
    ("level", "gf180mcuD"): ((2260, 2105), (935, 1945, 4785, 965, 3765, 935, 1200)),
    ("level", "sky130A"): ((1620, 1550), (660, 395, 4155, 885, 1415, 910, 1200)),
}


def _frame(native: NativeRows, name: str, dx: int = 0) -> NativeRows:
    """The frame ``name`` of ``native``, as a placement of its own, moved
    ``dx`` across."""
    placed = next(f for f in native.frames if f.name == name)
    rows = tuple(r for r in native.rows if r.frame == name)
    own = replace(native, rows=rows, shapes=placed.shapes)
    return rows_testing.shifted(own, dx, 0)


class LowerTest(unittest.TestCase):
    def test_every_rows_x_is_kept_within_its_frame(self) -> None:
        # The fixtures widen their frames' rows and the gaps between them:
        # each frame is placed again, its rows' x within it as placed, the
        # frames aligned and as far apart as the lowering derives (DERIVED)
        # or as the rules ask, the gaps kept as stated, and what lands on a
        # row moves with it.
        for name in CASES:
            for pdk in _PDKS:
                with self.subTest(name=name, pdk=pdk):
                    layout, native = _placed(name, pdk)
                    drawn = draw(layout, _expanded(name, pdk, native=native), native)
                    after = drawn.native
                    self.assertIsNot(after, native)
                    self.assertEqual(_gaps(after), DERIVED[(name, pdk)])
                    self.assertEqual(after.frame_gaps, native.frame_gaps)
                    self.assertEqual(after.frames_free, (True, True))
                    self.assertIn(
                        f"gaps between them (nm): {DERIVED[(name, pdk)][0]}, "
                        f"stated as {native.frame_gaps}",
                        after.description,
                    )
                    for before, now in zip(native.rows, after.rows, strict=True):
                        frame = next(f for f in native.frames if f.name == before.frame)
                        moved = next(f for f in after.frames if f.name == now.frame)
                        self.assertEqual(
                            before.active.x0 - frame.offset,
                            now.active.x0 - moved.offset,
                        )
                    self.assertGreater(
                        sum(
                            after.rows[u].envelope.y0 - after.rows[v].envelope.y1
                            for u, v in after.adjacent
                        ),
                        sum(
                            native.rows[u].envelope.y0 - native.rows[v].envelope.y1
                            for u, v in native.adjacent
                        ),
                    )
                    top = after.align == "top"
                    aligned = {
                        after.rows[
                            [r.declaration.name for r in after.rows].index(
                                f.rows[0 if top else -1]
                            )
                        ].envelope.y1
                        if top
                        else after.rows[
                            [r.declaration.name for r in after.rows].index(f.rows[-1])
                        ].envelope.y0
                        for f in after.frames
                    }
                    self.assertEqual(len(aligned), 1)
                    envelopes = [f.envelope for f in after.frames]
                    for gap, (a, b) in zip(
                        after.frame_gaps, zip(envelopes, envelopes[1:])
                    ):
                        least = gap.nm if not isinstance(gap, int) else gap
                        self.assertGreaterEqual(b.x0 - a.x1, least)
                    # The routing drew its vias on the rows as placed again:
                    # the access to the first stage's input lands on its gate.
                    gate = after.pins[
                        next(
                            c.name
                            for r in after.rows
                            for c in r.contacts
                            if r.declaration.name == "input" and c.kind == "gate"
                        )
                    ]
                    landing = dict((n, (x, y)) for n, x, y in drawn.lowered.points)[
                        "input.inp.gate.access.via"
                    ]
                    self.assertTrue(gate.rect.x0 <= landing[0] <= gate.rect.x1)

    def test_a_run_between_two_frames_rails_holds_them_at_one_height(
        self,
    ) -> None:
        # LEVEL: TOP's frames, aligned at their tops, the stages' ground
        # rails on one line, joined by a run between landings beyond their
        # brackets. As placed, the second stage's stands 2 um lower. The
        # lowering keeps each landing within its rail, and the rails are at
        # their least height, a landing's pad's, so it widens the first
        # stage's gap above its ground rail until the two stand at one
        # height, the alignment's top rails still level.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed("level", pdk)

                def middles(rows: NativeRows) -> dict[str, int]:
                    return {
                        r.declaration.name: r.rail.shape.rect.cy
                        for r in rows.rows
                        if r.rail is not None
                    }

                before = middles(native)
                self.assertGreater(before["ground"], before["ground2"])
                drawn = draw(layout, _expanded("level", pdk, native=native), native)
                after = middles(drawn.native)
                self.assertEqual(after["ground"], after["ground2"])
                self.assertEqual(after["power"], after["power2"])

    def test_the_error_gives_the_room_between_the_frames(self) -> None:
        # WIDE's second gap pinned at 0, where the rules let the frames
        # stand as placed, too narrow for O's via at the resistor, which
        # the picture draws right of the second stage's ground rail and
        # left of the resistor, stated so (`_RIGHT_OF_THE_RAIL`): the error, its room counting the orders
        # that the failed lowering stated, names that gap, pinned, beside
        # the rows' gaps that the routing needs, and says how to state
        # them.
        layout, native = _placed("wide", "gf180mcuD", gaps=(2260, 0), drawn=True)
        with self.assertRaises(ConstraintError) as caught:
            draw(layout, _expanded("wide", native=native), native)
        room = caught.exception.room
        assert room is not None and room.gaps is not None
        self.assertTrue(room.framed)
        self.assertFalse(room.widens)
        ((first, second),) = [
            (g.left, g.right) for g in room.frames if g.least > g.placed
        ]
        self.assertEqual((first, second), ("second", "compensation"))
        (gap,) = [g for g in room.frames if g.right == "compensation"]
        message = str(caught.exception)
        self.assertIn(
            f"frames second to compensation {gap.least} nm (placed {gap.placed}, "
            "pinned)",
            message,
        )
        self.assertRegex(
            message,
            r"Layout\.place_frames's gaps=\[\d+, \d+\] nm, left to right, and the "
            r"frames' own, top to bottom: first's gaps=\[\d+, \d+, \d+\]; "
            r"second's gaps=\[\d+, \d+, \d+\]; compensation's gaps=\[\d+\] nm\.",
        )
        # Stated so, every gap pinned where the room puts it, the rows' and
        # the frames', the frames hold the routing, each gap where stated;
        # the compensation 5 nm nearer, they don't.
        rows = tuple(
            tuple(g.least for g in room.gaps if g.frame == f.name)
            for f in native.frames
        )
        frames = tuple(g.least for g in room.frames)
        self.assertEqual(frames, (2260, 900))
        for apart in (900, 895):
            at = derived_gaps.Gaps(rows, (frames[0], apart), False)
            with self.subTest(apart=apart), derived_gaps.stated(at):
                layout, native = _placed("wide", "gf180mcuD", drawn=True)
                expansion = _expanded("wide", native=native)
                if apart == 895:
                    with self.assertRaises(ConstraintError):
                        draw(layout, expansion, native)
                    continue
                drawn = draw(layout, expansion, native).native
                self.assertEqual(_gaps(drawn), (at.frames, sum(rows, ())))

    def test_a_frames_rows_are_kept_clear_and_checked_on_their_own(self) -> None:
        # finish finds each frame's rows among its own shapes, its dummies and
        # the rows that a statement keeps clear; a statement keeps rows of
        # one frame clear.
        layout, native = _placed()
        with self.assertRaisesRegex(
            LayoutError, "no row named source; the rows are power, load, input"
        ):
            layout.state(clear("input", "source"))
        with self.assertRaisesRegex(
            LayoutError, "no row named nosuch; the rows are power, load, input, ground"
        ):
            layout.state(clear("nosuch", "load"))
        layout.state(clear("input"), clear("driver"))
        draw(layout, _expanded(), native)
        layout.finish()

    def test_frames_abut_their_neighbours_at_their_edges(self) -> None:
        # The cell's left edge, which inp's run reaches, beyond the first
        # frame's shapes by their margins, and its top, beyond the tops of
        # every frame's.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed("top", pdk)
                layout.abut("left")
                draw(layout, _expanded("top", pdk), native)
                layout.finish()

    def test_place_frames_draws_one_set_of_rows(self) -> None:
        layout, _ = _placed()
        with self.assertRaisesRegex(LayoutError, "draw one set of rows per cell"):
            CASES["top"].place(layout)


def _matched(
    align: str,
    first: Sequence[Gap],
    gaps: Sequence[Gap],
    second: Sequence[Gap] = (655, 1915, 625),
) -> tuple[Layout, NativeRows]:
    """The fixtures' frames on gf180mcuD, aligned at ``align``, for a block
    whose input and second-stage NMOS are alike and a common-centroid
    group: the first frame's gaps between its rows ``first``, the second's
    ``second`` (pinned where the fixtures derive them), the compensation's
    pinned, and ``gaps`` between the frames."""
    loaded = pdks.load("gf180mcuD")
    core = loaded.device_class("core")
    netlist = Netlist()
    for name, make, d, g, s in (
        ("MP1", core.pmos, "x", "bias", "vdd"),
        ("MN1", core.nmos, "x", "inp", "vss"),
        ("MP2", core.pmos, "out", "bias", "vdd"),
        ("MN2", core.nmos, "out", "x", "vss"),
    ):
        device = make(w=units.um(2), l=core.min_length_nm, fingers=2)
        netlist.add(name, device, d=d, g=g, s=s, b=s)
    mim = loaded.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    netlist.add("CC", mim, a="z", b="out")
    unit = loaded.resistor_class("poly_high").resistor(l=units.um(4))
    netlist.add("RZ", unit, a="x", b="z", body="vss")
    netlist.add_intents(CommonCentroid(("MN1", "MN2")))
    block = netlist.build(
        "matched", [supply("vdd"), inp("bias"), inp("inp"), out("out"), ground("vss")]
    )
    layout = Layout(block, loaded)
    top = align == "top"
    compensation = (
        (
            capacitors("CC", name="cc", contacts="left"),
            resistors("RZ", name="rz", flipped=("RZ",)),
        )
        if top
        else (
            resistors("RZ", name="rz"),
            capacitors("CC", name="cc", contacts="left"),
        )
    )
    native = layout.place_frames(
        frame(
            "first",
            tap("vdd", name="power"),
            row("MP1", name="load", sd="up"),
            row("MN1", name="input", sd="down"),
            tap("vss", name="ground"),
            gaps=first,
        ),
        frame(
            "second",
            tap("vdd", name="power2"),
            row("MP2", name="source", sd="up"),
            row("MN2", name="driver", sd="down"),
            tap("vss", name="ground2"),
            gaps=second,
        ),
        frame("compensation", *compensation, gaps=(1200,)),
        gaps=gaps,
        align="top" if top else "bottom",
    )
    return layout, native


class FreeGapsTest(unittest.TestCase):
    def test_frames_are_placed_again_by_the_rules_at_their_new_heights(
        self,
    ) -> None:
        # WIDE's second stage, as placed first, faces only the capacitor,
        # whose clearance keeps it from the compensation's envelope less
        # far than the routing needs there, O's via right of the second
        # stage's ground rail as the picture draws it (`_RIGHT_OF_THE_RAIL`); widened, its lower rows face
        # the wide resistor below the capacitor, which the rules keep
        # further from them. The solve stands the frames apart by the rules
        # at those heights, further apart than the room of the rows as
        # placed: none broken. On sky130A the block's nets keep single
        # cuts, as the subject is the frames' placement, not the cuts:
        # there the second stage's rows, their gates' heads two cuts tall,
        # face the resistor as placed first, and with the heads alone of
        # one cut, the rules set the gap, which a grid step nearer breaks;
        # on gf180mcuD, the routing between the frames, wider.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                single = _NETS if pdk == "sky130A" else ()
                layout, native = _placed("wide", pdk, single=single, drawn=True)
                expansion = _expanded("wide", pdk, native=native)
                found = room(
                    layout.snapshot(),
                    expansion.graph,
                    native.pins,
                    objects_of(native),
                )
                assert found is not None
                after = draw(layout, expansion, native).native
                (_, before), _ = _gaps(native)
                (_, gap), _ = _gaps(after)
                self.assertLess(found.frames[1].least, gap)
                self.assertLess(before, gap)
                tech = layout.tech
                left = [_frame(after, "first"), _frame(after, "second")]
                self.assertEqual(
                    facing.clearance(tech, left, _frame(after, "compensation")),
                    0,
                )
                nearer = _frame(after, "compensation", -tech.grid)
                self.assertEqual(
                    facing.clearance(tech, left, nearer) > 0, pdk == "sky130A"
                )

                def faces(placed: NativeRows) -> bool:
                    # The second stage's lowest row within the resistor's
                    # clearance of its envelope, across y.
                    rows = {r.declaration.name: r for r in placed.rows}
                    resistor = rows["rz"]
                    lowest = rows["ground2"].envelope
                    return lowest.y0 < resistor.envelope.y1 + resistor.clearance

                self.assertFalse(faces(native))
                self.assertTrue(faces(after))

    def test_a_frames_room_holds_gaps_of_a_frame_equal(self) -> None:
        # WIDE's room for the rows as placed, of two gaps of one frame that
        # it gives apart, and with those two held equal (`alike`, as draw
        # states a frame's gaps that a declaration keeps images): equal, and
        # the gaps between the frames still found.
        layout, native = _placed("wide", "gf180mcuD")
        expansion = _expanded("wide", "gf180mcuD", native=native)
        given = (
            layout.snapshot(),
            expansion.graph,
            native.pins,
            objects_of(native),
        )
        alone = room(*given)
        assert alone is not None and alone.gaps is not None
        apart = [
            (i, j)
            for i, a in enumerate(alone.gaps)
            for j, b in enumerate(alone.gaps)
            if i < j and a.frame == b.frame and a.free and b.free and a.least != b.least
        ]
        self.assertTrue(apart)
        i, j = apart[0]
        gaps = [(g.upper, g.lower) for g in (alone.gaps[i], alone.gaps[j])]
        layout.state(alike(*gaps, why="the test's subject"))
        held = room(layout.snapshot(), *given[1:])
        assert held is not None and held.gaps is not None
        self.assertEqual(held.gaps[i].least, held.gaps[j].least)
        self.assertEqual(len(held.frames), len(alone.frames))

    def test_gaps_held_equal_are_each_of_one_frame(self) -> None:
        # The last row of WIDE's first frame and the first of its second
        # stand next to each other in the rows' order, but no gap of one
        # frame is between them.
        layout, native = _placed("wide", "gf180mcuD")
        first, second = native.frames[:2]
        last = [r for r in native.rows if r.frame == first.name][-1]
        top = next(r for r in native.rows if r.frame == second.name)
        upper, lower = native.adjacent[0]
        gap = (native.rows[upper].declaration.name, native.rows[lower].declaration.name)
        across = (last.declaration.name, top.declaration.name)
        with self.assertRaisesRegex(
            LayoutError, "aren't two adjacent rows of one frame"
        ):
            layout.state(alike(gap, across, why="the test's subject"))

    def test_named_rows_are_held_as_the_bottom_rows_are(self) -> None:
        # PAIRS's frames aligned at their taps' rails, each its frame's
        # bottom row and as tall as the other, draw as aligned at their
        # bottoms: the room holds the named rows where they stand, as it
        # holds the bottom rows, and widens the gaps above them.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawn = []
                for align in ("bottom", ("ground", "ground2")):
                    loaded = pdks.load(pdk)
                    layout = Layout(MIRRORED.block(loaded), loaded)
                    native = frame_cases._pairs(layout, align=align)
                    expansion = expand(
                        parse(MIRRORED.texts[pdk]),
                        native,
                        name="pairs",
                        symmetry=MIRRORED.symmetry,
                    )
                    after = draw(layout, expansion, native).native
                    layout.finish()
                    self.assertNotEqual(_gaps(after), _gaps(native))
                    drawn.append(
                        sorted(
                            (s.layer, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1, s.net)
                            for s in layout.cell.shapes
                        )
                    )
                self.assertEqual(drawn[0], drawn[1])

    def test_a_pinned_gap_between_frames_holds(self) -> None:
        # Pinned, a gap is the stated least, or what the rules at the
        # frames' heights ask, while the free ones widen: TOP's stages 2000
        # nm apart at least, which the wells make 2260 on gf180mcuD, and the
        # compensation as far as the routing needs. And at composition.md's
        # step 5's pinned gaps (frame_cases.PINNED), the frames and their
        # rows draw as they did (PINNED).
        layout, native = _placed("top", "gf180mcuD", gaps=(2000, auto))
        self.assertEqual(native.frames_free, (False, True))
        drawn = draw(layout, _expanded(native=native), native)
        self.assertEqual(_gaps(drawn.native)[0], (2260, 2105))
        for (name, pdk), pinned in PINNED.items():
            with self.subTest(name=name, pdk=pdk):
                layout, native = _placed(name, pdk, gaps=frame_cases.PINNED)
                self.assertEqual(native.frames_free, (False, False))
                drawn = draw(layout, _expanded(name, pdk, native=native), native)
                self.assertEqual(_gaps(drawn.native), pinned)

    def test_a_pinned_gap_off_the_grid_draws_where_placement_snaps_it(
        self,
    ) -> None:
        # TOP's stages pinned 2501 nm apart on a 5 nm grid, more than the
        # rules ask there: placement snaps the second's offset up, 2505 nm,
        # and the solve holds that one distance as the pinned gap's least and
        # its stated alternative, where each rounded alone asked at least
        # 2505 and at most 2500 nm.
        layout, native = _placed("top", "gf180mcuD", gaps=(2501, auto))
        self.assertEqual(_gaps(native)[0][0], 2505)
        drawn = draw(layout, _expanded(native=native), native)
        self.assertEqual(_gaps(drawn.native)[0][0], 2505)

    def test_frames_are_placed_again_with_a_gap_between_them_each(self) -> None:
        # Placed again, every gap between frames has its least, so that
        # none that the lowering may widen stands nearer than the room
        # found: refused without them.
        layout, native = _placed()
        _, rows = _gaps(native)
        with self.assertRaisesRegex(
            LayoutError,
            "the frames are placed again with 0 gaps between them, where they have 2",
        ):
            layout._widened(rows)

    def test_the_error_names_only_the_pinned_gaps_that_need_room(self) -> None:
        # WIDE's second gap pinned too narrow for O's via right of the
        # second stage's ground rail (`_RIGHT_OF_THE_RAIL`), the first free:
        # the room
        # holds the pinned gap, so draw can't widen it, and the error names
        # it, pinned, beside the free one, which it would widen.
        layout, native = _placed("wide", "gf180mcuD", gaps=(auto, 0), drawn=True)
        with self.assertRaises(ConstraintError) as caught:
            draw(layout, _expanded("wide", native=native), native)
        room = caught.exception.room
        assert room is not None and room.gaps is not None
        self.assertFalse(room.widens)
        self.assertEqual([g.free for g in room.frames], [True, False])
        message = str(caught.exception)
        self.assertRegex(
            message, r"frames second to compensation \d+ nm \(placed 0, pinned\)"
        )
        self.assertNotRegex(
            message, r"frames first to second \d+ nm \(placed \d+, pinned\)"
        )

    def test_a_matched_group_across_a_derived_gap_between_frames(self) -> None:
        # Its members in unequal shares either side of a gap between frames
        # that the lowering derives, whose widening would move their
        # centroids apart: refused, as across a derived gap between rows,
        # here pinned; pinned, with every gap that moves it, the gap between
        # frames holds them.
        layout, native = _matched("top", (625, 665, 625), (auto, auto))
        with self.assertRaisesRegex(
            PictureError,
            "MN1/MN2 stand on both sides of the gap between frames first and "
            "second in unequal shares, and the lowering derives that gap, which "
            r"could move the members' centroids apart: state as numbers the gaps "
            r"that move it \(frames first to second\)",
        ):
            _check_mirrored_rows(layout, _expanded(native=native), native)
        layout, native = _matched("top", (625, 665, 625), (2000, auto))
        _check_mirrored_rows(layout, _expanded(native=native), native)

    def test_a_matched_group_across_a_pinned_gap_that_the_rules_move(
        self,
    ) -> None:
        # Pinned, a gap between frames is what the rules between them ask at
        # their heights, where that is more than stated: frames aligned at
        # their bottoms, gaps (0, 0) between them, and the gaps above the
        # NMOS rows derived. Widened, the second stage's rows put its well
        # beside the first stage's rows where nothing faced, and the frames
        # placed again stand 1.4 um nearer, moving MN2 towards MN1, which a
        # group of the two refuses, naming the gaps that move it.
        free = (auto, auto, 625)
        layout, native = _matched("bottom", free, (0, 0), second=free)
        with self.assertRaisesRegex(
            PictureError,
            "MN1/MN2 stand on both sides of the gap between frames first and "
            "second in unequal shares, and the rules between the frames set that "
            "pinned gap again at the heights where the lowering places them, "
            "which could move the members' centroids apart: state as numbers the "
            r"gaps that move it \(power to load, load to input, power2 to "
            r"source, source to driver\)",
        ):
            _check_mirrored_rows(layout, _expanded("bottom", native=native), native)
        (before, _), rows = _gaps(native)
        widened = [*rows[:4], rows[4] + 4000, *rows[5:]]
        # Placed again at the gaps that the rules ask at the new heights,
        # where the lowering's solve puts them; refused at those as placed.
        with self.assertRaisesRegex(
            LayoutError, "placed again 0 nm apart, .* ask exactly 760 nm"
        ):
            layout._widened(widened, [0, 0])
        again = layout._widened(widened, [760, 1580])
        (after, _), _ = _gaps(again)
        self.assertEqual((before, after), (2160, 760))

        def mn2(placed: NativeRows) -> int:
            driver = next(r for r in placed.rows if r.declaration.name == "driver")
            return driver.active.x0

        self.assertEqual(mn2(native) - mn2(again), 1400)

    def test_a_gap_between_a_frames_rows_moves_those_away_from_its_aligned_row(
        self,
    ) -> None:
        # The first frame's top gap derived: for frames aligned at their tops
        # it moves the rows below it, MN1's among them, against the second
        # frame's, MN2's, which a group of the two refuses; for frames
        # aligned at their bottoms, it moves the row above it, a tap, which
        # the check across the rows passes, and the one across the frames
        # refuses, as the rules may set the pinned gap between them again.
        # Its bottom gap derived, for frames aligned at their bottoms, moves
        # MN1 up against MN2, which the check across the rows refuses.
        for align, first, refused in (
            ("top", (auto, 665, 625), "derives the gap power to load"),
            ("bottom", (auto, 665, 625), "set that pinned gap again"),
            ("bottom", (625, 665, auto), "derives the gap input to ground"),
        ):
            with self.subTest(align=align, first=first):
                layout, native = _matched(align, first, (2000, 2500))
                expansion = _expanded(align, native=native)
                with self.assertRaisesRegex(PictureError, refused):
                    _check_mirrored_rows(layout, expansion, native)


# How many edits of each fixture's picture the edit tools take, on each
# PDK (WIDE draws TOP's): every one keeps the routing, as in every other
# picture. SKY130's BOTTOM draws the capacitor's run over vss's column,
# where gf180mcuD's crossing shows both, and takes an edit fewer.
EDITS = {
    ("top", "gf180mcuD"): """
TOP
  TOP: 135 same
    moves and swaps: 38 same
""",
    ("top", "sky130A"): """
TOP
  TOP: 135 same
    moves and swaps: 38 same
""",
    ("bottom", "gf180mcuD"): """
BOTTOM
  BOTTOM: 150 same
    moves and swaps: 14 same
""",
    ("bottom", "sky130A"): """
BOTTOM
  BOTTOM: 149 same
    moves and swaps: 14 same
""",
}


class EditTest(unittest.TestCase):
    def test_every_accepted_edit_keeps_the_routing(self) -> None:
        for pdk in _PDKS:
            for name in ("top", "bottom"):
                case = CASES[name]
                with self.subTest(pdk=pdk, name=name):
                    _, native = _placed(name, pdk)

                    def expanded(
                        picture: Picture,
                        symmetry: Sequence[Symmetry],
                        native: NativeRows = native,
                        name: str = name,
                    ) -> Expansion:
                        return expand(picture, native, name=name, symmetry=symmetry)

                    composition = Composition((name.upper(),))
                    outcomes = edit_outcomes(
                        [Source(name.upper(), case.texts[pdk])],
                        composition,
                        expanded,
                    )
                    self.assertEqual(
                        summary(composition, outcomes),
                        EDITS[(name, pdk)].lstrip("\n"),
                    )

    def test_a_column_stays_in_its_frames_columns(self) -> None:
        # Moved into another frame's columns, or swapped with one there, a
        # column would be related to that frame's rows left to right only.
        text = CASES["top"].texts["gf180mcuD"]
        moved = (
            "would move from one frame's columns, or a gap between two, to another's"
        )
        with self.assertRaisesRegex(PictureError, moved):
            move_column(text, "B", "W")
        with self.assertRaisesRegex(PictureError, moved):
            swap_columns(text, "X", "O")

    def test_explain_shows_the_frames_rows(self) -> None:
        text = _expanded().explain("gf180mcuD")
        for name in ("power", "power2", "cc", "rz"):
            self.assertIn(name, text)


if __name__ == "__main__":
    unittest.main()
