# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows' fixtures' DAC's rows of cells, as cells_dac.stk states them.

Its comparator above its arrays, abutting, each array's top plate's pin
meeting the comparator's input of its net; the arrays' fill exclusions
merged; and every pin of the rows' cells passed through as the block's,
each port's row by row, left to right, as the diagram's `pass_through`
passes them.
"""

# Each port that the cells join, sorted, with the rows of cells that hold
# its pins, in their order.
_PORTS = [
    ("topn", ["comparator", "arrays"]),
    ("topp", ["comparator", "arrays"]),
    ("vdd", ["comparator"]),
    ("vss", ["comparator", "arrays"]),
]

def layout():
    """The rows of cells, their meets, their fill's exclusion and their pins."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    meet(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    meet(contact_set("comparator", "topn"), contact_set(right("arrays"), "topn"))
    exclude_fill("arrays", why = "the arrays' areas, merged over the gap between them")
    place_rows(
        [comparator, arrays],
        gaps = [exact_gap("comparator", "arrays", 0)],
    )
    for port, rows in _PORTS:
        for row in rows:
            for pin in contacts(row, port):
                export(port, pin)
