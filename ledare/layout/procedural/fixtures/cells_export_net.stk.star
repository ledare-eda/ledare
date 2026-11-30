# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A cell's pin passed through as a pin of another net's port."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    meet(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    meet(contact_set("comparator", "topn"), contact_set(right("arrays"), "topn"))
    place_rows([comparator, arrays], gaps = [exact_gap("comparator", "arrays", 0)])
    [vdd] = contacts("comparator", "vdd")
    export("vss", vdd)
