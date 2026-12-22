# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Refusal probe: a wrapper placing a rail-only `top_to_bottom` callee beside
its own unmirrored `M1 / M2` row must not inherit the callee's flag to
authorize the unrelated pair."""

def _port_of(name, pins):
    """Build a single- or multi-site port from `pins` with any required connection."""
    if len(pins) == 1:
        return expose(port(name), pins[0]), []
    keys = ["p%d" % i for i in range(len(pins))]
    return expose(port(name), sites = {keys[i]: pins[i] for i in range(len(pins))}), [connect(port(name), all_of = keys)]

def tie():
    """A rail-only subcell declaring `top_to_bottom(axis = ground)`.

    Returns:
      The authored physical interface.
    """
    ground = rail("ground", net("vss"))
    top_to_bottom(axis = ground)
    place_rows([ground])
    return interface(ports = [expose(port("vss"), terminal("ground_pin", source = "ground.rail"))])

def core():
    """Places `tie` alongside an unmirrored `M1 / M2` row with no `|`.

    Returns:
      The authored physical interface.
    """
    pair = row("pair", "M1 / M2", sd = "up")
    place_rows([
        cell("borrowed", subcell(tie)),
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
    ports.append(expose(port("vss"), terminal("ground_pin", source = "top.rail")))
    return interface(ports = ports, requires_from_parent = reqs)

def layout():
    """Places `core` beside an unmirrored bias transistor.

    Returns:
      The authored physical interface.
    """
    stage = cell("stage", subcell(core))
    bias = row("bias", "M5", sd = "down")
    place_rows([
        stage,
        bias,
        rail("bias_ground", net("vss")),
    ])
    ports = []
    reqs = []
    for signal in ["inp", "inn", "outn", "outp", "vss"]:
        entry, req = _port_of(signal, contacts(stage, net(signal)))
        ports.append(entry)
        reqs.extend(req)
    ports.append(expose(port("bias"), gate(bias, net("bias"))[0]))
    return interface(ports = ports, requires_from_parent = reqs)
