# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture block drawn from a script with nested subcells two levels
deep where the inner subcell takes a keyword argument (`subcell(pair,
side = "left")`), so its cut name (`pair(side=left)`) contains `=` and
exercises keyword-argument subcell provenance merging end to end."""

_NETS = ["inp", "inn", "outn", "outp", "vss"]

PIN_WIDTH = {"gf180mcuD": 0, "sky130A": 330}[pdk()]

def _gate(signal, terminal):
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

def pair(**opts):
    """The pair's rows and routes, parameterised by keyword argument `side`.

    Args:
      **opts: Keyword arguments forwarded from `subcell(pair, side = "left")`.

    Returns:
      The authored physical interface.
    """
    if opts.get("side") != "left":
        fail("unexpected opts %r" % (opts,))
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

    side_img = image(
        "outp_side",
        [gate_reach, gate_column] + drain_made,
        kind = "mirror_x",
        attach = dict([(inp, inn)] + list(zip(outn, reversed(outp)))),
        about = (inp, inn),
    )

    for i, contact in enumerate(contacts(pair_row, net("vss"))):
        at_pin = route_point("vss_rail%d" % i, source = "ground.rail")
        segment("vss_strap%d" % i, contact, at_pin, layer = "m1", direction = "down")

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

    top_to_bottom(bound(pair_row), foot, bound(ground_row), name = "outn_lane")
    top_to_bottom(bound(pair_row), side_img.counterpart(foot), bound(ground_row), name = "outp_lane")
    left_to_right(side_img.counterpart(gate_column), ground, layers = ["m3"], name = "gate_ground")
    left_to_right(side_img.counterpart(foot), ground, layers = ["m3"], name = "foot_ground")
    left_to_right(side_img.counterpart(drain_column), ground, layers = ["m3"], name = "drain_ground")

    allow_min_space(nets = [net("outn")], layers = ["m3"], why = "the fixture's drains keep the least space")
    allow_min_space(nets = [net("outp")], layers = ["m3"], why = "the fixture's drains keep the least space")
    return interface(
        exports = [
            expose(net("inp"), gate_column),
            expose(net("inn"), side_img.counterpart(gate_column)),
            expose(net("outn"), drain_column),
            expose(net("outp"), side_img.counterpart(drain_column)),
            expose(net("vss"), ground),
        ],
    )

def outer():
    """Places the keyword-argument subcell `pair(side=left)` mirrored.

    Returns:
      The authored physical interface.
    """
    inner = subcell(pair, side = "left")
    core = cell("core", inner, mirrored = True)
    place_rows([core])
    return interface(
        exports = [expose(net(signal), contacts(core, net(signal))[0]) for signal in _NETS],
    )

def layout():
    """Places `outer`, passes pins through, and states equal gate metal.

    Returns:
      The authored physical interface.
    """
    whole = cell("whole", subcell(outer))
    place_rows([whole])
    same_metal([part("M1"), part("M2")], coverage = "equal")
    return interface(
        exports = [expose(port(signal), contacts(whole, net(signal))[0]) for signal in _NETS],
    )
