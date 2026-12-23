# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A cell's rail pin continued both ways from one terminal, which the lowering would refuse."""

def layout():
    """The refused statement."""
    place_rows([cell("comparator", part("XC"))])
    rail = route_point("vss_rail", source = "comparator.XC.vss")
    segment(
        "vss_left",
        rail,
        boundary("vss_left_edge", layer = "m1", side = "left"),
        layer = "m1",
        direction = "left",
        continues = True,
    )
    segment(
        "vss_right",
        rail,
        boundary("vss_right_edge", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
