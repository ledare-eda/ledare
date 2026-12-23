# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two separately drawn subcells, `half` called for M1 and for M2, each with
an m1 segment from its gate head to its left edge exported as its gate's pin
(and its drain routed to its right edge on m3), and the block's correspondence
pairing the two gate pins: naming one subcell's head by its path without its
partner's is refused when the block's layout pairs their pins, while naming
both passes."""

def half(n, d, g, s):
    """One transistor with a pin on its head's metal.

    Args:
        n: the transistor's name.
        d: its drain's net.
        g: its gate's net.
        s: its source's net.

    Returns:
      The checked physical interface.
    """
    m = row("m", n, sd = "up")
    place_rows([rail("ground", net(s)), m])
    [gate_pin] = gate(m, net(g))
    wire = segment("gate_wire", gate_pin, boundary("gate_edge", layer = "m1", side = "left"), layer = "m1", direction = "left")
    [drain] = contacts(m, net(d))
    route = access("drain", drain, layer = "m3", side = "up")
    d_wire = segment("d_wire", route.landing, boundary("d_edge", layer = "m3", side = "right"), layer = "m3", direction = "right")
    [src] = contacts(m, net(s))
    rail_pin = route_point("ground_t", source = "ground.rail")
    segment("source", src, rail_pin, layer = "m1", direction = "up")
    return interface(exports = [expose(net(g), wire), expose(net(d), d_wire), expose(net(s), rail_pin)])

def layout():
    """Two separate subcells whose gate pins are paired.

    Returns:
      The checked physical interface.
    """
    left = subcell(half, "M1", "d1", "g1", "s")
    right = subcell(half, "M2", "d2", "g2", "s")
    pair = cells("pair", [left, right])
    place_rows([pair])
    [g1] = contacts(pair, net("g1"))
    [g2] = contacts(pair, net("g2"))
    correspondence("gates", [(g1, g2)], kind = "half_turn", about = (g1, g2), free = ["y"])
    ports = []
    for signal in ("d1", "d2", "g1", "g2"):
        [contact] = contacts(pair, net(signal))
        if signal in ("g1", "g2"):
            ports.append(expose(port(signal), segment("exit_" + signal, contact, boundary("edge_" + signal, layer = "m1", side = "bottom"), layer = "m1", direction = "down")))
        else:
            ports.append(expose(port(signal), contact))
    [s1, s2] = contacts(pair, net("s"))
    v1 = land("v1", s1, top = "m4")
    v2 = land("v2", s2, top = "m4")
    j1 = junction("j1", layer = "m4")
    j2 = junction("j2", layer = "m4")
    s_seg = segment("sources_1", v1, j1, layer = "m4", direction = "up")
    segment("sources_2", j1, j2, layer = "m4", direction = "right")
    segment("sources_3", j2, v2, layer = "m4", direction = "down")
    ports.append(expose(port("s"), s_seg))
    return interface(exports = ports)
