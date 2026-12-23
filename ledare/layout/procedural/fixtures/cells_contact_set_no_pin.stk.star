# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A set of pins of a net that none of its instances joins."""

def layout():
    """The refused statement."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    contact_set(right(arrays), net("topp"))
