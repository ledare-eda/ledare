# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A set of pins of a row that is no row of cells."""

def layout():
    """The refused statement."""
    rail("ground", "vss")
    contact_set("ground", "vss")
