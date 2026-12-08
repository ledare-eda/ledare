# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Refusal probe: a script subcell calling `top_to_bottom(axis = "top")` over
side-by-side `M1 / M2` with no `|` and no mirror correspondence must receive no
pair credit from `top_to_bottom` alone and be refused."""

def core():
    """Draws M1 / M2 side by side under a rail named as `axis`, with no mirror pairing."""
    top_to_bottom(axis = "top")
    place_rows([
        rail("top", "vss"),
        row("pair", "M1 / M2", sd = "up"),
    ])
    for net in ["inp", "inn"]:
        for pin in gate("pair", net):
            export(net, pin)
    for net in ["outn", "outp"]:
        route = collect(net + "_track", contacts("pair", net), layer = "m2", side = "up")
        export(net, route.buses[0], run = True)
    for k, s in enumerate(contacts("pair", "vss")):
        pin = terminal("ground%d" % k, source = "top.rail")
        segment("ground_strap%d" % k, s, pin, layer = "m1", direction = "up")
    export("vss", terminal("ground_pin", source = "top.rail"))

def layout():
    """Places `core` beside an unmirrored bias transistor."""
    place_rows([
        cells("stage", core),
        row("bias", "M5", sd = "down"),
        rail("bias_ground", "vss"),
    ])
    for net in ["inp", "inn", "outn", "outp", "vss"]:
        for pin in contacts("stage", net):
            export(net, pin)
    export("bias", gate("bias", "bias")[0])
