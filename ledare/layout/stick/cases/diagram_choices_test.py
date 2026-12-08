# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the stick cases' lowerings chose, in their diagrams' names, as the
drawing program writes them (`draw --choices`;
proposals/done/stick_blocks.md, 6e), each record the lowering's own, field for
field (`Layout.lowered_choices`), and every name in it placed at a whole
piece of the text that writes a label of the name's, at the line and the
column where it starts, each found from the text alone
(ledare/layout/stick/choices_testing.py):

- frames_top's frames have labels: its gaps between them are given as
  `exact_gap(first, second, ...)` and `exact_gap(second, compensation,
  ...)`, each frame at its definition, `first := frame(...)`, over its
  lines, which, written in its copy in the stead of its statements of
  them, draw the same cell, each gap then stated at its nm;
- frames_level's have none: each frame is given by its definition's
  place, and each gap's statement with `<label>` in the stead of each
  frame's label, none by a band's; once the frames are labelled there and
  the statements written with those labels, they draw the same cell;
- frames_level with Unicode labels, `γ` its x column's, `ξ` a labelled
  join's: each join written with its room's `cuts`, at its place, its
  column in characters;
- the lowerings that take sides, the dummy switches' stepped case on
  sky130A and the widths' layers case on gf180mcuD: each side with its via
  placed and its item placed, or named as the existing geometry that no
  object holds, some of them at the snippet of their joins.

Usage: diagram_choices_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import re
import sys
import tempfile
from pathlib import Path

from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.derived_gaps import unlike
from ledare.layout.routing.lowering.messages import choices_message
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.choices_pb2 import DiagramChoices
from ledare.layout.stick.choices_testing import (
    ChoicesChecks,
    calls,
    definition,
    occurrence,
)
from ledare.layout.stick.diagram_choices import EXISTING, LABEL
from third_party.python import sharded_unittest

# The PDK that the frames' cases are drawn on.
_PDK = "gf180mcuD"

# What `unlike` says of two libraries that differ only in what the
# statements written back record of them, not in what they draw.
_SAME = "no shape, pin or placement differs, other data does"

# frames_top's statements of its gaps between frames, which hold where its
# parameters pin them (`when = pinned`), and which the choices' statements
# take the place of in its copy, with the formula that only they read,
# which the front end refuses where nothing reads it.
_PINNED = (
    "        exact_gap(first, second, 2000, when = pinned),\n"
    "        exact_gap(second, compensation, 2500, when = pinned),\n"
)
_FORMULA = "pinned = p().pinned\n"


def _choices(drawing: diagram_drawer.DrawnLayout) -> DiagramChoices:
    """The single block's choices as the drawing program wrote them."""
    (found,) = drawing.choices
    return found


class _Checks(ChoicesChecks):
    def assert_reported(self, drawing: diagram_drawer.DrawnLayout, text: str) -> None:
        """`drawing`'s choices the lowering's own records, field for field,
        each name in them placed in `text`, its diagram."""
        found = _choices(drawing)
        reported = choices_message(drawing.lowered.choices)
        self.assertEqual([r.taken for r in found.rooms], list(reported.rooms))
        self.assertEqual([o.taken for o in found.orders], list(reported.orders))
        self.assertEqual([s.taken for s in found.sides], list(reported.sides))
        self.assertEqual([g.taken for g in found.gaps], list(reported.gaps))
        self.assertEqual([g.taken for g in found.frame_gaps], list(reported.frame_gaps))
        self.assert_placed(found, text)

    def assert_same_cell(
        self, a: diagram_drawer.DrawnLayout, b: diagram_drawer.DrawnLayout
    ) -> None:
        """`a` and `b` draw the same cell, its shapes, pins and placements."""
        x, y = a.library, b.library
        if x != y:
            self.assertEqual(unlike(x, y), _SAME)

    def assert_gaps_stated(
        self, again: diagram_drawer.DrawnLayout, found: DiagramChoices
    ) -> None:
        """`again`'s gaps between frames are `found`'s, each stated at its
        nm."""
        self.assertEqual(
            [(g.taken.stated.nm, g.taken.nm) for g in _choices(again).frame_gaps],
            [(g.taken.nm, g.taken.nm) for g in found.frame_gaps],
        )


class FramesTest(_Checks):
    def test_labelled_frames_gaps_are_stated_by_their_labels(self) -> None:
        fixture = fixture_goldens.case("frames", "top gaps=auto")
        drawing = fixture.drawn(_PDK)
        text = fixture_goldens.diagram_text("frames_top.stk")
        self.assert_reported(drawing, text)
        found = _choices(drawing)
        statements = [g.statement for g in found.frame_gaps]
        self.assertEqual(
            [s.rpartition(", ")[0] for s in statements],
            ["exact_gap(first, second", "exact_gap(second, compensation"],
        )
        # Each frame at its definition, `label := frame(...)`, over its
        # lines.
        for gap, (left, right) in zip(
            found.frame_gaps, (("first", "second"), ("second", "compensation"))
        ):
            self.assert_at(gap.left, definition(text, left), left)
            self.assert_at(gap.right, definition(text, right), right)
        self.assertEqual((text.count(_PINNED), text.count(_FORMULA)), (1, 1))
        stated = "".join(f"        {s},\n" for s in statements)
        copy = text.replace(_PINNED, stated).replace(_FORMULA, "")
        with tempfile.TemporaryDirectory() as directory:
            name = fixture_goldens.written(
                "frames_top_stated.stk", copy, Path(directory)
            )
            again = fixture.with_diagram(name).drawn(_PDK)
        self.assert_same_cell(drawing, again)
        self.assert_gaps_stated(again, found)

    def test_unlabelled_frames_are_named_by_their_places(self) -> None:
        fixture = fixture_goldens.case("frames", "level gaps=auto")
        drawing = fixture.drawn(_PDK)
        text = fixture_goldens.diagram_text("frames_level.stk")
        self.assert_reported(drawing, text)
        found = _choices(drawing)
        self.assertEqual(len(found.frame_gaps), 2)
        # Each frame at its definition, `frame(...)`, which no label
        # starts, left to right as written, and each statement by `<label>`
        # alone, never a band's.
        written = calls(text, "frame")
        self.assertEqual(len(written), 3)
        frames: dict[int, str] = {}
        for k, gap in enumerate(found.frame_gaps):
            self.assert_at(gap.left, written[k])
            self.assert_at(gap.right, written[k + 1])
            for frame in (gap.left, gap.right):
                self.assertIn("without a label", frame.what)
                frames.setdefault(frame.start, f"f{len(frames) + 1}")
            self.assertEqual(
                gap.statement, f"exact_gap({LABEL}, {LABEL}, {gap.taken.nm})"
            )
        # Labelled there, and the statements written with those labels.
        data = text.encode()
        for start, label in sorted(frames.items(), reverse=True):
            data = data[:start] + f"{label} := ".encode() + data[start:]
        stated = "".join(
            f"        exact_gap({frames[g.left.start]}, {frames[g.right.start]}, "
            f"{g.taken.nm}),\n"
            for g in found.frame_gaps
        )
        marker = b"    statements = [\n"
        self.assertEqual(data.count(marker), 1)
        labelled = data.replace(marker, marker + stated.encode()).decode()
        with tempfile.TemporaryDirectory() as directory:
            name = fixture_goldens.written(
                "frames_level_labelled.stk", labelled, Path(directory)
            )
            again = fixture.with_diagram(name).drawn(_PDK)
        self.assert_same_cell(drawing, again)
        self.assert_gaps_stated(again, found)
        self.assertEqual(
            [g.statement for g in _choices(again).frame_gaps],
            [
                f"exact_gap({frames[g.left.start]}, {frames[g.right.start]}, "
                f"{g.taken.nm})"
                for g in found.frame_gaps
            ],
        )


class UnicodeLabelsTest(_Checks):
    def test_a_unicode_label_keeps_its_join_and_its_place(self) -> None:
        # frames_level with its x column labelled `γ`, the via that joins it
        # to the input's wire `ξ` and that wire's track `τ_input`, as Stick's
        # labels are Python identifiers: the column's bare label in the
        # load's wire's list and the labelled join `ξ := via(γ)` each give
        # their join written with their room's `cuts`, each at its place,
        # the second's column in characters past `τ`, one character of two
        # bytes.
        text = fixture_goldens.diagram_text("frames_level.stk")
        for old, new in (("x_col", "γ"), ("x_in", "ξ"), ("t_x_input", "τ_input")):
            self.assertTrue(re.search(rf"\b{old}\b", text), old)
            text = re.sub(rf"\b{old}\b", new, text)
        with tempfile.TemporaryDirectory() as directory:
            name = fixture_goldens.written(
                "frames_level_unicode.stk", text, Path(directory)
            )
            drawing = (
                fixture_goldens.case("frames", "level gaps=auto")
                .with_diagram(name)
                .drawn(_PDK)
            )
        self.assert_reported(drawing, text)
        joins = {
            (j.via.start, j.via.end): (j, r)
            for r in _choices(drawing).rooms
            for j in r.vias
        }
        bare = occurrence(text, 17, "γ")
        labelled = occurrence(text, 22, "ξ := via(γ)")
        for at, written in ((bare, "via(γ, {})"), (labelled, "ξ := via(γ, {})")):
            join, room = joins[at.start, at.end]
            self.assert_at(join.via, at)
            self.assertEqual(join.join, written.format(room.cuts))
        line = text.encode().split(b"\n")[21]
        self.assertEqual(line.index("ξ".encode()) + 1, labelled.column + 1)


class SidesTest(_Checks):
    def test_each_side_is_given_by_its_via_and_its_item(self) -> None:
        # Of each case, some of its sides' vias and items at their joins,
        # each its line and the snippet that its place covers there: a
        # gate strap's via at its `gate(...)` join, a contact's at its
        # `contacts(...)`, and a column's landing at its label in the list.
        for family, name, pdk, diagram_name, pinned in (
            (
                "dummy_switches",
                "stepped",
                "sky130A",
                "dummy_switches.stk",
                {
                    "t_clk.clkb/sw.clkb.gate.1.via": (20, 'gate(sw, "clkb")'),
                    "t_clk.clk/sw.clk.gate.0.via": (21, 'gate(sw, "clk")'),
                    "clk_pin@t_clk": (21, "clk_pin"),
                },
            ),
            # `widths layers` (rather than `widths square`, whose pad sides on
            # gf180mcuD are all algebraically dominated by open_orders choices)
            # exercises remaining non-dominated contact and column-landing sides.
            (
                "widths",
                "layers",
                "gf180mcuD",
                "widths_layers.stk",
                {
                    "t_out.out/sw.out.sd.1.via": (20, 'contacts(sw, "out")'),
                    "t_out.out/sw.out.sd.8.via": (20, 'contacts(sw, "out")'),
                    "vss_pin@taps": (21, "vss_pin"),
                },
            ),
        ):
            with self.subTest(case=f"{family} {name} on {pdk}"):
                drawing = fixture_goldens.case(family, name).drawn(pdk)
                text = fixture_goldens.diagram_text(diagram_name)
                self.assert_reported(drawing, text)
                sides = _choices(drawing).sides
                self.assertTrue(sides)
                named = {p.name: p for s in sides for p in (s.via, s.other)}
                for item, (line, snippet) in pinned.items():
                    self.assert_at(named[item], occurrence(text, line, snippet), item)
                for side in sides:
                    self.assertGreater(side.via.line, 0, side)
                    if side.taken.other == EXISTING:
                        self.assertEqual(
                            (side.other.name, side.other.line), (EXISTING, 0)
                        )
                    else:
                        self.assertGreater(side.other.line, 0, side)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
