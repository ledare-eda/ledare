# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A line-up whose second set is a whole row with an axis."""

def layout():
    """The refused statement."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    line_up(contact_set(comparator, net("topp")), contact_set(arrays, net("topp")))
