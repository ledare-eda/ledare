# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A landing on a cell's pin that doesn't rise from the pin's metal."""

def layout():
    """The refused statement."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn")))
    place_rows([comparator, arrays], gaps = [exact_gap(comparator, arrays, 0)])
    [vdd] = contacts(comparator, net("vdd"))
    land("vdd_rise", vdd, top = "m1")
