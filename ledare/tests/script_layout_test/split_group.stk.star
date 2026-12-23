# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture of a matched group split across subcells
(procedural_layouts.md, "Subcells"): M1 and M2, a group that asks for the
same metal and is no pair, M1 drawn by the subcell `upper` and M2 by
`lower`, one above the other, whose grounds the block's own layout joins,
as cut_across.stk.star joins its subcells' pins. Each subcell
draws two columns of vss on m4 from its tap's rail up across its row, held
within the row by their points, the left one first, so that where nothing
keeps them off its member's gate the second stands over it. Each states the
same metal of its part, its one member, at `PART`, which its own lowering
holds, keeping both columns off the gate; the block's own layout states the
group whole at "none" where `WHOLE`. At a `DEPTH` of 2, `upper` stands one
level deeper, in the subcell `outer`, which the block places.
subcells_test.py draws its variants, each from this text with its
constants rewritten.
"""

# The coverage of each subcell's statement of its part; none where "".
PART = "none"

# Whether the block's own layout states the group whole at "none".
WHOLE = True

# The level at which `upper` stands: 1, placed by the block, or 2, by `outer`.
DEPTH = 1

# The width of the subcells' pin columns on m3, at which the block lands on
# them from m4, as cut_across.stk.star's.
PIN_WIDTH = {"gf180mcuD": 0, "sky130A": 330}[pdk()]

def _column(name, start, side):
    """A pin column on m3 from `start` to the cell's `side` edge."""
    edge = boundary(name + "_edge", layer = "m3", side = side)
    return segment(
        name,
        start,
        edge,
        layer = "m3",
        direction = "up" if side == "top" else "down",
        min_width = PIN_WIDTH,
    )

def _unit(device, gate_net, drain_net):
    """`device` over its tap, with its columns, its pins and its part of the group.

    Its gate's column goes up to the top edge, its drain's down to the bottom
    edge, its ground's column beyond its row's left end, and the two columns
    of vss across the row."""
    unit = row("unit", device, sd = "down")
    ground_row = rail("ground", net("vss"))
    place_rows([
        unit,
        ground_row,
    ])
    [gate_pin] = gate(unit, net(gate_net))
    reach = access(gate_net + "_reach", gate_pin, layer = "m3", side = "up")
    gate_column = _column(gate_net + "_column", reach.landing, "top")
    drains = contacts(unit, net(drain_net))
    if len(drains) > 1:
        track = collect(drain_net + "_track", drains, layer = "m2", side = "down")
        foot = land(drain_net + "_foot", track, top = "m3")
    else:
        foot = access(drain_net + "_reach", drains[0], layer = "m3", side = "down").landing
    drain_column = _column(drain_net + "_column", foot, "bottom")
    top_to_bottom(bound(unit), foot, bound(ground_row), name = "drain_lane")

    # Each source contact strapped down to a pin of its own on the tap's rail.
    for i, contact in enumerate(contacts(unit, net("vss"))):
        at_pin = route_point("vss_rail%d" % i, source = "ground.rail")
        segment("vss_strap%d" % i, contact, at_pin, layer = "m1", direction = "down")

    # The ground's column beyond the row's left end, from a via on an m1
    # extension that continues the tap's rail, up to the cell's top edge.
    landing = via("vss_landing", bottom = "m1", top = "m3")
    segment(
        "vss_rail_on",
        route_point("vss_rail_start", source = "ground.rail"),
        landing,
        layer = "m1",
        direction = "left",
        continues = True,
    )
    ground = _column("vss_column", landing, "top")
    left_to_right(ground, gate_column, layers = ["m3"], name = "ground_gate")
    left_to_right(ground, foot, layers = ["m3"], name = "ground_foot")
    left_to_right(ground, drain_column, layers = ["m3"], name = "ground_drain")

    # The two columns of vss across the row on m4, each from a via on the
    # tap's rail, held within the row by their points.
    crossing = []
    for name in ["vss_across", "vss_beside"]:
        rail_pin = route_point(name + "_rail", source = "ground.rail")
        column = segment(
            name,
            via(name + "_foot", bottom = "m1", top = "m4", at = rail_pin),
            boundary(name + "_top", layer = "m4", side = "top"),
            layer = "m4",
            direction = "up",
        )
        within(column, bound(unit), points = True)
        crossing.append(column)
    left_to_right(crossing[0], crossing[1], layers = ["m4"], own = True)

    if PART:
        same_metal([part(device)], coverage = PART)
    return interface(
        exports = [
            expose(net(gate_net), gate_column),
            expose(net(drain_net), drain_column),
            expose(net("vss"), ground),
        ],
    )

def upper():
    """M1, of the gate ga and the drain a."""
    return _unit("M1", "ga", "a")

def lower():
    """M2, of the gate gb and the drain b."""
    return _unit("M2", "gb", "b")

def outer():
    """`upper`, its pins passed through."""
    inner = cell("inner", subcell(upper))
    place_rows([inner])
    return interface(
        exports = [expose(net(signal), contacts(inner, net(signal))[0]) for signal in ["ga", "a", "vss"]],
    )

def layout():
    """The two subcells, one above the other, and the group whole.

    Their grounds are joined, and their other pins passed through.

    Returns:
      The authored physical interface.
    """
    top = cell("top", subcell(upper if DEPTH == 1 else outer))
    bottom = cell("bottom", subcell(lower))
    place_rows([
        top,
        bottom,
    ])

    # vss: upper's ground column joined straight down on m4 to lower's.
    above_land = land("vss_above", contacts(top, net("vss"))[0], top = "m4")
    below_land = land("vss_below", contacts(bottom, net("vss"))[0], top = "m4")
    segment("vss_join", above_land, below_land, layer = "m4", direction = "down")

    if WHOLE:
        same_metal([part("M1"), part("M2")], coverage = "none")
    return interface(
        exports = [expose(port(signal), contacts(top, net(signal))[0]) for signal in ("ga", "a", "vss")] +
                  [expose(port(signal), contacts(bottom, net(signal))[0]) for signal in ("gb", "b")],
    )
