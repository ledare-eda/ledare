# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture of a script's subcells that are calls of functions with
arguments: three transistors, each drawn by a call of `unit` with its
index, Mi over its tap, as quarter.stk.star's `one`, placed by a call of
`slice` with the same index, which passes its pins through, two levels deep.
The block's own layout places the three slices one above the other, the
middle one mirrored, passes each gate's and drain's pin through, and joins
the three grounds' pins on m4: the outer two's straight down, at the right,
and the mirrored one's, at the left, across to them. Each call is a cut of
its own, named after its function and its arguments, `slice(1)`."""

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
    """The three slices, the middle one mirrored, their pins and the ground joined.

    Returns:
      The authored physical interface.
    """
    middle = subcell(slice, 1)
    rows = [
        cell("top", subcell(slice, 0)),
        cell("middle", middle, mirrored = True),
        cell("bottom", subcell(slice, 2)),
    ]
    place_rows(rows)

    # Each gate's and drain's pin passed through as the block's.
    ports = [
        expose(port(signal), contacts(row, net(signal))[0])
        for i, row in enumerate(rows)
        for signal in ("g%d" % i, "d%d" % i)
    ]

    # The grounds' pins landed on m4: the outer slices', at the right,
    # joined straight down through a junction level with the middle one's,
    # at the left, which a run across joins.
    [top, middle_pin, bottom] = [contacts(row, net("vss"))[0] for row in rows]
    top_land = land("vss_top", top, top = "m4")
    middle_land = land("vss_middle", middle_pin, top = "m4")
    bottom_land = land("vss_bottom", bottom, top = "m4")
    tee = junction("vss_tee", layer = "m4")
    segment("vss_down", top_land, tee, layer = "m4", direction = "down")
    spine = segment("vss_spine", tee, bottom_land, layer = "m4", direction = "down")
    segment("vss_across", middle_land, tee, layer = "m4", direction = "right")
    ports.append(expose(port("vss"), spine))
    return interface(exports = ports)
