# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Refusal fixture (proposals/done/frame_fill.md, step 9): a wrapper subcell `core`
places a callee `tie` that draws an unpaired `M5 | M5` (`Part.axis = True`,
`left_to_right_devices = []`) beside its own unmirrored `M1 / M2` row.
Inheriting `Part.axis = True` without mirroring `M1` and `M2` must be refused
rather than crediting `M1` and `M2` or turning on left-to-right fill."""

def _port_of(name, pins):
    """Build a single- or multi-site port from `pins` with any required connection."""
    if len(pins) == 1:
        return expose(port(name), pins[0]), []
    keys = ["p%d" % i for i in range(len(pins))]
    return expose(port(name), sites = {keys[i]: pins[i] for i in range(len(pins))}), [connect(port(name), all_of = keys)]

def tie():
    """Unpaired M5 mirrored across `|`, supplying `axis = True` with no pair credits.

    Returns:
      The authored physical interface.
    """
    bias_row = row("bias_row", "M5 | M5", sd = "up")
    place_rows([
        rail("bias_ground", net("vss")),
        bias_row,
    ])
    drain = collect("bias.d", contacts(bias_row, net("bias")), layer = "m2", side = "up")
    gates = collect("bias.g", gate(bias_row, net("bias")), layer = "m2", side = "down")
    drain_up = land("bias.d.up", drain, top = "m3")
    gates_up = land("bias.g.up", gates, top = "m3")
    trunk = segment("bias.trunk", gates_up, drain_up, layer = "m3", direction = "up")
    for k, s in enumerate(contacts(bias_row, net("vss"))):
        contact = terminal("ground%d" % k, source = "bias_ground.rail")
        segment("ground_strap%d" % k, s, contact, layer = "m1", direction = "up")
    return interface(
        ports = [
            expose(port("bias"), trunk),
            expose(port("vss"), terminal("ground_pin", source = "bias_ground.rail")),
        ],
    )

def core():
    """Wrapper placing `tie` beside unmirrored `M1 / M2`.

    Returns:
      The authored physical interface.
    """
    borrowed = cell("borrowed", subcell(tie))
    pair = row("pair", "M1 / M2", sd = "up")
    place_rows([
        borrowed,
        rail("top", net("vss")),
        pair,
    ])
    ports = []
    reqs = []
    for signal in ["inp", "inn"]:
        entry, req = _port_of(signal, gate(pair, net(signal)))
        ports.append(entry)
        reqs.extend(req)
    for signal in ["outn", "outp"]:
        route = collect(signal + "_track", contacts(pair, net(signal)), layer = "m2", side = "up")
        ports.append(expose(port(signal), run(route.buses[0])))
    for k, s in enumerate(contacts(pair, net("vss"))):
        contact = terminal("ground%d" % k, source = "top.rail")
        segment("ground_strap%d" % k, s, contact, layer = "m1", direction = "up")

    if pdk() == "sky130A":
        segment(
            "ground_to_callee",
            terminal("ground_to_callee.bottom", source = "top.rail"),
            contacts(borrowed, net("vss"))[0],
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
        hi = land("ground_to_callee.hi", contacts(borrowed, net("vss"))[0], top = "m4")
        segment("ground_to_callee", lo, hi, layer = "m4", direction = "up")
    entry, req = _port_of("bias", contacts(borrowed, net("bias")))
    ports.append(entry)
    reqs.extend(req)
    ports.append(expose(port("vss"), terminal("ground_pin", source = "top.rail")))
    return interface(ports = ports, requires_from_parent = reqs)

def layout():
    """Places `core` alone.

    Returns:
      The authored physical interface.
    """
    stage = cell("stage", subcell(core))
    place_rows([stage])
    ports = []
    reqs = []
    for signal in ["inp", "inn", "outn", "outp", "vss", "bias"]:
        entry, req = _port_of(signal, contacts(stage, net(signal)))
        ports.append(entry)
        reqs.extend(req)
    return interface(ports = ports, requires_from_parent = reqs)
