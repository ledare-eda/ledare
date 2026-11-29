# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the reader of a KLayout DRC report's rules."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare.signoff.drc import klayout_report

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

    def test_names_every_category_violated_or_not(self) -> None:
        self.assertEqual(
            klayout_report.read_klayout_categories(self._write(_REPORT)),
            ["M1.1", "clean", "geom", "geom.W.1 µ", "it's"],
        )


if __name__ == "__main__":
    unittest.main()
