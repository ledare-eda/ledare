# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A meet stated after the rows are placed."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    place_rows([comparator, arrays], gaps = [exact_gap("comparator", "arrays", 0)])
    meet(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
