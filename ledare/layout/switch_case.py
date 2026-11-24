"""A switch and its dummy switch (`DummySwitch`), on rows of the tests'
own: `switch`, an NMOS switch M1 from a to y, clocked by clk, and its
dummy switch MD1 on y, RATIO as wide, its drain and source both on y,
gated by clkb, clk's complement, sized as a schematic's word
`dummy_switch_size` sizes it; and `place`, the row that puts the dummy at
the switch's left end, the two sharing the diffusion on y between them,
above the taps of vss, the bulk, placed from a diagram of rows alone.
`switch` is the dummy switches' case's (stick/cases/dummy_switches.py).
techniques_test reads them.

The block is the tests' own, not a block's, as the layout and its tests
don't depend on blocks.
"""

from __future__ import annotations

from ledare.layout.layout import Layout, NativeRows
from ledare.layout.stick.cases import case_drawing
from ledare.layout.stick.cases.dummy_switches import RATIO as RATIO
from ledare.layout.stick.cases.dummy_switches import switch as switch


def place(layout: Layout, names: str = "MD1 M1") -> NativeRows:
    """The row `names`, the dummy switch at its switch's left end, sharing
    y with it, above the taps of vss: placed from a diagram of rows alone,
    as the drawing step places them (`case_drawing.rows`)."""
    text = (
        "layout(\n    frames = [\n        frame(\n"
        "            columns = [left_end(row, vss), right_end(row, vss)],\n"
        f'            rows = [row := row("{names}", sd = "down"), vss := rail("vss")],\n'
        "        ),\n    ],\n)\n"
    )
    return case_drawing.rows(layout, "switch_case.stk", text=text)
