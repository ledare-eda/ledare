# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows' fixtures' DAC's rows of cells lined up, as cells_line_up.stk states them.

Its arrays above its comparator, their gap unpinned, each array's top
plate's pin lined up with the comparator's input of its net, which joins
nothing; and every pin of the rows' cells passed through as the block's,
each port's row by row, left to right, as the diagram's `pass_through`
passes them.
"""

# Each port that the cells join, sorted, with the rows of cells that hold
# its pins, in their order.
_PORTS = [
    ("topn", ["arrays", "comparator"]),
    ("topp", ["arrays", "comparator"]),
    ("vdd", ["comparator"]),
    ("vss", ["arrays", "comparator"]),
]

def layout():
    """The rows of cells, their line-ups and their pins."""
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    comparator = cells("comparator", "XC")
    line_up(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    line_up(contact_set("comparator", "topn"), contact_set(right("arrays"), "topn"))
    place_rows([arrays, comparator])
    for port, rows in _PORTS:
        for row in rows:
            for pin in contacts(row, port):
                export(port, pin)
