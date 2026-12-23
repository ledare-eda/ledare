# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A correspondence over a row of cells' pins, as Stick's expansion writes
a diagram's symmetry statement over a row of cells: the comparator's
inputs, each landed on from m4, their vias paired about the two pins; and
its supply pin, passed through as the block's pin, which it compares and
gives no image as placed, listed so (`Expanded.unpaired`)."""

def layout():
    """The comparator, its inputs' landings, their correspondence and its supply."""
    comparator = cell("comparator", part("XC"))
    place_rows([comparator])
    [topp] = contacts(comparator, net("topp"))
    [topn] = contacts(comparator, net("topn"))
    [vdd] = contacts(comparator, net("vdd"))
    correspondence(
        "inputs",
        [(land("topp_land", topp, top = "m4"), land("topn_land", topn, top = "m4"))],
        kind = "mirror_x",
        about = (topp, topn),
        unpaired = [vdd],
    )
    return interface(exports = [expose(port("vdd"), vdd)])
