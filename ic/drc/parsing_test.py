"""Output parsing preserves passing rules, native places and antenna data."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from ic.drc import magic_rules, runner


class ParsingTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)

    def test_klayout_names_and_places(self) -> None:
        path = self.directory / "report.lyrdb"
        path.write_text("""<report-database><top-cell>top</top-cell>
<categories>
 <category><name>passing</name><description>passes</description></category>
 <category><name>group</name><categories><category>
  <name>it's.µ</name><description> width\n too small </description>
 </category></categories></category>
</categories><items><item><cell>child</cell>
 <category>group.'it\\'s.\\302\\265'</category><values>
  <value>edge-pair: (0,0;0,1)/(0.1,1;0.1,0)</value>
  <value>text: detail</value>
 </values></item></items></report-database>""")
        rules = runner.read_klayout(path, "top")
        self.assertEqual([r.name for r in rules], ["group", "group.it's.µ", "passing"])
        self.assertFalse(rules[-1].violations)
        (violation,) = rules[1].violations
        self.assertEqual(rules[1].description, "width too small")
        self.assertEqual([p.cell for p in violation.places], ["child", "child"])
        self.assertEqual(
            violation.places[0].value, "edge-pair: (0,0;0,1)/(0.1,1;0.1,0)"
        )
        bounds = violation.places[0].bounds_nm
        self.assertEqual(
            (bounds.x0, bounds.y0, bounds.x1, bounds.y1), (0, 0, 100, 1000)
        )
        self.assertFalse(violation.places[1].HasField("bounds_nm"))
        with self.assertRaises(runner.ToolError):
            runner.read_klayout(path, "wrong")
        path.write_text("<report-database><top-cell>top</top-cell></report-database>")
        with self.assertRaisesRegex(runner.ToolError, "checked nothing"):
            runner.read_klayout(path, "top")
        path.write_text("<unfinished")
        with self.assertRaisesRegex(runner.ToolError, "invalid KLayout report"):
            runner.read_klayout(path, "top")

    def test_marker_bounds_round_outward_and_keep_native_values(self) -> None:
        for value, expected in [
            ("box: (-0.0015,2;3.1234,4)", (-2, 2000, 3124, 4000)),
            ("polygon: (0,0;1,0;1,1)", (0, 0, 1000, 1000)),
            ("edge: (2,3;4,1)", (2000, 1000, 4000, 3000)),
        ]:
            with self.subTest(marker=value):
                bounds = runner._marker_bounds(value)
                self.assertIsNotNone(bounds)
                assert bounds is not None
                self.assertEqual((bounds.x0, bounds.y0, bounds.x1, bounds.y1), expected)
        self.assertIsNone(runner._marker_bounds("[#DIODES_AREA] float: 0"))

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
