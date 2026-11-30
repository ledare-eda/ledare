# SPDX-FileCopyrightText: Lumiary AB
# SPDX-FileCopyrightText: 2020 R. Timothy Edwards
# SPDX-License-Identifier: Apache-2.0
#
# The synthetic Magic declaration fixture adapts SKY130's Metal1 width line
# from open_pdks@e7a6777d157a9d94c7ac757457b9e4309e9e9000.

"""Output parsing preserves passing rules, native places and antenna data."""

from __future__ import annotations

import tempfile
import unittest
from decimal import Decimal
from pathlib import Path

import gdstk

from third_party.drc import magic_rules, runner


class ParsingTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)

    def test_klayout_tags_and_tagged_values_in_order(self) -> None:
        """A report's tags in their names' order and each item's tagged
        values in their tags' order, after its untagged ones as KLayout
        wrote them: two runs of GF180MCU's antenna deck wrote them in
        different orders. A report already in order, or of no tags, is the
        same text."""
        written = "\n".join(
            [
                '<?xml version="1.0" encoding="utf-8"?>',
                "<report-database>",
                " <tags>",
                "  <tag>",
                "   <name>RATIO</name>",
                "   <description/>",
                "  </tag>",
                "  <tag>",
                "   <name>GATE_AREA</name>",
                "   <description/>",
                "  </tag>",
                " </tags>",
                " <items>",
                "  <item>",
                "   <values>",
                "    <value>polygon: (0,0;0,1;1,1;1,0)</value>",
                "    <value>[#RATIO] float: 2</value>",
                "    <value>text: second</value>",
                "    <value>[#GATE_AREA] float: 0.1</value>",
                "   </values>",
                "  </item>",
                " </items>",
                "</report-database>",
                "",
            ]
        )
        ordered = runner.in_order(written)
        lines = ordered.split("\n")
        self.assertEqual(
            [line.strip() for line in lines if "<name>" in line],
            ["<name>GATE_AREA</name>", "<name>RATIO</name>"],
        )
        self.assertEqual(
            [line.strip() for line in lines if "<value>" in line],
            [
                "<value>polygon: (0,0;0,1;1,1;1,0)</value>",
                "<value>text: second</value>",
                "<value>[#GATE_AREA] float: 0.1</value>",
                "<value>[#RATIO] float: 2</value>",
            ],
        )
        self.assertEqual(sorted(ordered.split("\n")), sorted(written.split("\n")))
        self.assertEqual(runner.in_order(ordered), ordered)
        plain = "\n".join(
            [
                "<report-database>",
                " <tags/>",
                " <items>",
                "  <item>",
                "   <values>",
                "    <value>polygon: (0,0;0,1;1,1;1,0)</value>",
                "    <value>text: before</value>",
                "   </values>",
                "  </item>",
                " </items>",
                "</report-database>",
            ]
        )
        self.assertEqual(runner.in_order(plain), plain)

    def test_klayout_tags_in_order_by_their_decoded_names(self) -> None:
        """Tags and tagged values sorted alike, by their names as XML and
        KLayout's quoting decode them: a name before another that it
        prefixes, a quoted name that holds "]" by its name, and a value
        that spans lines as one element, each element's bytes kept."""
        written = "\n".join(
            [
                "<report-database>",
                " <tags>",
                "  <tag>",
                "   <name>A1</name>",
                "  </tag>",
                "  <tag>",
                "   <name>zz] space</name>",
                "  </tag>",
                "  <tag>",
                "   <name>A</name>",
                "  </tag>",
                "  <tag>",
                "   <name>B &amp; q</name>",
                "  </tag>",
                " </tags>",
                " <items>",
                "  <item>",
                "   <values>",
                "    <value>[#A1] float: 2</value>",
                "    <value>[#'zz] space'] float: 3</value>",
                "    <value>[#A] text: ",
                "'first'</value>",
                "    <value>text: plain</value>",
                "    <value>[#'B &amp; q'] float: 1</value>",
                "   </values>",
                "  </item>",
                " </items>",
                "</report-database>",
            ]
        )
        ordered = runner.in_order(written)
        lines = ordered.split("\n")
        self.assertEqual(
            [line.strip() for line in lines if "<name>" in line],
            [
                "<name>A</name>",
                "<name>A1</name>",
                "<name>B &amp; q</name>",
                "<name>zz] space</name>",
            ],
        )
        self.assertEqual(
            lines[lines.index("   <values>") + 1 : lines.index("   </values>")],
            [
                "    <value>text: plain</value>",
                "    <value>[#A] text: ",
                "'first'</value>",
                "    <value>[#A1] float: 2</value>",
                "    <value>[#'B &amp; q'] float: 1</value>",
                "    <value>[#'zz] space'] float: 3</value>",
            ],
        )
        self.assertEqual(runner.in_order(ordered), ordered)

    def test_klayout_first_bad_marker_refused_is_klayout_s_first(self) -> None:
        """Of two markers that can't be read, the one refused is the first
        that KLayout wrote, not the first in order."""
        content = "\n".join(
            [
                "<report-database>",
                " <top-cell>top</top-cell>",
                " <tags>",
                "  <tag>",
                "   <name>Z bad</name>",
                "  </tag>",
                "  <tag>",
                "   <name>A bad</name>",
                "  </tag>",
                " </tags>",
                " <categories>",
                "  <category>",
                "   <name>rule</name>",
                "  </category>",
                " </categories>",
                " <cells>",
                "  <cell>",
                "   <name>top</name>",
                "   <variant/>",
                "  </cell>",
                " </cells>",
                " <items>",
                "  <item>",
                "   <category>rule</category>",
                "   <cell>top</cell>",
                "   <values>",
                "    <value>[#'Z bad'] float: 2</value>",
                "    <value>[#'A bad'] float: 1</value>",
                "   </values>",
                "  </item>",
                " </items>",
                "</report-database>",
            ]
        )
        self.assertNotEqual(runner.in_order(content), content)
        with self.assertRaisesRegex(runner.ToolError, "Z bad"):
            runner.publish(
                self.directory / "drc.lyrdb", content, "top", Decimal("0.001")
            )

    def test_klayout_names_and_places(self) -> None:
        path = self.directory / "report.lyrdb"
        path.write_text("""<report-database><top-cell>top</top-cell>
<categories>
 <category><name>passing</name><description>passes</description></category>
 <category><name>group</name><categories><category>
  <name>it's.µ</name><description> width\n too small </description>
 </category></categories></category>
</categories><cells>
 <cell><name>top</name><variant/></cell>
 <cell><name>child</name><variant/><references><ref>
  <parent>top</parent><trans>r0 *1 0,0</trans></ref></references></cell>
</cells><items><item><cell>child</cell>
 <category>group.'it\\'s.\\302\\265'</category><values>
  <value>edge-pair: (0,0;0,1)/(0.1,1;0.1,0)</value>
  <value>text: detail</value>
 </values></item></items></report-database>""")
        rules = runner.read_klayout(path, "top", Decimal("0.001"))
        self.assertEqual([r.name for r in rules], ["group", "group.it's.µ", "passing"])
        self.assertFalse(rules[-1].violations)
        (violation,) = rules[1].violations
        self.assertEqual(rules[1].description, "width too small")
        self.assertEqual([p.cell for p in violation.places], ["child", "child"])
        self.assertEqual([p.variant for p in violation.places], ["", ""])
        self.assertEqual(
            violation.places[0].value, "edge-pair: (0,0;0,1)/(0.1,1;0.1,0)"
        )
        bounds = violation.places[0].bounds_nm
        self.assertEqual(
            (bounds.x0, bounds.y0, bounds.x1, bounds.y1), (0, 0, 100, 1000)
        )
        self.assertFalse(violation.places[1].HasField("bounds_nm"))
        with self.assertRaises(runner.ToolError):
            runner.read_klayout(path, "wrong", Decimal("0.001"))
        path.write_text("<report-database><top-cell>top</top-cell></report-database>")
        with self.assertRaisesRegex(runner.ToolError, "checked nothing"):
            runner.read_klayout(path, "top", Decimal("0.001"))
        path.write_text("<unfinished")
        with self.assertRaisesRegex(runner.ToolError, "invalid KLayout report"):
            runner.read_klayout(path, "top", Decimal("0.001"))

    def _cells_report(self, cells: str, item_cell: str) -> Path:
        """A KLayout report of the top cell "TOP", as KLayout writes one,
        that lists `cells`, the elements of its `<cells>`, and has one item
        of the rule "width" in `item_cell`."""
        path = self.directory / "cells.lyrdb"
        path.write_text(f"""<?xml version="1.0" encoding="utf-8"?>
<report-database>
 <top-cell>TOP</top-cell>
 <categories>
  <category>
   <name>width</name>
   <description>width under 0.2</description>
  </category>
 </categories>
 <cells>
  <cell>
   <name>TOP</name>
   <variant/>
   <layout-name/>
   <references>
   </references>
  </cell>
{cells}
 </cells>
 <items>
  <item>
   <category>width</category>
   <cell>{item_cell}</cell>
   <values>
    <value>edge-pair: (0,0;0,1)|(0.1,1;0.1,0)</value>
   </values>
  </item>
 </items>
</report-database>
""")
        return path

    @staticmethod
    def _cell(name: str, variant: str, trans: str | None) -> str:
        """A `<cells>` entry as KLayout writes it, with its one placement in
        the top where `trans` is given."""
        references = (
            ""
            if trans is None
            else f"""
    <ref>
     <parent>TOP</parent>
     <trans>{trans}</trans>
    </ref>"""
        )
        written = f"<variant>{variant}</variant>" if variant else "<variant/>"
        return f"""  <cell>
   <name>{name}</name>
   {written}
   <layout-name>{name}</layout-name>
   <references>{references}
   </references>
  </cell>"""

    def test_klayout_places_name_the_gds_cell_and_its_variant(self) -> None:
        """An item's `<cell>` is looked up among the report's `<cells>` by
        the name that KLayout gives each, its `<name>` and, where it has
        one, `:` and its `<variant>`: the place names the GDS cell, the
        variant as written and the one placement that the report lists, in
        nm. A plain cell; KLayout's numbered variant ("CHILD:1"); variants
        of orientation, r0 and m90 of one cell; a nested cell's m45; a GDS
        cell named "a:b", with no variant, which stays "a:b"; the top cell,
        which the report places nowhere; a cell inside a magnified one,
        placed off the database unit's grid, here 5 nm, whose displacement
        is rounded to the nanometre and not to the grid."""
        children = "\n".join(
            [
                self._cell("PLAIN", "", "r0 *1 1,2"),
                self._cell("CHILD", "1", "r0 *1 0,0"),
                self._cell("CHILD", "r0", "r0 *1 0,0"),
                self._cell("CHILD", "m90", "m90 *1 20,0"),
                self._cell("CHILD", "m45", "m45 *1 20,20.005"),
                self._cell("MID", "m90", "m90 *1 20,20"),
                self._cell("a:b", "", "r90 *2 -3.5,0.001"),
                self._cell("a", "b:c", "r180 *1 0,0"),
                self._cell("NESTED", "", "r0 *1.5 0.0074,-0.0126"),
            ]
        )
        expected = {
            "TOP": ("TOP", "", None),
            "PLAIN": ("PLAIN", "", (0.0, False, 1.0, 1000, 2000)),
            "CHILD:1": ("CHILD", "1", (0.0, False, 1.0, 0, 0)),
            "CHILD:r0": ("CHILD", "r0", (0.0, False, 1.0, 0, 0)),
            "CHILD:m90": ("CHILD", "m90", (180.0, True, 1.0, 20000, 0)),
            "CHILD:m45": ("CHILD", "m45", (90.0, True, 1.0, 20000, 20005)),
            "a:b": ("a:b", "", (90.0, False, 2.0, -3500, 1)),
            "a:b:c": ("a", "b:c", (180.0, False, 1.0, 0, 0)),
            "NESTED": ("NESTED", "", (0.0, False, 1.5, 7, -13)),
        }
        for qualified, (cell, variant, placement) in expected.items():
            with self.subTest(cell=qualified):
                path = self._cells_report(children, qualified)
                (rule,) = runner.read_klayout(path, "TOP", Decimal("0.005"))
                ((place,),) = [v.places for v in rule.violations]
                self.assertEqual((place.cell, place.variant), (cell, variant))
                if placement is None:
                    self.assertFalse(place.HasField("first_placement"))
                    continue
                first = place.first_placement
                self.assertEqual(
                    (
                        first.angle_degrees,
                        first.mirror,
                        first.magnification,
                        first.dx_nm,
                        first.dy_nm,
                    ),
                    placement,
                )

    def test_klayout_refuses_cells_it_cannot_resolve(self) -> None:
        """An item in a cell that the report doesn't list is refused, as is
        a cell listed twice, a placement in a cell other than the top, two
        placements of one cell, and a transformation that doesn't read, or
        that has anything after it, which KLayout's parser would leave
        unread: a name is never split at a colon to find its cell."""
        child = self._cell("CHILD", "r90", "r90 *1 10,0")
        for cells, item_cell, refusal in [
            (child, "CHILD", "doesn't list"),
            (child, "CHILD:r0", "doesn't list"),
            (self._cell("CHILD", "", None), "CHILD:r90", "doesn't list"),
            (child + "\n" + child, "CHILD:r90", "twice"),
            (
                child.replace("<parent>TOP</parent>", "<parent>MID</parent>"),
                "CHILD:r90",
                "not in the top cell",
            ),
            (
                child.replace(
                    "</ref>",
                    "</ref><ref><parent>TOP</parent><trans>r0 *1 0,0</trans></ref>",
                ),
                "CHILD:r90",
                "one at most",
            ),
            *[
                (
                    self._cell("CHILD", "r90", trans),
                    "CHILD:r90",
                    "invalid KLayout transformation",
                )
                for trans in [
                    "sideways",
                    "",
                    "r90 *1 2,3 trailing",
                    "r90 *1 2,3; r0 *1 99,99",
                    "r90 *1 2",
                ]
            ],
        ]:
            with self.subTest(item_cell=item_cell, refusal=refusal, cells=cells):
                path = self._cells_report(cells, item_cell)
                with self.assertRaisesRegex(runner.ToolError, refusal):
                    runner.read_klayout(path, "TOP", Decimal("0.001"))

    def test_marker_bounds_round_outward_and_keep_native_values(self) -> None:
        """Bounds are snapped to the layout's database unit, then rounded
        outward to the nanometre: a double's noise moves no bound, and a
        coordinate of a finer unit off an integer nanometre, below it or
        above it by more than any snapping to the picometre would keep,
        stays outward."""
        nm, fine, finer = Decimal("0.001"), Decimal("0.0001"), Decimal("0.0000001")
        for value, dbu, expected in [
            ("box: (-0.0015,2;3.1234,4)", fine, (-2, 2000, 3124, 4000)),
            ("polygon: (0,0;1,0;1,1)", nm, (0, 0, 1000, 1000)),
            ("edge: (2,3;4,1)", nm, (2000, 1000, 4000, 3000)),
            # KLayout reads -0.82 back as -0.8200000000000001, which
            # rounded outward was -821.
            (
                "polygon: (2.69,-0.82;2.69,-0.56;2.95,-0.56;2.95,-0.82)",
                nm,
                (2690, -820, 2950, -560),
            ),
            (
                "polygon: (27.31,-1.88;27.31,-1.62;27.57,-1.62;27.57,-1.88)",
                nm,
                (27310, -1880, 27570, -1620),
            ),
            (
                "polygon: (2.69,-0.82;2.69,-0.56;2.95,-0.56;2.95,-0.82)",
                fine,
                (2690, -820, 2950, -560),
            ),
            # Just below and just above an integer nanometre, of a unit
            # finer than a picometre: outward, where snapping to the
            # picometre made 819.9999 nm 820.
            ("box: (0.8199999,1;1.8200001,2)", finer, (819, 1000, 1821, 2000)),
            ("box: (0.8199,1;1.8201,2)", fine, (819, 1000, 1821, 2000)),
            # The same on a 1 nm unit: on the grid, as every coordinate of
            # such a layout is.
            ("box: (0.82,1;1.82,2)", nm, (820, 1000, 1820, 2000)),
        ]:
            with self.subTest(marker=value, dbu=dbu):
                bounds = runner._marker_bounds(value, dbu)
                self.assertIsNotNone(bounds)
                assert bounds is not None
                self.assertEqual((bounds.x0, bounds.y0, bounds.x1, bounds.y1), expected)
        self.assertIsNone(runner._marker_bounds("[#DIODES_AREA] float: 0", nm))

    def test_the_database_unit_is_the_gds_files(self) -> None:
        for precision, expected in (
            (1e-9, "0.001"),
            (5e-9, "0.005"),
            # Retain the value as KLayout reads the GDS's encoded unit,
            # including its floating-point representation at a fine grid.
            (1e-13, "0.00000010000000000000001"),
        ):
            with self.subTest(precision=precision):
                path = self.directory / "unit.gds"
                library = gdstk.Library(unit=1e-6, precision=precision)
                top = library.new_cell("top")
                child = library.new_cell("child")
                child.add(gdstk.rectangle((0, 0), (1, 1)))
                top.add(gdstk.Reference(child))
                library.write_gds(str(path))
                self.assertEqual(runner.database_unit(path), Decimal(expected))
                self.assertEqual(
                    runner.layout_metadata(path), (Decimal(expected), ["top"])
                )

    def test_antenna_completeness_and_units(self) -> None:
        output = """Cell: child
Antenna violation detected at plane metal1
Effective antenna ratio 800 > limit 400
Gate rect (-1 2) to (3 4)
Antenna rect (0 2) to (600 5)
"""
        (found,) = runner.read_antennacheck(output, 0.005)
        self.assertEqual(
            (found.cell, found.plane, found.figure), ("child", "metal1", 2)
        )
        self.assertEqual((found.gate.x0, found.gate.y1), (-5, 20))
        self.assertEqual(found.antenna.x1, 3000)
        with self.assertRaisesRegex(runner.ToolError, "printed 2.*read 1"):
            runner.read_antennacheck(
                output + "Antenna violation detected at plane x\n", 1
            )

    def test_magic_variants_and_messages(self) -> None:
        path = self.directory / "fixture.tech"
        path.write_text("""drc
style drc variants (fast),(full)
scalefactor 10
variants (fast)
width m1 100 "only fast < %d"
variants (full)
width m1 140 "Metal1 width < %d (met1.1)"
area m1 83000 140 "Metal1 area < %a"
variants *
rect_only cap "rectangular
end
""")
        found = magic_rules.drc_rules(path, "drc(full)")
        self.assertIn("Metal1 width < 0.14um (met1.1)", found)
        self.assertIn("Metal1 area < 0.083um^2", found)
        self.assertIn("rectangular", found)
        self.assertFalse(any("only fast" in why for why in found))
        path.write_text('drc\nnewrule x "unknown"\nend\n')
        with self.assertRaisesRegex(ValueError, "unrecognized"):
            magic_rules.drc_rules(path, "drc(full)")

    def test_magic_relative_nested_section_includes(self) -> None:
        """Sections in includes keep the declaration's own physical location."""
        path = self.directory / "fixture.tech"
        nested = self.directory / "sections/nested"
        nested.mkdir(parents=True)
        path.write_text("""planes
active,a
metal1,m1
end
types
a poly
m1 metal1
end
aliases
allmetal metal1
end
contact
end
include "sections/rules"
""")
        (nested.parent / "rules.tech").write_text(
            "include nested/drc\ninclude nested/extract\n"
        )
        drc = nested / "drc.tech"
        drc.write_text("""drc
style drc variants (fast),(full)
variants (fast)
width metal1 100 "only fast"
variants (full)
width metal1 140 \\
  "Metal width < %d"
end
""")
        extract = nested / "extract.tech"
        extract.write_text("""extract
style ngspice variants ()
planeorder active 0
planeorder m1 1
antenna allmetal sidewall 400 none
end
""")
        (declaration,) = magic_rules.drc_declarations(path, "drc(full)")
        self.assertEqual((declaration.file, declaration.line), (drc, 6))
        self.assertEqual(declaration.message, "Metal width < %d")
        self.assertIn("Metal width < 0.14um", magic_rules.drc_rules(path, "drc(full)"))
        self.assertFalse(
            any("only fast" in why for why in magic_rules.drc_rules(path, "drc(full)"))
        )
        self.assertEqual(
            list(magic_rules.section_with_lines(path, "extract", "ngspice()"))[-1],
            (extract, 5, "antenna allmetal sidewall 400 none"),
        )
        self.assertEqual(
            magic_rules.antenna_rules(path, "ngspice()"),
            ["Antenna violation detected at plane metal1"],
        )

    def test_magic_includes_share_section_and_variant_state(self) -> None:
        """Include is textual, even within a currently inactive variant."""
        path = self.directory / "fixture.tech"
        included = self.directory / "rules.tech"
        path.write_text("""drc
style drc variants (fast),(full)
variants (fast)
include rules
width m1 200 "after include"
end
""")
        included.write_text("""width m1 100 "only fast"
variants (full)
width m1 140 "only full"
""")
        self.assertEqual(
            [
                (item.file, item.line, item.message)
                for item in magic_rules.drc_declarations(path, "drc(full)")
            ],
            [(included, 3, "only full"), (path, 5, "after include")],
        )
        self.assertEqual(
            [item.message for item in magic_rules.drc_declarations(path, "drc(fast)")],
            ["only fast"],
        )
        included.write_text('variants *\nnewrule m1 "unknown"\n')
        with self.assertRaisesRegex(
            ValueError, r"unrecognized Magic rule at .*rules.tech:2"
        ):
            magic_rules.drc_rules(path, "drc(full)")

    def test_magic_repeated_include_is_not_a_cycle(self) -> None:
        path = self.directory / "fixture.tech"
        included = self.directory / "rule.tech"
        path.write_text("drc\ninclude rule\ninclude rule\nend\n")
        included.write_text('width m1 140 "repeated"\n')
        self.assertEqual(
            [
                (item.file, item.line, item.message)
                for item in magic_rules.drc_declarations(path, "drc(full)")
            ],
            [(included, 1, "repeated"), (included, 1, "repeated")],
        )

    def test_magic_missing_and_cyclic_includes_fail_inventory(self) -> None:
        path = self.directory / "fixture.tech"
        for source, error in (
            ("include missing\n", "missing Magic include"),
            ("drc\nvariants (fast)\ninclude missing\nend\n", "missing Magic include"),
            ("include ./fixture\n", "cyclic Magic include"),
            ("include\n", "unsupported Magic include"),
            ("include rules extra\n", "unsupported Magic include"),
        ):
            with self.subTest(source=source):
                path.write_text(source)
                with self.assertRaisesRegex(ValueError, error):
                    magic_rules.drc_declarations(path, "drc(full)")
        included = self.directory / "nested.tech"
        path.write_text("include nested\n")
        included.write_text("include fixture\n")
        with self.assertRaisesRegex(ValueError, "cyclic Magic include"):
            magic_rules.drc_declarations(path, "drc(full)")

    def test_magic_incomplete_sections_and_continuations_fail_inventory(self) -> None:
        path = self.directory / "fixture.tech"
        for source, error in (
            ('drc\nwidth m1 140 "unfinished section"\n', "unterminated drc section"),
            ("drc\nwidth m1 140 \\\n", "unfinished Magic continuation"),
            ("planes\nactive\nend\n", "no drc section"),
        ):
            with self.subTest(source=source):
                path.write_text(source)
                with self.assertRaisesRegex(ValueError, error):
                    magic_rules.drc_declarations(path, "drc(full)")

    def test_top_cells_are_the_cells_that_no_cell_places(self) -> None:
        library = gdstk.Library()
        child = library.new_cell("child")
        child.add(gdstk.rectangle((0, 0), (1, 1), layer=68, datatype=20))
        array = library.new_cell("array")
        top = library.new_cell("top")
        top.add(gdstk.Reference(child), gdstk.Reference(array, columns=2, rows=2))
        library.new_cell("other").add(gdstk.Reference(child, (5, 0)))
        path = self.directory / "layout.gds"
        library.write_gds(str(path))
        self.assertEqual(sorted(runner.top_cells(path)), ["other", "top"])
        path.write_bytes(b"not a GDS")
        with self.assertRaisesRegex(ValueError, "cannot read"):
            runner.top_cells(path)


if __name__ == "__main__":
    unittest.main()
