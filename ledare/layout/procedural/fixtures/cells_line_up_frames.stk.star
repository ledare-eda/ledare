# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A line-up of rows of cells of two frames side by side, which the host
refuses, as the rows' placement does: frames side by side stand at their
gaps and alignment, which no statement of their rows moves."""

def layout():
    """The refused statement."""
    comparator = cell("comparator", part("XC"))
    first = frame("first", [comparator])
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    second = frame("second", [arrays])
    line_up(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    place_rows([first, second], align = "top")
