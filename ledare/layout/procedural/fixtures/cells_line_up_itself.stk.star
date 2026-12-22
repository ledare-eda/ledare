# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A line-up of a row with itself, one half of a mirrored row by the other."""

def layout():
    """The refused statement."""
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    line_up(contact_set(left(arrays), net("vss")), contact_set(right(arrays), net("vss")))
