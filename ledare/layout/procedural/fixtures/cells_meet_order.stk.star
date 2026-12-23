# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A meet whose first set is of the row below."""

def layout():
    """The refused statement."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    meet(contact_set(left(arrays), net("topp")), contact_set(comparator, net("topp")))
    place_rows([comparator, arrays], gaps = [exact_gap(comparator, arrays, 0)])
