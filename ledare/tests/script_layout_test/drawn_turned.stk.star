# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture block drawn from a script with a subcell turned: its pair,
the construction of the block's own script, drawn.stk.star, drawn apart as
the subcell `pair`, which the block's own layout places alone in a row of
cells, turned a half, its gates' pins at the block's bottom edge and its
drains' at its top, passing each of its pins through as the block's. A
subcell that draws a pair turns a half or not at all, as its axis stays on
the block's."""

# The block's ports, each of whose pins the block passes through.
_NETS = ["inp", "inn", "outn", "outp", "vss"]

# The width of its pins' columns on m3, at which its parent lands on them
# from m4: a via's pad wide (decisions/routing.md, "A block whose pins a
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
    its track, one of a contact is reached on m3: a choice by the sizes,
    by the fingers that the parameters give. Gives the things made, its
    foot on m3 and its column down from the foot to the cell's bottom edge.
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

def pair():
    """The pair's rows and routes, M2's the image of M1's, and its pins.

    Returns:
      The authored physical interface.
    """
    pair_row = row("pair", "M1 | M2", sd = "down")
    ground_row = rail("ground", net("vss"))
    place_rows([
        pair_row,
        ground_row,
    ])

    [inp] = gate(pair_row, net("inp"))
    [inn] = gate(pair_row, net("inn"))
    outn = contacts(pair_row, net("outn"))
    outp = contacts(pair_row, net("outp"))

    gate_reach, gate_column = _gate("inp", inp)
    drain_made, foot, drain_column = _drain("outn", outn)

    # M2's gate and drain, the images of M1's about the axis between the gates:
    # each contact of outn with outp's at its mirror place, the outermost with
    # the outermost.
    side = image(
        "outp_side",
        [gate_reach, gate_column] + drain_made,
        kind = "mirror_x",
        attach = dict([(inp, inn)] + list(zip(outn, reversed(outp)))),
        about = (inp, inn),
    )

    # Each source contact strapped down to a pin of its own on the tap's rail.
    for i, contact in enumerate(contacts(pair_row, net("vss"))):
        at_pin = route_point("vss_rail%d" % i, source = "ground.rail")
        segment("vss_strap%d" % i, contact, at_pin, layer = "m1", direction = "down")

    # The ground's column, beyond the row's right end, from a via on an m1
    # extension that continues the tap's rail up to the cell's top edge, its
    # whole run the ground's pin, at which a parent's wire joins it at any
    # height.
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

    # The drains' feet between the row and its tap, and on m3 M2's columns and
    # foot left of the ground's column.
    top_to_bottom(bound(pair_row), foot, bound(ground_row), name = "outn_lane")
    top_to_bottom(bound(pair_row), side.counterpart(foot), bound(ground_row), name = "outp_lane")
    left_to_right(side.counterpart(gate_column), ground, layers = ["m3"], name = "gate_ground")
    left_to_right(side.counterpart(foot), ground, layers = ["m3"], name = "foot_ground")
    left_to_right(side.counterpart(drain_column), ground, layers = ["m3"], name = "drain_ground")

    # The drains' tracks keep the PDK's least space on m3, a relaxation of each
    # drain stated by a call of its own, its image's after it, which the host
    # checks after the run and the drawing states with the others in one call.
    allow_min_space(nets = [net("outn")], layers = ["m3"], why = "the fixture's drains keep the least space")
    allow_min_space(nets = [net("outp")], layers = ["m3"], why = "the fixture's drains keep the least space")
    return interface(
        exports = [
            expose(net("inp"), gate_column),
            expose(net("inn"), side.counterpart(gate_column)),
            expose(net("outn"), drain_column),
            expose(net("outp"), side.counterpart(drain_column)),
            expose(net("vss"), ground),
        ],
    )

def layout():
    """The pair's subcell, turned a half, and each of its pins passed through."""
    core = cell("core", subcell(pair), turned = 180)
    place_rows([core])
    return interface(
        exports = [expose(port(signal), contacts(core, net(signal))[0]) for signal in _NETS],
    )
