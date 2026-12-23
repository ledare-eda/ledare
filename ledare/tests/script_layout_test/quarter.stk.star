# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture of a script's subcell turned a quarter: M1 over its tap,
drawn apart as the subcell `one`, with drawn.stk.star's construction of one
side, which the block's own layout places alone in a row of cells, turned
90, its pins lying across at the block's sides, and passes through as the
block's. A subcell that draws no pair turns a quarter as a placed block
does; one that draws a pair turns a half or not at all."""

# The width of its pins' columns on m3: a via's pad wide (decisions/
# routing.md, "A block whose pins a parent lands on draws its pin columns a
# via's pad wide, ..."), 330 nm on sky130A, where m3's least is 300; on
# gf180mcuD m3's least, which a pad fits exactly.
PIN_WIDTH = {"gf180mcuD": 0, "sky130A": 330}[pdk()]

def _drain(drains):
    """The drain's contacts `drains` left below the row.

    A drain of several contacts is collected on m2 and landed up to m3 on
    its track, one of a contact is reached on m3: a choice by the sizes.
    Gives its foot on m3 and its column down from the foot to the cell's
    bottom edge.
    """
    if len(drains) > 1:
        track = collect("d_track", drains, layer = "m2", side = "down")
        foot = land("d_foot", track, top = "m3")
    else:
        foot = access("d_reach", drains[0], layer = "m3", side = "down").landing
    bottom = boundary("d_bottom", layer = "m3", side = "bottom")
    column = segment("d_column", foot, bottom, layer = "m3", direction = "down", min_width = PIN_WIDTH)
    return foot, column

def one():
    """M1 over its tap; its gate's, its drain's and its ground's columns its pins.

    Returns:
      The authored physical interface.
    """
    m = row("m", "M1", sd = "down")
    ground_row = rail("ground", net("vss"))
    place_rows([
        m,
        ground_row,
    ])

    # Its gate rises on m3 from its access above the row to the cell's top
    # edge, and its drain falls on m3 to its bottom edge.
    [g] = gate(m, net("g"))
    reach = access("g_reach", g, layer = "m3", side = "up")
    gate_column = segment(
        "g_column",
        reach.landing,
        boundary("g_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
        min_width = PIN_WIDTH,
    )
    foot, drain_column = _drain(contacts(m, net("d")))

    # Each source contact strapped down to a pin of its own on the tap's rail.
    for i, contact in enumerate(contacts(m, net("vss"))):
        at_pin = route_point("vss_rail%d" % i, source = "ground.rail")
        segment("vss_strap%d" % i, contact, at_pin, layer = "m1", direction = "down")

    # The ground's column beyond the row's right end, from a via on an m1
    # extension that continues the tap's rail, up to the cell's top edge.
    landing = via("vss_landing", bottom = "m1", top = "m3")
    segment(
        "vss_rail_on",
        route_point("vss_rail_end", source = "ground.rail"),
        landing,
        layer = "m1",
        direction = "right",
        continues = True,
    )
    ground = segment(
        "vss_column",
        landing,
        boundary("vss_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
        min_width = PIN_WIDTH,
    )

    # The drain's foot between the row and its tap, and on m3 the gate's and
    # the drain's columns left of the ground's.
    top_to_bottom(bound(m), foot, bound(ground_row), name = "drain_lane")
    left_to_right(gate_column, ground, layers = ["m3"], name = "gate_ground")
    left_to_right(foot, ground, layers = ["m3"], name = "foot_ground")
    left_to_right(drain_column, ground, layers = ["m3"], name = "drain_ground")
    return interface(
        exports = [
            expose(net("g"), gate_column),
            expose(net("d"), drain_column),
            expose(net("vss"), ground),
        ],
    )

def layout():
    """The subcell, turned a quarter, and each of its pins passed through."""
    core = cell("core", subcell(one), turned = 90)
    place_rows([core])
    return interface(
        exports = [expose(port(signal), contacts(core, net(signal))[0]) for signal in ("g", "d", "vss")],
    )
