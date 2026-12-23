# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The comparator's ground rail, a cell's rail pin, continued on m1 to both edges, each piece a pin of its own."""

def layout():
    """The comparator, and its ground rail continued and pinned."""
    place_rows([cell("comparator", part("XC"))])
    # Each end of the rail a node of its own, from which a continuation starts.
    left_end = route_point("vss_left_end", source = "comparator.XC.vss")
    right_end = route_point("vss_right_end", source = "comparator.XC.vss")
    left = segment(
        "vss_left",
        left_end,
        boundary("vss_left_edge", layer = "m1", side = "left"),
        layer = "m1",
        direction = "left",
        continues = True,
    )
    right = segment(
        "vss_right",
        right_end,
        boundary("vss_right_edge", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    return interface(
        exports = [
            expose(port("vss"), sites = {"left": left, "right": right}),
        ],
        requires_from_parent = [
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )
