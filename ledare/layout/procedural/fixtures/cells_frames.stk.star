# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A meet that joins rows of cells of two frames side by side, which the
host refuses, as the rows' placement does: frames side by side place rows
of cells, each frame's meets its own, but stand as far apart as the rules
between their shapes ask."""

def layout():
    """The refused statement."""
    comparator = cell("comparator", part("XC"))
    first = frame("first", [comparator])
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    second = frame("second", [arrays])
    meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    place_rows([first, second], align = "top")
