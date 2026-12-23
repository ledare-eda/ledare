# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A cell's pin that nothing meets and no export passes."""

def layout():
    """The refused statement."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn")))
    place_rows([comparator, arrays], gaps = [exact_gap(comparator, arrays, 0)])
    route_point("vdd_pin", source = "comparator.XC.vdd")
