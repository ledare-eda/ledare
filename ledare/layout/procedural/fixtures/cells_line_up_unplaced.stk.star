# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A line-up of a row that `place_rows` doesn't take."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    line_up(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    place_rows([comparator])
