# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A meet whose second set is a whole row with an axis."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    meet(contact_set("comparator", "topp"), contact_set("arrays", "topp"))
