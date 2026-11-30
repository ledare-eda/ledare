# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An export of a cell's pin with parts, which make one pin with a segment alone."""

def layout():
    """The refused statement."""
    place_rows([cells("comparator", "XC")])
    rail = terminal("vss_rail", source = "comparator.XC.vss")
    export("vss", rail, parts = [rail])
