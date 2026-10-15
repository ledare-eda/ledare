"""Tests reading KLayout DRC reports, on reports as KLayout writes them, of
the Tcl that Magic is given, and of naming the nets of extracted netlists."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from ic.ledare.layout import eda, names

# A report with a violated rule whose name needs quoting, a nested rule with a
# non-ASCII name (quoted with octal escapes of its UTF-8), a rule with a quote
# in its name, and a rule without violations.
_REPORT = """<?xml version="1.0" encoding="utf-8"?>
<report-database>
 <top-cell>TOP</top-cell>
 <categories>
  <category>
   <name>M1.1</name>
   <description>M1.1 : min. metal1 width
                : 0.23µm</description>
  </category>
  <category>
   <name>it's</name>
   <description>quote</description>
  </category>
  <category>
   <name>geom</name>
   <description>geometry</description>
   <categories>
    <category>
     <name>W.1 µ</name>
     <description>W.1 : width</description>
    </category>
   </categories>
  </category>
  <category>
   <name>clean</name>
   <description>never violated</description>
  </category>
 </categories>
 <items>
  <item><category>'M1.1'</category><cell>TOP</cell></item>
  <item><category>'M1.1'</category><cell>SUB</cell></item>
  <item><category>'it\\'s'</category><cell>TOP</cell></item>
  <item><category>geom.'W.1 \\302\\265'</category><cell>TOP</cell></item>
 </items>
</report-database>
"""


class ReadKlayoutReportTest(unittest.TestCase):
    def _write(self, text: str) -> Path:
        path = Path(tempfile.mkdtemp()) / "drc.lyrdb"
        path.write_text(text)
        return path

    def test_counts_items_by_rule_description(self) -> None:
        rules = eda.read_klayout_report(self._write(_REPORT), "TOP")
        self.assertEqual(
            rules,
            {
                "M1.1 : min. metal1 width : 0.23µm": 2,
                "quote": 1,
                "W.1 : width": 1,
            },
        )

    def test_report_must_be_of_the_cell(self) -> None:
        with self.assertRaisesRegex(eda.ToolError, "not 'OTHER'"):
            eda.read_klayout_report(self._write(_REPORT), "OTHER")

    def test_report_without_rules_is_an_error(self) -> None:
        """A deck whose options select no rules exits successfully, with a
        report without categories; it must not pass as clean."""
        empty = """<?xml version="1.0" encoding="utf-8"?>
<report-database>
 <top-cell>TOP</top-cell>
 <categories>
 </categories>
 <items>
 </items>
</report-database>
"""
        with self.assertRaisesRegex(eda.ToolError, "checked nothing"):
            eda.read_klayout_report(self._write(empty), "TOP")


class MagicScriptTest(unittest.TestCase):
    def test_mask_hints_are_set_before_reading_the_gds(self) -> None:
        script = eda._load_top_cell(Path("a.gds"), ["RPM", "URPM"])
        hints = script.index("gds maskhints {RPM,URPM}\n")
        self.assertLess(hints, script.index("gds read"))
        self.assertNotIn("maskhints", eda._load_top_cell(Path("a.gds")))


# A cell as Magic extracts it with only its pin, y, labelled: a_5_8 has a
# resistor network, which replaced its node; a_9_9 has none, and keeps its
# node, with the `#` of a generated name.
_EXT = """\
node "a_5_8#" 10 100 5 8 m1 0 0
node "y" 10 100 20 30 m1 0 0
node "a_9_9#" 1 1 9 9 m2 0 0
"""

_SPICE = """\
* comment   kept as  it is
.subckt cell y
X0 a_5_8.t0 y.t1 a_9_9# vss nfet
R0 a_5_8.t0 a_5_8.n1 3
R1 y y.t1 2
C0 a_5_8.n1 y 1f
C1 a_5_8.t0 vss 0.5f
.ends
"""


def _named_ext(*nodes: tuple[str, str]) -> str:
    """The .ext file of the cell with every net labelled: `nodes` are the
    names and locations ("5 8 m1") of its nodes."""
    return "".join(f'node "{name}" 1 1 {at} 0 0\n' for name, at in nodes)


class NamedNetsTest(unittest.TestCase):
    def test_nets_are_named_by_their_location(self) -> None:
        named = eda._named_nets(
            _SPICE,
            _EXT,
            _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"), ("XX1.n2", "9 9 m2")),
        )
        self.assertIn("* comment   kept as  it is", named)
        # mid's node with the most capacitance, a_5_8.n1, gets its name.
        self.assertIn("X0 mid.t0 y.t1 XX1.n2 vss nfet", named)
        self.assertIn("R0 mid.t0 mid 3", named)
        self.assertIn("C0 mid y 1f", named)

    def test_every_net_has_a_name(self) -> None:
        with self.assertRaisesRegex(names.NamesError, "a_9_9 is not in the extraction"):
            eda._named_nets(
                _SPICE, _EXT, _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"))
            )

    def test_a_name_is_one_net(self) -> None:
        with self.assertRaisesRegex(names.NamesError, "two nets are labelled mid"):
            eda._named_nets(
                _SPICE,
                _EXT,
                _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"), ("mid", "9 9 m2")),
            )
        with self.assertRaisesRegex(names.NamesError, "are at one place"):
            eda._named_nets(
                _SPICE,
                _EXT,
                _named_ext(("mid", "5 8 m1"), ("y", "5 8 m1"), ("x", "9 9 m2")),
            )


def _square(x: float, y: float, layer: int, datatype: int) -> gdstk.Polygon:
    return gdstk.rectangle((x - 0.1, y - 0.1), (x + 0.1, y + 0.1), layer, datatype)


class LabelsTest(unittest.TestCase):
    def setUp(self) -> None:
        # A block with pin a, a square on its pin layer, and net m, labelled
        # on its metal, next to a via of the same size.
        child = gdstk.Cell("child")
        # The pins: their shapes on the pin layer, over the metal. b's is
        # oblong, with its label off its centre (rounded to the grid).
        child.add(
            _square(0, 0, 34, 10),
            _square(0, 0, 34, 0),
            gdstk.Label("a", (0, 0), layer=34, texttype=10),
            gdstk.rectangle((3, 0), (4, 5), layer=34, datatype=10),
            gdstk.Label("b", (3.5, 2.4995), layer=34, texttype=10),
        )
        net = gdstk.Label("m", (1, 0), layer=34, texttype=0)
        net.set_gds_property(names.NET_LABEL_PROPERTY, names.NET_LABEL)
        child.add(net, _square(1, 0, 35, 0))
        # Placed as X1, and turned a quarter as X10.
        top = gdstk.Cell("top")
        for name, origin, rotation in (
            ("X1", (10, 0), 0.0),
            ("X10", (0, 10), 1.5707963267948966),
        ):
            reference = gdstk.Reference(child, origin, rotation)
            reference.set_gds_property(names.INSTANCE_NAME_PROPERTY, name)
            top.add(reference)
        library = gdstk.Library()
        library.add(top, child)
        # Through a file: GDS pads odd-length strings with a NUL.
        path = Path(tempfile.mkdtemp()) / "cells.gds"
        library.write_gds(str(path))
        cells = {
            cell.name: cell
            for cell in gdstk.read_gds(str(path)).cells
            if isinstance(cell, gdstk.Cell)
        }
        self.top, self.child = cells["top"], cells["child"]

    def test_pins_are_labels_not_marked_as_nets(self) -> None:
        self.assertEqual([label.text for label in eda._pins(self.child)], ["a", "b"])
        # The pins' shapes, not the metal under them or the via under the
        # net's label.
        shapes = eda._pin_shapes(self.child, {(34, 10)})
        self.assertEqual(
            sorted((s.layer, s.datatype, s.bounding_box()[0][0]) for s in shapes),
            [(34, 10, -0.1), (34, 10, 3.0)],
        )

    def test_nets_inside_blocks_are_named_with_their_instances(self) -> None:
        labels = {
            label.text: tuple(round(float(v), 6) for v in label.origin)
            for label in eda._labels_inside(self.top)
        }
        self.assertEqual(labels, {"XX1.m": (11.0, 0.0), "XX10.m": (0.0, 11.0)})


if __name__ == "__main__":
    unittest.main()
