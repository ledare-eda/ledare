"""A transistor in guard rings (`ring(...)`), on rows of the tests' own:
`nmos` and `pmos`, each of two fingers, its drain stated forward-biased
or on its second ring's net where asked, which the rings' cases define
(stick/cases/rings.py); and `place`, its row between the ring's two tap
rows, in a second ring of the other region's taps where asked, placed
from a diagram of rows alone. latchup_test reads them, and the routing pictures'
ring_cases.py routes them.

The blocks are the tests' own, not a block's, as the layout and its tests
don't depend on blocks.
"""

from __future__ import annotations

from ledare.layout.layout import Layout, NativeRows
from ledare.layout.stick.cases import case_drawing
from ledare.layout.stick.cases.rings import nmos as nmos
from ledare.layout.stick.cases.rings import pmos as pmos


def place(
    layout: Layout, bulk: str, *, butted: bool = False, outer: str = ""
) -> NativeRows:
    """M1's row, `butted` where asked, between the tap rows of `bulk`,
    ringtop and bottom, which ring it (`guard`); where `outer` names a
    net, in a second ring of its taps, otop and obot (`second`): placed
    from a diagram of rows alone, as the drawing step places them
    (`case_drawing.rows`), each ring named by its top rail, as a diagram
    names it."""
    rows = [
        f'ringtop := rail("{bulk}")',
        f'row := row("M1", sd = "down", butted = {butted})',
        f'bottom := rail("{bulk}", ring = ringtop)',
    ]
    if outer:
        rows = [
            f'otop := rail("{outer}")',
            *rows,
            f'obot := rail("{outer}", ring = otop)',
        ]
    return case_drawing.rows(layout, "ring_case.stk", text=_frame(rows))


def _frame(rows: list[str]) -> str:
    """A diagram of one frame of `rows`, each a binding, top to bottom."""
    names = ", ".join(r.split(":=")[0].strip() for r in rows)
    listed = "".join(f"                {r},\n" for r in rows)
    return (
        "layout(\n    frames = [\n        frame(\n            columns = [\n"
        f"                left_end({names}),\n                right_end({names}),\n"
        f"            ],\n            rows = [\n{listed}            ],\n"
        "        ),\n    ],\n)\n"
    )
