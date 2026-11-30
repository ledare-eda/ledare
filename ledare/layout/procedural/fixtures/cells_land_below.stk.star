# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A landing on a cell's pin that doesn't rise from the pin's metal."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    meet(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    meet(contact_set("comparator", "topn"), contact_set(right("arrays"), "topn"))
    place_rows([comparator, arrays], gaps = [exact_gap("comparator", "arrays", 0)])
    [vdd] = contacts("comparator", "vdd")
    land("vdd_rise", vdd, top = "m1")
