# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture of a script's subcells side by side in one row of cells,
beside an instance: sliced.stk.star's three calls of `slice(i)`, each
placing a call of `unit(i)`, Mi over its tap, in one row, the middle one
mirrored, and X3, the block drawn from its own script, at the row's right.
The block's own layout passes each gate's and drain's pin through, X3's
among them, and joins the four cells' grounds' pins on m4, left to right.
A subcell without an axis of its own, which draws no member of a pair,
stands among other cells of its row as a placed block's cell does."""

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

def unit(i):
    """Mi over its tap; its gate's, its drain's and its ground's columns its pins.

    Args:
      i: the transistor's index.

    Returns:
      The authored physical interface.
    """
    gate_net, drain_net = "g%d" % i, "d%d" % i
    m = row("m", "M%d" % i, sd = "down")
    ground_row = rail("ground", net("vss"))
    place_rows([
        m,
        ground_row,
    ])

    # Its gate rises on m3 from its access above the row to the cell's top
    # edge, and its drain falls on m3 to its bottom edge.
    [g] = gate(m, net(gate_net))
    reach = access("g_reach", g, layer = "m3", side = "up")
    gate_column = segment(
        "g_column",
        reach.landing,
        boundary("g_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
        min_width = PIN_WIDTH,
    )
    foot, drain_column = _drain(contacts(m, net(drain_net)))

    # Each source contact strapped down to a pin of its own on the tap's rail.
    for k, contact in enumerate(contacts(m, net("vss"))):
        at_pin = route_point("vss_rail%d" % k, source = "ground.rail")
        segment("vss_strap%d" % k, contact, at_pin, layer = "m1", direction = "down")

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
            expose(net(gate_net), gate_column),
            expose(net(drain_net), drain_column),
            expose(net("vss"), ground),
        ],
    )

def slice(i):
    """The call of `unit` with the same index, alone in its row of cells.

    Each of its pins is passed through as the slice's.

    Args:
      i: the transistor's index.
    """
    unit_row = cell("unit", subcell(unit, i))
    place_rows([unit_row])
    return interface(
        exports = [expose(net(signal), contacts(unit_row, net(signal))[0]) for signal in ("g%d" % i, "d%d" % i, "vss")],
    )

def layout():
    """The slices side by side, the middle one mirrored, beside X3, their pins and the ground joined.

    Returns:
      The authored physical interface.
    """
    middle = subcell(slice, 1)
    row_row = cells(
        "row",
        [subcell(slice, 0), middle, subcell(slice, 2), part("X3")],
        mirrored = [middle],
    )
    place_rows([row_row])

    # Each gate's and drain's pin passed through as the block's, X3's too.
    ports = [
        expose(port(signal), contacts(row_row, net(signal))[0])
        for signal in ("g0", "g1", "g2", "d0", "d1", "d2", "inp", "inn", "outp", "outn")
    ]

    # The grounds' pins, one of each cell, left to right, landed on m4 and
    # joined by runs across, the first of which is the block's pin.
    lands = [land("vss_land%d" % k, at_pin, top = "m4") for k, at_pin in enumerate(contacts(row_row, net("vss")))]
    joins = [
        segment("vss_join%d" % k, lands[k], lands[k + 1], layer = "m4", direction = "right")
        for k in range(len(lands) - 1)
    ]
    ports.append(expose(port("vss"), joins[0]))
    return interface(exports = ports)
