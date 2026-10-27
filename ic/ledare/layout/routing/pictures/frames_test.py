"""Frames side by side in a picture (pictures.md, "Frames side by side"):
one picture of them all, the margin a field per frame, each row's rail its
own; what the expansion makes of the frames' rows, labels and orders;
the lowering on frames side by side, every row's x kept within its frame
and the room between frames in its error; and every edit of the
fixtures' pictures (frame_cases.py)."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence

from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    clear,
    row,
    tap,
)
from ic.ledare.layout.routing.metric import ConstraintError
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    frame_cases,
    mirror_x,
    parse,
)
from ic.ledare.layout.routing.pictures.editing import move_column, swap_columns
from ic.ledare.layout.routing.pictures.frame_cases import CASES, two_stages
from ic.ledare.layout.routing.pictures.naming import Names
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    edit_outcomes,
    summary,
)
from ic.ledare.pdk import pdk as pdks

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
            redrawn(3, "║ [            ]", "║  [           ]"): "mid2: brackets move "
            "between lines",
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
        with self.assertRaisesRegex(
            PictureError, "the margin's field 2 names no row: each frame starts a row"
        ):
            parse("a, , c   [   ]   [   ]")

    def test_frames_stand_left_to_right_apart(self) -> None:
        # The second frame's rows reaching into the first's columns.
        text = """
        top, top2   [──── vdd ────]
                         [─── @vdd ───]
        """
        with self.assertRaisesRegex(PictureError, "brackets move between lines"):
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
def _placed(
    name: str = "top", pdk: str = "gf180mcuD", gaps: Sequence[int] | None = None
) -> tuple[Layout, NativeRows]:
    loaded = pdks.load(pdk)
    layout = Layout(two_stages(loaded), loaded)
    if gaps is None:
        return layout, CASES[name].place(layout)
    return layout, frame_cases.PLACES[name](layout, list(gaps))


def _expanded(
    name: str = "top",
    pdk: str = "gf180mcuD",
    text: str | None = None,
    symmetry: Sequence[Symmetry] = (),
) -> Expansion:
    _, native = _placed(name, pdk)
    picture = parse(CASES[name].texts[pdk] if text is None else text)
    return expand(picture, native, name=name, symmetry=symmetry)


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

    def test_symmetry_declarations_wait_for_frame(self) -> None:
        with self.assertRaisesRegex(
            PictureError,
            "a picture of frames side by side takes no symmetry declarations",
        ):
            _expanded(symmetry=[mirror_x(X="B")])

    def test_what_stands_in_two_frames_is_related_left_to_right(self) -> None:
        # The first stage's input's access and the via on the resistor's
        # terminal a, in the compensation's columns, on lines far apart.
        expansion = _expanded()
        order = expansion.relate("input.inp.gate.access.via", "via.O+9.rz+1")
        assert order is not None
        self.assertEqual(
            (order.direction, order.items),
            ("left_to_right", ("input.inp.gate.access.via", "via.O+9.rz+1")),
        )
        # Within one frame, by line.
        order = expansion.relate(
            "load.bias.gate.access.via", "input.inp.gate.access.via"
        )
        assert order is not None
        self.assertEqual(order.direction, "bottom_to_top")


class LowerTest(unittest.TestCase):
    def test_every_rows_x_is_kept_within_its_frame(self) -> None:
        # The fixtures widen their frames' rows: each frame is placed again,
        # its rows' x within it as placed, the frames aligned and as far
        # apart as stated or as the rules ask, and what lands on a row
        # moves with it.
        for name in CASES:
            for pdk in _PDKS:
                with self.subTest(name=name, pdk=pdk):
                    layout, native = _placed(name, pdk)
                    drawn = draw(layout, _expanded(name, pdk), native)
                    after = drawn.native
                    self.assertIsNot(after, native)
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
                    aligned = {
                        after.rows[
                            [r.declaration.name for r in after.rows].index(
                                f.rows[0 if name == "top" else -1]
                            )
                        ].envelope.y1
                        if name == "top"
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
                        self.assertGreaterEqual(b.x0 - a.x1, gap)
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

    def test_the_error_gives_the_room_between_the_frames(self) -> None:
        # The second gap pinned too narrow for out's column beside the
        # capacitor's plate: the error names that gap, pinned, beside the
        # rows' gaps that the routing needs, and says how to state them.
        layout, native = _placed("top", "gf180mcuD", gaps=(2000, 1000))
        with self.assertRaises(ConstraintError) as caught:
            draw(layout, _expanded("top", "gf180mcuD"), native)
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
        # Stated so, the frames hold the routing.
        stated = [g.least for g in room.frames]
        layout, native = _placed("top", "gf180mcuD", gaps=stated)
        draw(layout, _expanded("top", "gf180mcuD"), native)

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
        with self.assertRaisesRegex(LayoutError, "draws one set of rows per cell"):
            CASES["top"].place(layout)


# How many edits of each fixture's picture the edit tools take, on each
# PDK: but for one, every one keeps the routing, as in every other picture.
# Inserting a column between the resistor's bracket and its tap's rail's m1
# taken on beyond it, in TOP, breaks the rail there, which the tool doesn't
# grow, as for the chain of terminals_test and a tap row's rail drawn
# beyond its bracket. SKY130's BOTTOM draws the capacitor's run over vss's
# column, where gf180mcuD's crossing shows both, and takes an edit fewer.
EDITS = {
    ("top", "gf180mcuD"): """
TOP
  TOP: 132 same, 1 error
    moves and swaps: 37 same
""",
    ("top", "sky130A"): """
TOP
  TOP: 132 same, 1 error
    moves and swaps: 37 same
""",
    ("bottom", "gf180mcuD"): """
BOTTOM
  BOTTOM: 142 same
    moves and swaps: 13 same
""",
    ("bottom", "sky130A"): """
BOTTOM
  BOTTOM: 141 same
    moves and swaps: 13 same
""",
}


class EditTest(unittest.TestCase):
    def test_every_accepted_edit_keeps_the_routing(self) -> None:
        for pdk in _PDKS:
            for name, case in CASES.items():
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
