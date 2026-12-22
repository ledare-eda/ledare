# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A line-up of a row that `place_rows` doesn't take."""

def layout():
    """The refused statement."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    line_up(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    place_rows([comparator])
