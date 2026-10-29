"""Tests of a layout's sign-off report, on a descriptor of the test's own."""

from __future__ import annotations

import unittest

from google.protobuf import text_format

from ic.ledare.layout.signoff import report
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2

# Some hazards answered each way, out of the catalogue's order, and others
# unanswered, which DescriptorTest finds and the report leaves out.
_TOY = """
name: "toy"
signoff {
  aging { unchecked { reason: "toy publishes nothing" } }
  antenna { deck { deck: KLAYOUT_DRC rules: "A.1" } }
  tap_distance {
    source: "toy's manual"
    limits {
      rules {
        device_class: "core"
        steps { distance_nm: 10000 }
      }
    }
  }
  voltages { unchecked { reason: "not built (signoff.md, step 6)" } }
}
"""


class ReportTest(unittest.TestCase):
    def test_the_unchecked_hazards_with_their_reasons(self) -> None:
        """Those that the descriptor answers as unchecked, in the
        catalogue's order; none that a deck or figures answer."""
        toy = pdk_lib.Pdk(text_format.Parse(_TOY, pdk_pb2.Pdk()))
        found = report.report("inverter", toy)
        self.assertEqual((found.cell, found.pdk), ("inverter", "toy"))
        self.assertEqual(
            [(u.hazard, u.reason) for u in found.unchecked],
            [
                ("voltages", "not built (signoff.md, step 6)"),
                ("aging", "toy publishes nothing"),
            ],
        )
        self.assertEqual(list(found.findings), [])


if __name__ == "__main__":
    unittest.main()
