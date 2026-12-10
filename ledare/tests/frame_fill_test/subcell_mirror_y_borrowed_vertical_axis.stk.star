# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Refusal fixture (proposals/done/frame_fill.md, step 9): a wrapper subcell `core`
places a callee `tie` that draws an unpaired `M5 | M5` (`Part.axis = True`,
`left_to_right_devices = []`) beside its own unmirrored `M1 / M2` row.
Inheriting `Part.axis = True` without mirroring `M1` and `M2` must be refused
rather than crediting `M1` and `M2` or turning on left-to-right fill."""

def tie():
    """Unpaired M5 mirrored across `|`, supplying `axis = True` with no pair credits."""
    place_rows([
        rail("bias_ground", "vss"),
        row("bias_row", "M5 | M5", sd = "up"),
    ])
    drain = collect("bias.d", contacts("bias_row", "bias"), layer = "m2", side = "up")
    gates = collect("bias.g", gate("bias_row", "bias"), layer = "m2", side = "down")
    drain_up = land("bias.d.up", drain, top = "m3")
    gates_up = land("bias.g.up", gates, top = "m3")
    trunk = segment("bias.trunk", gates_up, drain_up, layer = "m3", direction = "up")
    export("bias", trunk)
    for k, s in enumerate(contacts("bias_row", "vss")):
        pin = terminal("ground%d" % k, source = "bias_ground.rail")
        segment("ground_strap%d" % k, s, pin, layer = "m1", direction = "up")
    export("vss", terminal("ground_pin", source = "bias_ground.rail"))

def core():
    """Wrapper placing `tie` beside unmirrored `M1 / M2`."""
    place_rows([
        cells("borrowed", tie),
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

    if pdk() == "sky130A":
        segment(
            "ground_to_callee",
            terminal("ground_to_callee.bottom", source = "top.rail"),
            contacts("borrowed", "vss")[0],
            layer = "m1",
            direction = "up",
        )
    else:
        lo = via(
            "ground_to_callee.lo",
            bottom = "m1",
            top = "m4",
            at = terminal("ground_to_callee.bottom", source = "top.rail"),
        )
        hi = land("ground_to_callee.hi", contacts("borrowed", "vss")[0], top = "m4")
        segment("ground_to_callee", lo, hi, layer = "m4", direction = "up")
    for pin in contacts("borrowed", "bias"):
        export("bias", pin)
    export("vss", terminal("ground_pin", source = "top.rail"))

def layout():
    """Places `core` alone."""
    place_rows([cells("stage", core)])
    for net in ["inp", "inn", "outn", "outp", "vss", "bias"]:
        for pin in contacts("stage", net):
            export(net, pin)
