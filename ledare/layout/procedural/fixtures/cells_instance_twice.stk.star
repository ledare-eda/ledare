# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An instance placed by two rows of cells, refused at the second."""

def layout():
    """The refused statement."""
    cells("comparator", "XC XP")
    cells("arrays", "XP | XN", mirrored = [part("XP")])
