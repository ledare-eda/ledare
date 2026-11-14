"""What the normal form of the rows' declarations (declared.py) takes as
one, and what not, on declarations written by hand."""

from __future__ import annotations

import re
import unittest

from google.protobuf import text_format

from ic.ledare.layout.rows.declared import Declarations, normal, same


def _declarations(text: str) -> Declarations:
    return text_format.Parse(text, Declarations())


# Two rows of one frame, with `gaps` between them.
_TWO_ROWS = """
frames {
  rows { taps { name: "top" net: "vss" } }
  rows { taps { name: "bottom" net: "vss" } }
  %s
}
"""


class NormalTest(unittest.TestCase):
    """What the comparison takes as one, and what not."""

    def test_gaps_every_one_auto_are_none_stated(self) -> None:
        stated, _ = normal(_declarations(_TWO_ROWS % "gaps { at_least: 0 }"))
        omitted, _ = normal(_declarations(_TWO_ROWS % ""))
        self.assertTrue(same(stated, omitted))

    def test_gaps_more_than_one_between_each_two_neighbours_are_kept(self) -> None:
        twice = "gaps { at_least: 0 } gaps { at_least: 0 }"
        stated, _ = normal(_declarations(_TWO_ROWS % twice))
        omitted, _ = normal(_declarations(_TWO_ROWS % ""))
        self.assertFalse(same(stated, omitted))

    def test_a_frame_that_is_no_frame_is_another(self) -> None:
        frame, _ = normal(_declarations(_TWO_ROWS % ""))
        other, _ = normal(_declarations(_TWO_ROWS % "other: true"))
        self.assertFalse(same(frame, other))

    def test_a_value_set_is_not_one_unset(self) -> None:
        unset, _ = normal(_declarations(_TWO_ROWS % ""))
        set_, _ = normal(_declarations(_TWO_ROWS % ""))
        set_.frames[0].rows[0].taps.width.SetInParent()
        self.assertFalse(same(unset, set_))

    def test_sources_are_left_out(self) -> None:
        python, others = normal(
            _declarations(
                _TWO_ROWS.replace('"top"', '"top" source: "x_layout.py:3"') % ""
            ),
            re.compile(r"\w+\.py:\d+"),
        )
        diagram, _ = normal(_declarations(_TWO_ROWS % ""))
        self.assertEqual(others, ["bottom: ''"])
        self.assertTrue(same(python, diagram))


if __name__ == "__main__":
    unittest.main()
