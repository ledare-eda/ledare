# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A column held within a row of cells, and ordered against a cell's pin.

The DAC's comparator above its arrays, abutting, its pins of vdd passed
through as the block's, which no node of the graph is. A column of vdd on
m4 crosses the comparator's row from the cell's bottom edge to its top,
held within the row's bound by its points, as a diagram holds a column
written between a row of cells' ends, and ordered right of the
comparator's pin of vdd, of their own shapes, against the pin's support,
which stands for its terminal as the rows place it.
"""

def layout():
    """The rows of cells, their meets, the column and its holds."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn")))
    place_rows(
        [comparator, arrays],
        gaps = [exact_gap(comparator, arrays, 0)],
    )
    pins = contacts(comparator, net("vdd"))
    top = boundary("vdd_top", layer = "m4", side = "top")
    bottom = boundary("vdd_bottom", layer = "m4", side = "bottom")
    column = segment("vdd_column", bottom, top, layer = "m4", direction = "up")
    within(column, bound(comparator), points = True)
    left_to_right(support(pins[0]), column, own = True)
    return interface(
        exports = [
            expose(port("vdd"), sites = {"cell": pins[0], "column": run(column)}),
        ],
        requires_from_parent = [
            connect(port("vdd"), all_sites = True),
        ],
    )
