"""Reading pictures, and writing their kept Unicode form."""

import unittest

from ic.ledare.layout.routing.pictures import PictureError, overlay, parse, stack
from ic.ledare.layout.routing.pictures.expansion import attachments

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
top  [ x.sd ↑ ━━━━•      ]  # a row
                  ║
      y.sd ↓ ━━━━━║━━━•
                  ║   ║
                  ╚═══╝
bot  [ ───── vss ─────── ]
"""


class FormatTest(unittest.TestCase):
    def test_ascii_becomes_the_kept_form_column_for_column(self) -> None:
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
        self.assertEqual(
            [(lb.text, lb.arrow, lb.line, lb.start) for lb in written.labels],
            [(lb.text, lb.arrow, lb.line, lb.start) for lb in kept.labels],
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
            "x [ a.sd ↑ ━━━•   ]\n"
            "              │\n"
            "   b.sd ↑ ━━━━┿━━━━━ b.sd ↑\n"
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
        self.assertEqual(kept.splitlines()[2], "  b.sd ↑ ━━━•┅•━━━ b.sd ↑")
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

    def test_the_ruler_counts_as_messages_do(self) -> None:
        ruled = parse(WRITTEN).ruled().splitlines()
        self.assertEqual(ruled[0], "            1         2         3")
        self.assertTrue(ruled[1].startswith("   12345678901234567890"))
        self.assertEqual(ruled[2], "                     A")
        self.assertEqual(ruled[3], "1  top  [ x.sd ↑ ━━━━•      ]  # a row")
        window = parse(WRITTEN).ruled((18, 22)).splitlines()
        self.assertEqual(window[1:4], ["   89012", "    A", "1  ━•"])

    def test_a_digit_sets_a_runs_layer(self) -> None:
        picture = parse(WRITTEN)
        lower = [r for r in picture.runs if r.horizontal and r.cells[0][0] == 4]
        self.assertEqual({r.layer for r in lower}, {"m3"})
        picture = parse(WRITTEN, horizontal="m4")
        top = [r for r in picture.runs if r.horizontal and r.cells[0][0] == 0]
        self.assertEqual({r.layer for r in top}, {"m4"})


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
        self.assert_error("x [ a.sd ^ --%--* ]", r"line 1, column 14: unknown")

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
            "x [ a.sd ↑ ━━━━•   ]\n  b.sd ↑ ━━━━━━┿━━━━ b.sd ↑\ny [ c.sd ↓ ━━━━•   ]\n"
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
            "x [ a.sd ↑ ━━━•   ]\n"
            "              ║\n"
            "   b.sd ↑ ━━━━┿━━━━━ b.sd ↑\n"
            "              ║\n"
            "y [ c.sd ↓ ━━━•   ]\n"
        )
        self.assert_error(text, "m2 under m3 is drawn ║, not ┿")

    def test_a_diode_connection_is_sd_plus_g(self) -> None:
        (label,) = [lb for lb in parse("m [ iin.sd+g @iin ]").labels if lb.diode]
        self.assertEqual((label.net, label.arrow), ("iin", None))
        self.assert_error("m [ iin.sd↕g @iin ]", r"written net\.sd\+g")
        self.assert_error("m [ iin.sd:g @iin ]", r"written net\.sd\+g")

    def test_rows_need_names(self) -> None:
        self.assert_error("x [ a.sd ^ --*  ]\n\n  [ b.sd ^ --*  ]", "needs its name")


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

    def test_columns_keep_their_positions(self) -> None:
        base = parse("     A       B\n" + self.BASE)
        with self.assertRaisesRegex(PictureError, "column A isn't where it is below"):
            overlay(base, parse("      A\nx       *-*", horizontal="m4"))
        with self.assertRaisesRegex(PictureError, "put column A at 3 and 6"):
            stack("  A\nx *", "     A\ny    *")


if __name__ == "__main__":
    unittest.main()
