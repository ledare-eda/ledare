"""Tests reading KLayout DRC reports, on reports as KLayout writes them, and
of the Tcl that Magic is given."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ic.ledare.layout import eda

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


if __name__ == "__main__":
    unittest.main()
