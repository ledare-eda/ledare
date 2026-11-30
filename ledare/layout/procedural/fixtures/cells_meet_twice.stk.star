# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A set that meets two others."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    meet(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    meet(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
