"""Reading pictures, and writing their kept Unicode form."""

import re
import unittest

from ic.ledare.layout.routing.pictures import (
    Picture,
    PictureError,
    mirror_x,
    overlay,
    parse,
    stack,
)
from ic.ledare.layout.routing.pictures.expansion import annotation_owner, attachments
from ic.ledare.layout.routing.pictures.picture import Label, Run, collectors

WRITTEN = """
                  A
top  [ x.sd ^ ----*      ]  # a row
                  |
      y.sd v -----+---*
                  |   |
                  *-3-*
bot  [ ===== vss ======= ]
"""

KEPT = """
                  A
top  [  x.sd↑ ━━━━•      ]  # a row
                  ║
       y.sd↓ ━━━━━║━━━•
                  ║   ║
                  ╚═══╝
bot  [ ───── vss ─────── ]
"""


def _run(run: Run) -> str:
    where = f"line {run.first[0]}" if run.horizontal else f"column {run.first[1]}"
    return f"{run.layer} run on {where} from {run.start} to {run.end}"


def _label(picture: Picture, label: Label) -> str:
    """A label by its text and line, and which of that line's labels it is:
    attaching its arrow doesn't change these."""
    on_line = [lb for lb in picture.labels if lb.line == label.line]
    return f"{label.text} on line {label.line} (#{on_line.index(label)})"


def _row(picture: Picture, label: Label) -> str:
    """The row a bundle label names, as the expansion finds it."""
    band = picture.band_of(label.line)
    if band is None and label.arrow == "up":
        band = next((b for b in picture.bands if b.lines[0] > label.line), None)
    if band is None and label.arrow == "down":
        band = next(
            (b for b in reversed(picture.bands) if b.lines[-1] < label.line), None
        )
    return band.name if band is not None else ""


def faced(picture: Picture) -> list[str]:
    """Which items face across lines, as the expansion's orders read them:
    each collector as the expansion groups it (picture.collectors), from its
    labels over the runs it draws; each other horizontal run, as far as the
    cells beyond its ends; each cell of a vertical run, each via and bend,
    and each line of a row's band. A pair faces where their columns
    overlap."""
    items: dict[str, tuple[int, int, int]] = {}
    collected: set[int] = set()
    for group in collectors(picture):
        name = " and ".join(sorted(_label(picture, x.label) for x in group.labels))
        items[f"collector of {name}"] = (group.labels[0].label.line, *group.columns)
        collected.update(run.index for run in group.reach)
    for run in picture.runs:
        if run.horizontal and run.index not in collected:
            items[_run(run)] = (run.first[0], run.first[1] - 1, run.last[1] + 1)
        elif not run.horizontal:
            for line, col in run.cells:
                items[f"{_run(run)}, line {line}"] = (line, col, col)
    for line, col in picture.nodes:
        items[f"joint at {(line, col)}"] = (line, col, col)
    for band in picture.bands:
        for line in band.lines:
            items[f"{band.name} on line {line}"] = (line, band.left, band.right)
    named = sorted(items.items())
    return [
        f"{a} faces {b}"
        for i, (a, (line, first, last)) in enumerate(named)
        for b, (line2, first2, last2) in named[i + 1 :]
        if line != line2 and first <= last2 and first2 <= last
    ]


def says(picture: Picture) -> list[str]:
    """What a picture says that attaching its arrows mustn't change: its runs,
    by layer, line or column and the joints at their ends (a run that grows a
    cell to keep touching a label is the same run), its labels, what each
    label touches, which annotation each port follows, which items face
    across lines, and each bundle's labels, left to right."""
    said = [_run(run) for run in picture.runs]
    said += [
        f"{lb.kind} {lb.text} {lb.arrow} on line {lb.line}" for lb in picture.labels
    ]
    for a in attachments(picture):
        what = _run(a.run) if a.run is not None else f"via {a.node}"
        said.append(f"{a.label.text} on line {a.label.line}, {a.side}: {what}")
    for port in (lb for lb in picture.labels if lb.kind == "port"):
        owner = annotation_owner(picture, port)
        said.append(f"{port.text} follows {owner.text if owner else None}")
    said += faced(picture)
    bundles: dict[str, list[Label]] = {}
    for label in picture.labels:
        if label.kind == "bundle":
            bundles.setdefault(f"{_row(picture, label)}.{label.text}", []).append(label)
    for bundle, labels in bundles.items():
        ordered = sorted(labels, key=lambda lb: (lb.start, lb.line))
        said.append(f"{bundle}: " + ", ".join(_label(picture, lb) for lb in ordered))
    return sorted(said)


class FormatTest(unittest.TestCase):
    def test_ascii_becomes_the_kept_form(self) -> None:
        self.assertEqual(parse(WRITTEN).formatted(), KEPT.lstrip("\n"))

    def test_the_kept_form_is_a_fixed_point(self) -> None:
        kept = parse(WRITTEN).formatted()
        self.assertEqual(parse(kept).formatted(), kept)

    def test_both_forms_read_the_same(self) -> None:
        written, kept = parse(WRITTEN), parse(KEPT)
        self.assertEqual(
            [(r.horizontal, r.layer, r.cells, r.start, r.end) for r in written.runs],
            [(r.horizontal, r.layer, r.cells, r.start, r.end) for r in kept.runs],
        )
        self.assertEqual(written.nodes, kept.nodes)
        self.assertEqual(says(written), says(kept))
        # The labels touch their runs on the right: the arrows keep their
        # columns, and the words move right.
        self.assertEqual(
            [(lb.text, lb.arrow, lb.line, lb.span[1]) for lb in written.labels],
            [(lb.text, lb.arrow, lb.line, lb.span[1]) for lb in kept.labels],
        )

    def test_rows_columns_and_crossings_are_read(self) -> None:
        picture = parse(KEPT)
        self.assertEqual([b.name for b in picture.bands], ["top", "bot"])
        self.assertEqual(picture.column("A"), 18)
        self.assertEqual(len(picture.crossings), 1)
        vias = [n for n in picture.nodes.values() if n.via]
        bends = [n for n in picture.nodes.values() if not n.via]
        self.assertEqual(sorted(n.cell for n in vias), [(0, 18), (2, 22)])
        self.assertEqual([n.layers for n in bends], [("m3",), ("m3",)])
        self.assertEqual(set(picture.rails.values()), {"vss"})

    def test_a_crossing_shows_both_lines_where_a_glyph_has_them(self) -> None:
        written = parse(
            "x [ a.sd ^ ---*   ]\n"
            "              1\n"
            "   b.sd ^ ---------- b.sd ^\n"
            "y [          c.sd   ]\n"
        )
        kept = written.formatted()
        self.assertEqual(
            kept,
            "x [  a.sd↑ ━━━•   ]\n"
            "              │\n"
            "    b.sd↑ ━━━━┿━━━━━ b.sd↑\n"
            "y [          c.sd   ]\n",
        )
        self.assertEqual(parse(kept).formatted(), kept)
        self.assertEqual(
            [(r.horizontal, r.layer, r.cells) for r in written.runs],
            [(r.horizontal, r.layer, r.cells) for r in parse(kept).runs],
        )

    def test_each_both_lines_glyph_reads_back(self) -> None:
        written = (
            "x [ a.sd ^ --*   ]\n"
            "             |\n"
            "  b.sd ^ ----+---- b.sd ^\n"
            "             |\n"
            "y [ c.sd v --*   ]\n"
        )
        for horizontal, vertical, glyph in (
            ("m1", "m2", "╂"),
            ("m3", "m1", "╪"),
            ("m1", "m3", "╫"),
        ):
            with self.subTest(glyph):
                picture = parse(written, horizontal=horizontal, vertical=vertical)
                kept = picture.formatted()
                self.assertEqual(kept.splitlines()[2][13], glyph)
                self.assertEqual(parse(kept).formatted(), kept)
                self.assertEqual(
                    [(r.horizontal, r.layer, r.cells) for r in picture.runs],
                    [(r.horizontal, r.layer, r.cells) for r in parse(kept).runs],
                )

    def test_a_run_with_no_other_cell_shows_its_own_line(self) -> None:
        # A both-lines glyph would leave the one-cell m4 jog without a layer.
        written = parse(
            "x [ a.sd ^ --*    ]\n"
            "             1\n"
            "  b.sd ^ ---*4*--- b.sd ^\n"
            "             1\n"
            "y [ c.sd v --*    ]\n"
        )
        kept = written.formatted()
        self.assertEqual(kept.splitlines()[2], "   b.sd↑ ━━━•┅•━━━ b.sd↑")
        self.assertEqual(parse(kept).formatted(), kept)
        crossing = {r.layer for r in parse(kept).runs if (2, 13) in r.cells}
        self.assertEqual(crossing, {"m1", "m4"})

    def test_brackets_and_ports_dont_show_a_runs_layer(self) -> None:
        # The run's other cells are a bracket, or a port's word: neither is
        # drawn in its layer, so the crossing shows the upper line.
        for line in ("x [ a.sd ^ -*]+*", "x [ a.sd ^ -*@p+* ]"):
            col = line.index("+")
            above = " " * col + "*\n" + " " * col + "|\n"
            below = " " * col + "|\n" + " " * col + "*\n"
            text = above + line + "\n" + below
            with self.subTest(line):
                kept = parse(text, horizontal="m4", vertical="m1").formatted()
                self.assertEqual(kept.splitlines()[2][col], "┅")
                self.assertEqual(parse(kept).formatted(), kept)
                layers = {r.layer for r in parse(kept).runs if (2, col) in r.cells}
                self.assertEqual(layers, {"m1", "m4"})

    def test_a_feed_past_a_rail_may_cross_a_column(self) -> None:
        col = 23
        above = " " * col + "*\n" + " " * col + "|\n"
        text = above + "t [ == vss ==*]--*-----+--*\n" + " " * col + "|\n"
        text += " " * col + "*\n"
        for horizontal, vertical in (("m2", "m3"), ("m4", "m1")):
            with self.subTest(horizontal=horizontal, vertical=vertical):
                kept = parse(text, horizontal=horizontal, vertical=vertical).formatted()
                self.assertEqual(parse(kept).formatted(), kept)

    def test_a_header_comment_is_kept(self) -> None:
        text = "     A  # the column\nx    *-*\n"
        self.assertEqual(parse(text).formatted(), "     A  # the column\nx    •━•\n")

    def test_a_header_names_only_columns_with_drawing(self) -> None:
        for text, col in (
            ("     A\nx       *-*\n", 6),
            ("             A\nx    *-*  # a comment\n", 14),
            ("          A\nx    *-*\n", 11),
            ("     A\nx\n", 6),
        ):
            with (
                self.subTest(text=text),
                self.assertRaisesRegex(
                    PictureError,
                    f"header column A, column {col}: no line draws in this column; "
                    "move the header letter over its drawing, or remove it",
                ),
            ):
                parse(text)

    def test_headers_may_name_ports_rails_and_stacked_columns(self) -> None:
        for text in (
            "        A\nx    *-@p\n",
            "      A\nt [======= vss =======]\n",
            "  A\nt [======= vss =======]\n",
            # A partial picture's header may name drawing in another part
            # of the stack: parse checks the combined picture.
            stack("     A\nx       *-*\n", "y    *-*\n"),
        ):
            with self.subTest(text=text):
                picture = parse(text)
                self.assertEqual(parse(picture.formatted()).header, picture.header)

        base = parse("     A\nx    *-------*\n")
        top = parse("       B\nx      *-4-*\n")
        self.assertEqual(overlay(base, top).header, base.header)

    def test_the_ruler_counts_as_messages_do(self) -> None:
        ruled = parse(WRITTEN).ruled().splitlines()
        self.assertEqual(ruled[0], "            1         2         3")
        self.assertTrue(ruled[1].startswith("   12345678901234567890"))
        self.assertEqual(ruled[2], "                     A")
        self.assertEqual(ruled[3], "1  top  [  x.sd↑ ━━━━•      ]  # a row")
        window = parse(WRITTEN).ruled((18, 22)).splitlines()
        self.assertEqual(window[1:4], ["   89012", "    A", "1  ━•"])

    def test_a_digit_sets_a_runs_layer(self) -> None:
        picture = parse(WRITTEN)
        lower = [r for r in picture.runs if r.horizontal and r.cells[0][0] == 4]
        self.assertEqual({r.layer for r in lower}, {"m3"})
        picture = parse(WRITTEN, horizontal="m4")
        top = [r for r in picture.runs if r.horizontal and r.cells[0][0] == 0]
        self.assertEqual({r.layer for r in top}, {"m4"})


class ArrowTest(unittest.TestCase):
    """The kept form writes a label's arrow against its word, and a label
    written with its arrow apart still touches what it touched."""

    def assert_attached(self, written: str, kept: str) -> None:
        self.assertEqual(parse(written).formatted(), kept)
        self.assertEqual(parse(kept).formatted(), kept)
        self.assertEqual(says(parse(written)), says(parse(kept)))

    def test_labels_on_both_sides_of_a_run_keep_touching_it(self) -> None:
        # Each keeps the column of its side that touches the run, one blank
        # away or none: the left label its arrow's, the right one its word's.
        self.assert_attached(
            "x [ a.sd ↑ ━━━━━━ a.sd ↑ ]\ny [ b.sd ↓━━━━━━━b.sd ↓ ]\n",
            "x [  a.sd↑ ━━━━━━ a.sd↑  ]\ny [  b.sd↓━━━━━━━b.sd↓  ]\n",
        )

    def test_ascii_arrows_are_kept_attached(self) -> None:
        # ^ and : may be written against the word or apart; v only apart,
        # since a.sdv reads as one word.
        self.assert_attached(
            "x [ a.sd^ ------ a.sd ^ ]\n"
            "y [ b.sd v ----- b.sd v ]\n"
            "       c.sd :\n"
            "       d.sd:\n",
            "x [ a.sd↑ ━━━━━━ a.sd↑  ]\n"
            "y [  b.sd↓ ━━━━━ b.sd↓  ]\n"
            "       c.sd↕\n"
            "       d.sd↕\n",
        )

    def test_attached_arrows_are_kept_as_written(self) -> None:
        for text in (
            "x [ a.sd↑━━━━•  ]\n",
            "x [ a.sd↑ ━━━━━━ a.sd↑ ]\n",
            "m [ vss.sd↓ @vss ]\n",
            "x       c.sd↕\n",
        ):
            with self.subTest(text):
                self.assertEqual(parse(text).formatted(), text)

    def test_an_annotation_keeps_its_port(self) -> None:
        # The port follows the arrow within two cells: the arrow stays.
        self.assert_attached("m [ vss.sd ↓ @vss ]\n", "m [  vss.sd↓ @vss ]\n")

    def test_a_run_grows_to_keep_touching(self) -> None:
        # A run and a via, each one blank away: the end that moves is the
        # one the run touches, and the run grows a cell to meet it, on
        # either side.
        for written, kept in (
            ("x  •━━━━ a.sd ↓ •━━━•\n", "x  •━━━━━ a.sd↓ •━━━•\n"),
            ("x  • a.sd ↓ ━━━•\n", "x  • a.sd↓ ━━━━•\n"),
        ):
            with self.subTest(written):
                self.assert_attached(written, kept)

    def test_a_word_stays_over_its_stubs(self) -> None:
        # The via touches the label on its right, but the word would leave a
        # stub's end below or above its first column, or cover one under the
        # blank after it: the arrow moves left instead, one blank from the
        # via.
        for column, above in ((4, False), (4, True), (8, False)):
            stub = " " * column + "│\n" + " " * column + "•\n"
            if above:
                stub = " " * column + "•\n" + " " * column + "│\n"
            row, kept = "r [ x.sd ↑•━━━• ]\n", "r [ x.sd↑ •━━━• ]\n"
            with self.subTest(column=column, above=above):
                if above:
                    self.assert_attached(stub + row, stub + kept)
                else:
                    self.assert_attached(row + stub, kept + stub)

    def test_a_stub_under_the_middle_of_the_word_stays_under_it(self) -> None:
        # Only the word's first column and the blank after it change.
        self.assert_attached(
            "r [ x.sd ↑ •━━• ]\n      │\n      •\n",
            "r [  x.sd↑ •━━• ]\n      │\n      •\n",
        )

    def test_a_bundles_labels_keep_their_order(self) -> None:
        # The lower label's word would start in the upper one's column, and
        # take the bundle's first contact from it: its arrow moves instead,
        # or, where that would leave its via, it is refused.
        self.assert_attached(
            "r [  x.sd↑ •  ]\n  [ x.sd ↑•   ]\n",
            "r [  x.sd↑ •  ]\n  [ x.sd↑ •   ]\n",
        )
        with self.assertRaisesRegex(
            PictureError, r"line 2, column 5: x\.sd ↑ can't be kept as x\.sd↑"
        ):
            parse("r [  x.sd↑•  ]\n  [ x.sd ↑ • ]\n")

    def test_a_collector_keeps_what_it_faces(self) -> None:
        # x.sd's collector reaches the via below its word's first column, and
        # would stop there if the word moved: the arrow moves instead, which
        # is within the collector, so the via below the arrow doesn't count.
        self.assert_attached(
            "p [      x.sd ↑━━•]\n  [ a.sd↑•    •   ]\n",
            "p [      x.sd↑ ━━•]\n  [ a.sd↑•    •   ]\n",
        )

    def test_a_label_without_a_collector_faces_nothing(self) -> None:
        # An access's label only lands on its via: the via below its word's
        # first column faces no item of it. Nor does a collector face the
        # rail straps' label above its word's first column.
        for written, kept in (
            (
                "r [ x.sd ↑ •  ]\n  [ •         ]\n",
                "r [  x.sd↑ •  ]\n  [ •         ]\n",
            ),
            (
                "p [ a.sd↓        ]\n  [     x.sd ↑━━•]\n",
                "p [ a.sd↓        ]\n  [      x.sd↑━━•]\n",
            ),
        ):
            with self.subTest(written):
                self.assert_attached(written, kept)

    def test_labels_of_one_text_in_other_rows_are_other_bundles(self) -> None:
        # x's word moves right, and the arrows of the join and of y's rail
        # straps move left, so that those come first in their column: but
        # each row's bundle has one label, and the join names neither row's.
        self.assert_attached(
            "x [ a.sd ↑ ━━•  ]\n    a.sd ↕\ny [ a.sd ↓      ]\n",
            "x [  a.sd↑ ━━•  ]\n    a.sd↕\ny [ a.sd↓       ]\n",
        )

    def test_labels_that_move_alike_keep_their_order(self) -> None:
        # Both words move right: each alone would pass the other, together
        # they keep their order.
        self.assert_attached(
            "r [ x.sd ↑━━•     ]\n  [ x.sd ↑━━━•    ]\n",
            "r [  x.sd↑━━•     ]\n  [  x.sd↑━━━•    ]\n",
        )

    def test_a_label_on_a_collectors_far_via_keeps_its_end(self) -> None:
        # The right x.sd touches only the via at the run's far end, but the
        # collector reaches as far as it, and over the via of out.sd above.
        # Its arrow would leave that column: its word moves instead.
        self.assert_attached(
            "r [           out.sd↑•     ]\n  [ x.sd↑ ━━━━━•x.sd ↑     ]\n",
            "r [           out.sd↑•     ]\n  [ x.sd↑ ━━━━━• x.sd↑     ]\n",
        )

    def test_a_label_keeps_facing_a_collectors_far_label(self) -> None:
        # x.sd's collector below ends at its far via's label, under the
        # first column of vdd.sd's word, which keeps it.
        self.assert_attached(
            "r [                 vdd.sd ↑━━• ]\n  [ x.sd↑ ━━━━━•x.sd↑           ]\n",
            "r [                 vdd.sd↑ ━━• ]\n  [ x.sd↑ ━━━━━•x.sd↑           ]\n",
        )

    def test_a_collector_keeps_facing_the_end_of_another_run(self) -> None:
        # The tail's collector ends at its run's last cell, under the first
        # column of x.sd's word, which keeps it.
        self.assert_attached(
            "pair   [               x.sd ↑━━• ]\n"
            "       [                         ]\n"
            "       [  tail.sd↑ ━━━━━•        ]\n",
            "pair   [               x.sd↑ ━━• ]\n"
            "       [                         ]\n"
            "       [  tail.sd↑ ━━━━━•        ]\n",
        )

    def test_a_collector_keeps_facing_a_column(self) -> None:
        # The column from the top edge to y.sd's stub stands over x.sd's
        # word's first column, which keeps it.
        self.assert_attached(
            "        ║\n        ║\nr [     y.sd       ]\ns [     x.sd ↑━━•   ]\n",
            "        ║\n        ║\nr [     y.sd       ]\ns [     x.sd↑ ━━•   ]\n",
        )

    def test_a_collector_keeps_facing_a_row(self) -> None:
        # x.sd's collector begins under p's right bracket.
        self.assert_attached(
            "p [ a.sd↑ ]\n          x.sd ↓━━•\n", "p [ a.sd↑ ]\n          x.sd↓ ━━•\n"
        )

    def test_a_collector_keeps_facing_another_collectors_label(self) -> None:
        # a.sd's arrow ends its collector over b.sd's word: the word moves
        # instead, and the run grows a cell to keep touching it.
        self.assert_attached(
            "x  •━━━ a.sd ↓\ny            b.sd↓━━•\n",
            "x  •━━━━ a.sd↓\ny            b.sd↓━━•\n",
        )

    def test_a_label_starting_in_a_later_ones_column_keeps_its_place(self) -> None:
        # The upper label comes first of the two, being on the earlier line:
        # its word would move past the lower one, so its arrow moves.
        self.assert_attached(
            "r [ x.sd ↑•     ]\n  [ x.sd↑       ]\n",
            "r [ x.sd↑ •     ]\n  [ x.sd↑       ]\n",
        )

    def test_labels_that_disagree_find_choices_together(self) -> None:
        # The upper label's arrow must move, and then the lower label's word
        # would tie with it: the lower label's arrow moves instead.
        self.assert_attached(
            "r [ • x.sd ↑     ]\n  [  x.sd ↑•     ]\n",
            "r [ • x.sd↑      ]\n  [  x.sd↑ •     ]\n",
        )

    def test_a_label_may_move_an_unmoved_collector_back_into_place(self) -> None:
        # q.sd's word must move right, off the end of j.sd's collector below,
        # which hasn't moved. Its second label can grow that collector's run
        # to meet it.
        self.assert_attached(
            "r [           q.sd ↑ •━━━━ q.sd↑   ]\n"
            "  [                                ]\n"
            "  [j.sd↑ ━━━━━━ j.sd ↑             ]\n",
            "r [            q.sd↑ •━━━━ q.sd↑   ]\n"
            "  [                                ]\n"
            "  [j.sd↑ ━━━━━━━ j.sd↑             ]\n",
        )

    def test_a_refusal_names_every_label_tried_and_what_it_changes(self) -> None:
        # x.sd ↑• would tie with the attached x.sd↑ above it, whichever end
        # moves but the arrow; moving its arrow, x.sd ↑ • below would tie
        # with it.
        with self.assertRaisesRegex(
            PictureError,
            r"line 3, column 9: x\.sd ↑ can't be kept as x\.sd↑: .*"
            r"x\.sd ↑ at line 3, column 9 would tie with x\.sd↑ at line 1, "
            r"column 10.*x\.sd ↑ at line 3, column 9 would tie with x\.sd ↑ "
            r"at line 5, column 8.*those of x\.sd ↑ at line 5, column 8; write "
            r"each attached",
        ):
            parse(
                "r [      x.sd↑     ]\n"
                "  [                ]\n"
                "  [     x.sd ↑•    ]\n"
                "  [                ]\n"
                "  [    x.sd ↑ •    ]\n"
            )

    def test_a_run_doesnt_grow_another_labels_collector_past_its_end(self) -> None:
        # x.g touches x.sd's run and a via, each one blank away: growing the
        # run would carry x.sd's collector over the via below it.
        with self.assertRaisesRegex(
            PictureError, r"line 1, column 16: x\.g ↓ can't be kept as x\.g↓"
        ):
            parse("r [ x.sd↑ ━━━━ x.g ↓ •  ]\n  [    out.sd↓•         ]\n")

    def test_a_comment_stays_two_spaces_after_a_moved_arrow(self) -> None:
        self.assert_attached("x  •━━━ a.sd ↓  # note\n", "x  •━━━ a.sd↓  # note\n")

    def test_a_label_that_cant_keep_what_it_touches_is_refused(self) -> None:
        # A via, or a port that follows the label, one blank away on each
        # side: neither side can move. It is shown as written.
        for text in ("x  • a.sd ↓ •\n", "x  • a.sd ↓ @p\n", "x  • a.sd v •\n"):
            with (
                self.subTest(text),
                self.assertRaisesRegex(
                    PictureError,
                    r"line 1, column 6: a\.sd [↓v] can't be kept as a\.sd↓: either "
                    "end moving would change what the label touches",
                ),
            ):
                parse(text)

    def test_an_ascii_down_arrow_is_written_apart(self) -> None:
        with self.assertRaisesRegex(
            PictureError,
            r"line 1, column 5: a\.sdv reads as one word: write a\.sd↓, or in "
            r"ASCII a\.sd v$",
        ):
            parse("x [ a.sdv ━━• ]\n")


class ErrorTest(unittest.TestCase):
    def assert_error(self, text: str, message: str) -> None:
        with self.assertRaisesRegex(PictureError, message):
            parse(text)

    def test_vias_must_not_touch(self) -> None:
        self.assert_error("x [ a.sd ^ --**-- b.sd ^ ]", "touch")

    def test_a_layer_cannot_cross_itself(self) -> None:
        text = "            2\nr [ a.sd ^ -+- b.sd ^ ]\n            2"
        self.assert_error(text, "crosses itself")

    def test_a_run_must_end_at_something(self) -> None:
        self.assert_error("x [ a.sd ^ ----   ]", "ends at nothing")

    def test_unknown_characters_are_located(self) -> None:
        self.assert_error("x [ a.sd ^ --&--* ]", r"line 1, column 14: unknown")

    def test_layer_digits_name_known_layers(self) -> None:
        self.assert_error("x [ a.sd ^ -7-* ]", "layer digits are 1, 2, 3, 4, 5")

    def test_a_run_may_not_cross_a_label(self) -> None:
        text = "                |\nx [ b.sd ^ -----@out---- c.sd ^ ]\n                |"
        self.assert_error(text, "a run crosses a label")

    def test_columns_are_named_once(self) -> None:
        self.assert_error("      A  A\nx [ a.sd ^ -*  ]", "names column A twice")

    def test_a_run_does_not_end_out_of_sight(self) -> None:
        # No glyph shows m3 under m4, so its end would look joined to the m4:
        # at either end, or both.
        for text in (
            "high *-*-*\n       |\nlow  *-+-*",
            "high *-+-*\n       |\nlow  *-*-*",
            "high *-+-*\n     | |\nlow  *-+-*",
        ):
            with (
                self.subTest(text),
                self.assertRaisesRegex(PictureError, "m3 ends hidden under m4"),
            ):
                parse(text, horizontal="m4")

    def test_a_both_lines_glyph_needs_runs_shown_elsewhere(self) -> None:
        text = (
            "x [  a.sd↑ ━━━━•   ]\n   b.sd↑ ━━━━━━┿━━━━ b.sd↑\ny [  c.sd↓ ━━━━•   ]\n"
        )
        self.assert_error(text, "a run through ┿ has no other cell")

    def test_a_column_across_a_rail_shows_its_own_line(self) -> None:
        text = (
            "x [ a.sd ^ --*      ]\n"
            "             |\n"
            "t [ == vss ==+===== ]\n"
            "             |\n"
            "y [ b.sd v --*      ]\n"
        )
        self.assert_error(text, "a column across a rail is drawn in its own line")

    def test_a_crossing_glyph_matches_its_layers(self) -> None:
        text = (
            "x [  a.sd↑ ━━━•   ]\n"
            "              ║\n"
            "    b.sd↑ ━━━━┿━━━━━ b.sd↑\n"
            "              ║\n"
            "y [  c.sd↓ ━━━•   ]\n"
        )
        self.assert_error(text, "m2 under m3 is drawn ║, not ┿")

    def test_a_net_named_after_a_terminal_keeps_its_dot(self) -> None:
        (label,) = parse("x [ M1.d.sd ^ --*  ]").labels
        self.assertEqual((label.net, label.terminal_kind), ("M1.d", "sd"))

    def test_a_diode_connection_is_sd_plus_g(self) -> None:
        (label,) = [lb for lb in parse("m [ iin.sd+g @iin ]").labels if lb.diode]
        self.assertEqual((label.net, label.arrow), ("iin", None))
        self.assert_error("m [ iin.sd↕g @iin ]", r"written net\.sd\+g")
        self.assert_error("m [ iin.sd:g @iin ]", r"written net\.sd\+g")

    def test_rows_need_names(self) -> None:
        self.assert_error("x [ a.sd ^ --*  ]\n\n  [ b.sd ^ --*  ]", "needs its name")

    def test_a_moved_bracket_is_named_with_where_the_rows_first_line_has_it(
        self,
    ) -> None:
        # A bracket drawn a cell out of line: which one moved, and its
        # column on the row's first line, which its other lines keep.
        rows = "top  [── vss ──]\nmid  [         ]\n{}\n"
        moved = "mid: brackets move between lines: its "
        for line, message in (
            (
                "      [        ]",
                "line 3, column 7: " + moved + "[ stands in column 7, where the "
                "row's first line, line 2, has it in column 6",
            ),
            (
                "     [          ]",
                "line 3, column 17: " + moved + "] stands in column 17, where the "
                "row's first line, line 2, has it in column 16",
            ),
            (
                "      [         ]",
                "line 3, column 7: " + moved + "[ and ] stand in columns 7 and 17, "
                "where the row's first line, line 2, has them in columns 6 and 16",
            ),
        ):
            with self.subTest(line=line):
                self.assert_error(rows.format(line), "^" + re.escape(message) + "$")

    def test_a_lines_name_names_what_is_drawn_on_it_alone(self) -> None:
        # The expansion names elements after the lines they are on
        # (naming.py), so a name is a word that no other line has and that
        # reads neither as an unnamed line's or column's number nor as a
        # column's letter.
        column = "x    *\n     |\n{:<5}*\n"
        self.assertEqual(parse(column.format("y_2")).line_names, {0: "x", 2: "y_2"})
        self.assert_error(column.format("x"), "lines 1 and 3 are both named x")
        for name, why in (
            ("a-b", "a name is a letter or _, then letters"),
            ("x+1", "a name is a letter or _, then letters"),
            ("2x", "a name is a letter or _, then letters"),
            ("L1", "reads as the number of a line or a column"),
            ("C12", "reads as the number of a line or a column"),
            ("Q", "a capital letter reads as a column's name"),
        ):
            with self.subTest(name=name):
                self.assert_error(column.format(name), f"line 3, column 1: .*{why}")
        self.assert_error("L1 [ a.sd ^ --*  ]", "reads as the number of a line")

    def test_nothing_is_drawn_in_the_margin(self) -> None:
        # The longest line name, lower, puts the margin's edge at column 7:
        # what is drawn left of it would be lost, on an unnamed line, a
        # named one after its name, and the header, from its first column.
        margin = "in the margin, left of column 7, which the longest line name, lower"
        for text, message in (
            ("lower   *\n  |     |\nx       *\n", "line 2, column 3: '|' is drawn"),
            # Lines count from the first below the header.
            ("        A\nlower   *\n  |     |\n", "line 2, column 3: '|' is drawn"),
            ("lower   *\n        |\nx @a ^--*\n", "line 3, column 3: '@a ^' is drawn"),
            ("  A     B\nlower   *--*--*\n", "the header draws 'A'"),
            ("A       B\nlower   *--*--*\n", "the header draws 'A'"),
        ):
            with self.subTest(text=text):
                self.assert_error(text, re.escape(f"{message} {margin}"))
        # A word at a line's start is its name, refused as one.
        self.assert_error(
            "lower   *\n@a  ━━━━*\n", "line 2, column 1: '@a' can't name a line"
        )


class RailTest(unittest.TestCase):
    def assert_kept(self, text: str) -> None:
        kept = parse(text).formatted()
        self.assertEqual(parse(kept).formatted(), kept)

    def test_a_via_on_a_rail_reads_back(self) -> None:
        self.assert_kept(
            "x [ a.sd ^ --*      ]\n             |\nt [ == vss ==*===== ]\n"
        )

    def test_a_column_across_a_rail_reads_back(self) -> None:
        self.assert_kept(
            "x [ a.sd ^ --*      ]\n"
            "             |\n"
            "t [ == vss ==|===== ]\n"
            "             |\n"
            "y [ b.sd v --*      ]\n"
        )

    def test_a_rail_line_holds_no_other_m1(self) -> None:
        with self.assertRaisesRegex(PictureError, "m1 shares a line with a rail"):
            parse("t [ a.sd ^ -1-*  == vss == ]")

    def test_a_rail_is_named(self) -> None:
        with self.assertRaisesRegex(PictureError, "a rail needs its net's name"):
            parse("t [ ========= ]")

    def test_a_rails_name_stands_beside_it(self) -> None:
        with self.assertRaisesRegex(PictureError, "neither net.sd"):
            parse("       |\nt [ ===|vss ]\n       |\n")

    def test_a_run_does_not_end_at_a_rail(self) -> None:
        with self.assertRaisesRegex(PictureError, "ends at nothing"):
            parse("x [ a.sd ^ --*      ]\n             |\nt [ == vss ======== ]\n")


class OverlayTest(unittest.TestCase):
    BASE = "x    *-------*\n     |       |\n"

    def test_a_via_on_a_run_below_joins_it(self) -> None:
        picture = overlay(parse(self.BASE), parse("x       *-*", horizontal="m4"))
        node = picture.nodes[(0, 8)]
        self.assertTrue(node.via)
        self.assertEqual(node.arms, {"l": "m2", "r": "m2"})
        self.assertEqual(set(node.layers), {"m2", "m4"})

    def test_a_via_next_to_a_via_below_is_refused(self) -> None:
        with self.assertRaisesRegex(PictureError, "touches a via below"):
            overlay(parse(self.BASE), parse("x     *-*", horizontal="m4"))

    def test_a_via_a_line_from_a_via_below_is_refused(self) -> None:
        # Two vias never touch, even across an overlay: the overlay's via
        # on the column below, a line under its via, is refused, numbered
        # in the overlay's own lines; on the via, it stacks.
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 2, column 6: the overlay's via touches a via below, a "
                "line or a column away: two vias never touch"
            ),
        ):
            overlay(parse(self.BASE), parse("x\n     *-4-*", horizontal="m4"))
        stacked = overlay(parse(self.BASE), parse("x    *-4-*", horizontal="m4"))
        self.assertEqual(set(stacked.nodes[(0, 5)].layers), {"m2", "m3", "m4"})

    def test_a_bend_on_metal_below_is_refused(self) -> None:
        top = parse("x       *-*\n        |", horizontal="m4", vertical="m4")
        with self.assertRaisesRegex(PictureError, "bends on metal below"):
            overlay(parse(self.BASE), top)

    def test_an_overlay_may_draw_ports_on_its_own_runs(self) -> None:
        # The port stands over the base's run, but touches the overlay's.
        top = parse("x       *-4@p", horizontal="m4")
        picture = overlay(parse(self.BASE), top)
        (port,) = [lb for lb in picture.labels if lb.kind == "port"]
        self.assertTrue(port.overlaid)
        (touched,) = [a for a in attachments(picture) if a.label is port]
        self.assertTrue(touched.run is not None and touched.run.overlaid)
        # Beyond the base, a port one space off the overlay's run touches
        # nothing: the base's blank says nothing about the overlay's gaps.
        apart = overlay(parse(self.BASE), parse("x            *-4 @p", horizontal="m4"))
        (port,) = [lb for lb in apart.labels if lb.kind == "port"]
        self.assertFalse([a for a in attachments(apart) if a.label is port])

    def test_a_base_label_ignores_an_overlays_via(self) -> None:
        base = parse("r [ a.sd ^        ]")
        picture = overlay(base, parse("r           *-4@p", horizontal="m4"))
        (label,) = [lb for lb in picture.labels if lb.kind == "bundle"]
        self.assertFalse([a for a in attachments(picture) if a.label is label])

    def test_a_line_and_a_row_dont_share_a_name(self) -> None:
        with self.assertRaisesRegex(PictureError, "a line and a row are both named r"):
            parse("r [ a.sd ^ --*   ]\n             |\nr            *\n")

    def test_a_split_overlay_run_stays_the_overlays(self) -> None:
        first = overlay(parse(self.BASE), parse("x  *-----4-----*", horizontal="m4"))
        second = overlay(first, parse("x       *", horizontal="m4"))
        self.assertTrue(all(r.overlaid for r in second.runs if r.layer == "m4"))
        with self.assertRaisesRegex(PictureError, "runs, vias and ports"):
            overlay(parse(self.BASE), parse("x            *-- a.sd ^", horizontal="m4"))

    def test_an_overlay_may_name_a_row(self) -> None:
        base = parse("r [ a.sd ^ --*     ]\n             |\nx            *\n")
        picture = overlay(base, parse("r            *-4-*", horizontal="m4"))
        self.assertIn((0, 17), picture.nodes)

    def test_a_column_stands_on_lines_that_follow_on(self) -> None:
        # Unnamed lines follow the named line above them, so the next named
        # line can spread a column's lines apart, or fold them together.
        base = parse("x  *-------*\n   |       |\n   |       |\ny  *-------*\n")
        spread = "x              *\n               |\ny              *"
        with self.assertRaisesRegex(PictureError, "lines 2 and 4 below, which don't"):
            overlay(base, parse(spread, horizontal="m4"))
        folded = "x              *\n" + "               |\n" * 3 + "y              *"
        with self.assertRaisesRegex(PictureError, "lines 4 and 4 below"):
            overlay(base, parse(folded, horizontal="m4"))
        # Lines that no column joins may spread apart.
        apart = "x              *--*\ny                    *--*"
        overlay(base, parse(apart, horizontal="m4"))

    def test_ruled_shows_each_overlay_under_the_lines_it_draws_on(self) -> None:
        # Its line y under the base's line y, marked by its layer where a
        # line's number stands, with the header name that it adds; its line
        # x draws nothing but a comment. The base's lines keep their numbers.
        base = parse("     A       B\nx    *-------*\n     |       |\ny    *-------*\n")
        top = parse("     A    C\nx  # draws nothing\ny    *-4--*\n", horizontal="m4")
        picture = overlay(base, top)
        self.assertEqual(
            picture.ruled(),
            "             1\n"
            "    12345678901234\n"
            "         A       B\n"
            "m4            C\n"
            " 1  x    •━━━━━━━•\n"
            " 2       ║       ║\n"
            " 3  y    •━━━━━━━•\n"
            "m4  y    •┅┅┅┅•\n",
        )
        self.assertEqual(
            picture.ruled((6, 10)).splitlines()[1:],
            ["    67890", "    A", "m4"]
            + [" 1  •━━━━", " 2  ║", " 3  •━━━━", "m4  •┅┅┅┅"],
        )
        # A second overlay's lines follow the first's, marked by its own
        # layer.
        twice = overlay(picture, parse("x      *-3-*\n", horizontal="m3"))
        lines = twice.ruled().splitlines()
        self.assertEqual(lines[4:6], [" 1  x    •━━━━━━━•", "m3  x      •═══•"])
        self.assertEqual(lines[-2:], [" 3  y    •━━━━━━━•", "m4  y    •┅┅┅┅•"])

    def test_an_overlay_notes_where_it_covers_the_picture_below(self) -> None:
        connecting = ", without connecting"
        for (base, top), covered in {
            # Along a line, a via, a run and a via below are one place.
            (self.BASE, "x  *-4---------*"): [
                "L1C6–14  an m4 run passes over a via, an m2 run and a via"
            ],
            # A via that stacks on a via below or joins a run below, and a
            # column that retraces one, connect.
            (self.BASE, "x    *\n     |"): [],
            (self.BASE, "x       *"): [],
            # A port stands over what's below too, here a label.
            ("r [ a.sd↑        ]", "r  *-4@p"): [
                "L1C5–8  an m4 run and @p pass over a.sd↑"
            ],
            # Single cells one after another down a column are one place,
            # and a row's bracket is one thing down its lines.
            (
                "t\nx  *-----*\ny    *-----*\nb\n",
                "t       *\n        4\n        4\nb       *",
            ): ["L2–3C9  an m4 run passes over 2 m2 runs"],
            ("r [ a.sd↑   ]\n  [         ]\n  [         ]\n", "r *\n  4\n  *"): [
                "L1–3C3  a via, an m4 run and a via pass over r's bracket"
            ],
            # A via on a rail, or beside one on the row's bracket, lands on
            # it, as the expansion lands it; the run between passes over.
            ("t [======= vss =======]", "t *-4-*"): [
                "L1C4–6  an m4 run passes over the vss rail"
            ],
            ("t [======= vss =======]", "t                   *4*"): [
                "L1C22  an m4 run passes over the vss rail"
            ],
            # A run over a via of another layer is the overlay's own.
            ("x    *\n     |\n", "x  *-4-*"): ["L1C6  an m4 run passes over a via"],
        }.items():
            with self.subTest(base=base, top=top):
                drawn = parse(top, horizontal="m4")
                picture = overlay(parse(base), drawn)
                self.assertEqual(
                    [str(place) for place in picture.overlays[0].covered],
                    [place + connecting for place in covered],
                )
                # No base draws m4, so each of the overlay's m4 runs is drawn.
                self.assertEqual(
                    [r.layer for r in picture.runs].count("m4"),
                    [r.layer for r in drawn.runs].count("m4"),
                )

    def test_an_overlay_bends_neither_on_a_rail_nor_beside_one(self) -> None:
        # The expansion would land the bend on the rail, joining its nets.
        base = parse("t [======= vss =======]")
        for top, problem in (
            ("t     ┏┅┅•\n      ┇\n      •", "line 1, column 7: the overlay bends on"),
            ("t ┏┅┅•\n  ┇\n  •", "line 1, column 3: the overlay bends beside a rail"),
        ):
            with self.subTest(top=top), self.assertRaisesRegex(PictureError, problem):
                overlay(base, parse(top))

    def test_a_via_on_two_runs_joins_the_last_drawn(self) -> None:
        # The first overlay's m4 passes over the base's m2; the second's via
        # joins the m4 and stands on the m2 without connecting.
        first = overlay(parse("x   *---------*\n"), parse("x *-4-----------*"))
        second = overlay(first, parse("x       *"))
        self.assertEqual(
            [str(place) for place in second.overlays[1].covered],
            ["L1C9  a via passes over an m2 run, without connecting"],
        )
        self.assertEqual(second.nodes[(0, 8)].arms, {"l": "m4", "r": "m4"})

    def test_columns_keep_their_positions(self) -> None:
        base = parse("     A       B\n" + self.BASE)
        with self.assertRaisesRegex(PictureError, "column A isn't where it is below"):
            overlay(base, parse("        A\nx       *-*", horizontal="m4"))
        with self.assertRaisesRegex(PictureError, "put column A at 3 and 6"):
            stack("  A\nx *", "     A\ny    *")


class SymmetryTest(unittest.TestCase):
    def test_a_declaration_reads_as_a_block_writes_it(self) -> None:
        # Explain prints each declaration so; a dotted net goes in the
        # mapping, as no keyword can name it.
        stated = mirror_x({"M1.d": "M10.d"}, inp="inn", A="B", about=("r.a", "r.b"))
        self.assertEqual(
            str(stated),
            'mirror_x({"M1.d": "M10.d"}, inp="inn", A="B", about=("r.a", "r.b"))',
        )
        self.assertEqual(str(mirror_x(x="out")), 'mirror_x(x="out")')

    def test_any_name_reads_back(self) -> None:
        # The mapping is positional only, so a pair may be named like it, and
        # a Python keyword or another parameter's name goes in the mapping.
        stated = mirror_x({"in": "out", "center": "edge"}, names="other")
        self.assertEqual(
            stated.pairs, {"in": "out", "center": "edge", "names": "other"}
        )
        self.assertEqual(
            str(stated),
            'mirror_x({"in": "out", "center": "edge"}, names="other")',
        )


if __name__ == "__main__":
    unittest.main()
