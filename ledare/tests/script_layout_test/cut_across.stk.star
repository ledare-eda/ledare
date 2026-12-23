# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture of symmetry across a script's cut: the input pair M1 and
M2 above M3 and M4, whose gates its drains drive, cut between their rows
across the block's axis into two subcells, `upper` and `lower`, each drawing
its pair about its own axis, at its x = 0, with drawn.stk.star's
construction and a ground's column at each end of its tap's rail, the right
side the image of the left. Each stands alone in its row of cells, mirrored,
with that axis on the block's; the block's own routing joins the pins that
cross the cut, each of upper's drains to the gate of lower's that it drives
and each ground's column to the one below it, one side the image of the
other, which its symmetry test compares as any wire."""

# The width of the subcells' pin columns on m3, at which the block lands on
# them from m4: a via's pad wide (decisions/routing.md, "A block whose pins a
# parent lands on draws its pin columns a via's pad wide, ..."), 330 nm on
# sky130A, where m3's least is 300; on gf180mcuD m3's least, which a pad
# fits exactly.
PIN_WIDTH = {"gf180mcuD": 0, "sky130A": 330}[pdk()]

def _gate(signal, terminal):
    """The gate `terminal` of `signal`, reached on m3 above the row.

    Gives its access and its column up to the cell's top edge.
    """
    reach = access(signal + "_reach", terminal, layer = "m3", side = "up")
    top = boundary(signal + "_top", layer = "m3", side = "top")
    column = segment(
        signal + "_column",
        reach.landing,
        top,
        layer = "m3",
        direction = "up",
        min_width = PIN_WIDTH,
    )
    return reach, column

def _drain(signal, drains):
    """The drain's contacts `drains`, of `signal`, left below the row.

    A drain of several contacts is collected on m2 and landed up to m3 on
    its track, one of a contact is reached on m3: a choice by the sizes.
    Gives the things made, its foot on m3 and its column down from the foot
    to the cell's bottom edge.
    """
    if len(drains) > 1:
        track = collect(signal + "_track", drains, layer = "m2", side = "down")
        foot = land(signal + "_foot", track, top = "m3")
        made = [track, foot]
    else:
        reach = access(signal + "_reach", drains[0], layer = "m3", side = "down")
        foot = reach.landing
        made = [reach]
    bottom = boundary(signal + "_bottom", layer = "m3", side = "bottom")
    column = segment(
        signal + "_column",
        foot,
        bottom,
        layer = "m3",
        direction = "down",
        min_width = PIN_WIDTH,
    )
    return made + [column], foot, column

def _pair(devices, gates, drains):
    """A pair, `devices`, over its tap, and its pins, as a subcell draws it.

    `gates` and `drains` are the nets of the left transistor's gate and
    drain and of the right one's. The left gate rises on m3 to the cell's
    top edge, the left drain falls on m3 to its bottom edge, and the tap's
    rail, continued on m1 beyond the row's left end, rises on m3 to the top
    edge; the right side is the image of the left about the row's axis, the
    subcell's x = 0. Each net is a pin, which the block joins or passes
    through.
    """
    pair = row("pair", devices, sd = "down")
    ground_row = rail("ground", net("vss"))
    place_rows([
        pair,
        ground_row,
    ])
    gate_net, gate_image = gates
    drain_net, drain_image = drains

    [left_gate] = gate(pair, net(gate_net))
    [right_gate] = gate(pair, net(gate_image))
    left_drains = contacts(pair, net(drain_net))
    right_drains = contacts(pair, net(drain_image))

    gate_reach, gate_column = _gate(gate_net, left_gate)
    drain_made, foot, drain_column = _drain(drain_net, left_drains)

    # Each source contact strapped down to a pin of its own on the tap's rail.
    for i, contact in enumerate(contacts(pair, net("vss"))):
        at_pin = route_point("vss_rail%d" % i, source = "ground.rail")
        segment("vss_strap%d" % i, contact, at_pin, layer = "m1", direction = "down")

    # The ground's column beyond the row's left end, from a via on an m1
    # extension that continues the tap's rail, up to the cell's top edge.
    start = route_point("vss_rail_start", source = "ground.rail")
    end = route_point("vss_rail_end", source = "ground.rail")
    landing = via("vss_landing", bottom = "m1", top = "m3")
    rail_on = segment(
        "vss_rail_on",
        start,
        landing,
        layer = "m1",
        direction = "left",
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

    # The right side, the image of the left about the axis between the
    # gates: each drain contact with its image's at its mirror place, and the
    # rail's left end with its right.
    side = image(
        "right",
        [gate_reach, gate_column] + drain_made + [rail_on, landing, ground],
        kind = "mirror_x",
        attach = dict(
            [(left_gate, right_gate), (start, end)] + list(zip(left_drains, reversed(right_drains))),
        ),
        about = (left_gate, right_gate),
    )

    # The drains' feet between the row and its tap, and on m3 the ground's
    # columns outside the gates' and the drains'.
    top_to_bottom(bound(pair), foot, bound(ground_row), name = "left_lane")
    top_to_bottom(bound(pair), side.counterpart(foot), bound(ground_row), name = "right_lane")
    left_to_right(ground, gate_column, layers = ["m3"], name = "ground_gate")
    left_to_right(ground, foot, layers = ["m3"], name = "ground_foot")
    left_to_right(ground, drain_column, layers = ["m3"], name = "ground_drain")
    left_to_right(side.counterpart(gate_column), side.counterpart(ground), layers = ["m3"], name = "gate_ground")
    left_to_right(side.counterpart(foot), side.counterpart(ground), layers = ["m3"], name = "foot_ground")
    left_to_right(side.counterpart(drain_column), side.counterpart(ground), layers = ["m3"], name = "drain_ground")

    # The drains' tracks keep the PDK's least space on m3, as drawn's do.
    allow_min_space(nets = [net(drain_net)], layers = ["m3"], why = "the fixture's drains keep the least space")
    allow_min_space(nets = [net(drain_image)], layers = ["m3"], why = "the fixture's drains keep the least space")
    return interface(
        exports = [
            expose(net(gate_net), gate_column),
            expose(net(gate_image), side.counterpart(gate_column)),
            expose(net(drain_net), drain_column),
            expose(net(drain_image), side.counterpart(drain_column)),
            expose(net("vss"), sites = {"left": ground, "right": side.counterpart(ground)}),
        ],
    )

def upper():
    """M1 and M2, the input pair, whose drains, xn and xp, cross the cut."""
    return _pair("M1 | M2", ("inp", "inn"), ("xn", "xp"))

def lower():
    """M3 and M4, whose gates, xn and xp, upper's drains drive."""
    return _pair("M3 | M4", ("xn", "xp"), ("outn", "outp"))

def layout():
    """The two subcells, each mirrored, one above the other, their pins joined.

    Returns:
      The authored physical interface.
    """

    # Each subcell mirrored about its axis, as it stands on the block's, so
    # that the block's routes, and their images, reach mirrored subcells'
    # pins: M1 and M3 right of the axis, and M2 and M4 left of it.
    top_row = cell("top", subcell(upper), mirrored = True)
    bottom_row = cell("bottom", subcell(lower), mirrored = True)
    place_rows([
        top_row,
        bottom_row,
    ])

    # xn: upper's drain column, which falls to its bottom edge, continued
    # straight down on its own layer, m3, across the gap between the rows to
    # lower's gate column, which rises to its top edge below it: each
    # transistor's one drain stands under its gate's access, at its middle,
    # as its two fingers draw it.
    [drain] = contacts(top_row, net("xn"))
    [gate_pin] = contacts(bottom_row, net("xn"))
    xn = [segment("xn_join", drain, gate_pin, layer = "m3", direction = "down")]

    # vss: upper's left ground column joined straight down on m4 to lower's,
    # which stands below it.
    upper_ground = contacts(top_row, net("vss"))
    lower_ground = contacts(bottom_row, net("vss"))
    above_land = land("vss_above", upper_ground[0], top = "m4")
    below_land = land("vss_below", lower_ground[0], top = "m4")
    vss = [
        above_land,
        below_land,
        segment("vss_join", above_land, below_land, layer = "m4", direction = "down"),
    ]

    # The other side, the image of xn's about the axis, the centre of
    # upper's two drains: xp's join of xn's, and the right ground columns'
    # of the left's.
    [drain_image] = contacts(top_row, net("xp"))
    image(
        "right",
        xn + vss,
        kind = "mirror_x",
        attach = {
            drain: drain_image,
            gate_pin: contacts(bottom_row, net("xp"))[0],
            upper_ground[0]: upper_ground[-1],
            lower_ground[0]: lower_ground[-1],
        },
        about = (drain, drain_image),
    )

    # Each port's pins at the block's edges, passed through: the gates' and
    # the ground's of `upper`, at its top edge, and the drains' of `lower`,
    # at its bottom edge.
    vss_pins = contacts(top_row, net("vss"))
    return interface(
        exports = [
            expose(port("inp"), contacts(top_row, net("inp"))[0]),
            expose(port("inn"), contacts(top_row, net("inn"))[0]),
            expose(port("vss"), sites = {"left": vss_pins[0], "right": vss_pins[1]}),
            expose(port("outn"), contacts(bottom_row, net("outn"))[0]),
            expose(port("outp"), contacts(bottom_row, net("outp"))[0]),
        ],
        requires_from_parent = [
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )
