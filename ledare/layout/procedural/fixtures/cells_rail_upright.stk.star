# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The comparator turned a quarter, its ground rail upright, continued on m1 to the top and bottom edges, each piece a pin of its own."""

def layout():
    """The comparator, and its upright ground rail continued and pinned."""
    place_rows([cell("comparator", part("XC"), turned = 90)])
    # Each end of the rail a node of its own, from which a continuation starts.
    up_end = route_point("vss_up_end", source = "comparator.XC.vss")
    down_end = route_point("vss_down_end", source = "comparator.XC.vss")
    up = segment(
        "vss_up",
        up_end,
        boundary("vss_top", layer = "m1", side = "top"),
        layer = "m1",
        direction = "up",
        continues = True,
    )
    down = segment(
        "vss_down",
        down_end,
        boundary("vss_bottom", layer = "m1", side = "bottom"),
        layer = "m1",
        direction = "down",
        continues = True,
    )
    return interface(
        exports = [
            expose(port("vss"), sites = {"up": up, "down": down}),
        ],
        requires_from_parent = [
            connect(port("vss"), any_of = ["up", "down"]),
        ],
    )
