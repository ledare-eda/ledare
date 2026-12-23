# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A cell's rail pin continued on a layer other than its own."""

def layout():
    """The refused statement."""
    place_rows([cell("comparator", part("XC"))])
    rail = route_point("vss_rail", source = "comparator.XC.vss")
    segment(
        "vss_right",
        rail,
        boundary("vss_right_edge", layer = "m2", side = "right"),
        layer = "m2",
        direction = "right",
        continues = True,
    )
