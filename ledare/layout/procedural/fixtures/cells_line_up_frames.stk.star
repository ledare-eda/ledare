# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A line-up of rows of cells of two frames side by side, which the host
refuses, as the rows' placement does: frames side by side stand at their
gaps and alignment, which no statement of their rows moves."""

def layout():
    """The refused statement."""
    first = frame("first", [cells("comparator", "XC")])
    second = frame("second", [cells("arrays", "XP | XN", mirrored = ["XP"])])
    line_up(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    place_rows([first, second], align = "top")
