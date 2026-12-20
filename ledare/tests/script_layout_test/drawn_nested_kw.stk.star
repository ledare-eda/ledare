# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture block drawn from a script with nested subcells two levels
deep where the inner subcell takes a keyword argument (`subcell(pair,
side = "left")`), so its cut name (`pair(side=left)`) contains `=` and
exercises pipe-delimited `--callee-bindings` handling end to end."""

_NETS = ["inp", "inn", "outn", "outp", "vss"]

PIN_WIDTH = {"gf180mcuD": 0, "sky130A": 330}[pdk()]

def _gate(net, terminal):
    reach = access(net + "_reach", terminal, layer = "m3", side = "up")
    top = boundary(net + "_top", layer = "m3", side = "top")
    column = segment(
        net + "_column",
        reach.landing,
        top,
        layer = "m3",
        direction = "up",
        min_width = PIN_WIDTH,
    )
    return reach, column

def _drain(net, drains):
    if len(drains) > 1:
        track = collect(net + "_track", drains, layer = "m2", side = "down")
        foot = land(net + "_foot", track, top = "m3")
        made = [track, foot]
    else:
        reach = access(net + "_reach", drains[0], layer = "m3", side = "down")
        foot = reach.landing
        made = [reach]
    bottom = boundary(net + "_bottom", layer = "m3", side = "bottom")
    column = segment(
        net + "_column",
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
    """
    if opts.get("side") != "left":
        fail("unexpected opts %r" % (opts,))
    place_rows([
        row("pair", "M1 | M2", sd = "down"),
        rail("ground", "vss"),
    ])

    [inp] = gate("pair", "inp")
    [inn] = gate("pair", "inn")
    outn = contacts("pair", "outn")
    outp = contacts("pair", "outp")

    gate_reach, gate_column = _gate("inp", inp)
    drain_made, foot, drain_column = _drain("outn", outn)

    side_img = image(
        "outp_side",
        [gate_reach, gate_column] + drain_made,
        kind = "mirror_x",
        attach = dict([(inp, inn)] + list(zip(outn, reversed(outp)))),
        about = (inp, inn),
    )

    for i, contact in enumerate(contacts("pair", "vss")):
        pin = terminal("vss_rail%d" % i, source = "ground.rail")
        segment("vss_strap%d" % i, contact, pin, layer = "m1", direction = "down")

    landing = via("vss_landing", bottom = "m1", top = "m3")
    segment(
        "vss_rail_on",
        terminal("vss_rail_end", source = "ground.rail"),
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

    export("inp", gate_column)
    export("inn", side_img.counterpart(gate_column))
    export("outn", drain_column)
    export("outp", side_img.counterpart(drain_column))
    export("vss", ground)

    above(bound("pair"), foot, bound("ground"), name = "outn_lane")
    above(bound("pair"), side_img.counterpart(foot), bound("ground"), name = "outp_lane")
    left_of(side_img.counterpart(gate_column), ground, layers = ["m3"], name = "gate_ground")
    left_of(side_img.counterpart(foot), ground, layers = ["m3"], name = "foot_ground")
    left_of(side_img.counterpart(drain_column), ground, layers = ["m3"], name = "drain_ground")

    least_spaces(nets = ["outn"], layers = ["m3"], why = "the fixture's drains keep the least space")
    least_spaces(nets = ["outp"], layers = ["m3"], why = "the fixture's drains keep the least space")

def outer():
    """Places the keyword-argument subcell `pair(side=left)` mirrored."""
    inner = subcell(pair, side = "left")
    place_rows([cells("core", inner, mirrored = [inner.name])])
    for net in _NETS:
        for pin in contacts("core", net):
            export(net, pin)

def layout():
    """Places `outer`, passes pins through, and states equal gate metal."""
    place_rows([cells("whole", outer)])
    for net in _NETS:
        for pin in contacts("whole", net):
            export(net, pin)

    same_metal(["M1", "M2"], coverage = "equal")
