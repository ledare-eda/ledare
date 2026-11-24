"""A MIM capacitor over a resistor, in series, on rows of the tests' own,
as a Miller compensation's are: `over`, the block, and `place`, the
capacitor's row above the resistor's, whose upper terminal stands under
the capacitor, placed from a diagram of rows alone. `over` is the
capacitors' case's (stick/cases/capacitors.py). fill_exclusion_test and
passive_rows_test read them.

The block is the tests' own, not a block's, as the layout and its tests
don't depend on blocks.
"""

from __future__ import annotations

from ledare.layout.layout import Layout, NativeRows
from ledare.layout.stick.cases import case_drawing
from ledare.layout.stick.cases.capacitors import over as over

# The capacitor's row above the resistor's, as a diagram of rows alone.
_ROWS = """layout(
    frames = [
        frame(
            columns = [left_end(cc, rz, body), right_end(cc, rz, body)],
            rows = [
                cc := capacitors("CC", contacts = "left"),
                rz := resistors("RZ", body := rail("vss"), turned = ["RZ"]),
            ],
        ),
    ],
)
"""


def place(layout: Layout) -> NativeRows:
    """The capacitor's row, its contacts on the left, above the
    resistor's, turned a half: placed from a diagram of rows alone, as the
    drawing step places them (`case_drawing.rows`)."""
    return case_drawing.rows(layout, "capacitor_case.stk", text=_ROWS)
