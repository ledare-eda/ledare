# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A meet whose first set is of the row below."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    meet(contact_set(left("arrays"), "topp"), contact_set("comparator", "topp"))
    place_rows([comparator, arrays], gaps = [exact_gap("comparator", "arrays", 0)])
