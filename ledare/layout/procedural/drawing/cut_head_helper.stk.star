# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `outer`, of M1 beside a nested subcell, `leaf`, of M2, whose
helper `emit` exports both the nested cell's d2 pin and M1's gate head:
because no pairing mirrors `g1` with another subcell's pin, naming `outer`'s
head by its path (`outer/m.g1.gate.0`) draws with one contact."""

def emit(signal, contact):
    return expose(net(signal), contact)

def leaf():
    """M2 and its three ports.

    Returns:
      The checked physical interface.
    """
    n = row("n", "M2", sd = "up")
    place_rows([rail("ground", net("s")), n])
    [s] = contacts(n, net("s"))
    rp = route_point("ground_t", source = "ground.rail")
    segment("source", s, rp, layer = "m1", direction = "up")
    [g] = gate(n, net("g2"))
    [d] = contacts(n, net("d2"))
    return interface(exports = [expose(net("s"), rp), expose(net("g2"), g), expose(net("d2"), d)])

def outer():
    """M1 alongside leaf.

    Returns:
      The checked physical interface.
    """
    m = row("m", "M1", sd = "up")
    nested = cell("nested", subcell(leaf))
    place_rows([rail("ground", net("s")), m, nested])
    [child] = contacts(nested, net("d2"))
    d2_port = emit("d2", child)
    [g] = gate(m, net("g1"))
    g_wire = segment("g1_wire", g, boundary("g1_left", layer = "m1", side = "left"), layer = "m1", direction = "left")
    g1_port = emit("g1", g_wire)
    [d] = contacts(m, net("d1"))
    [cg] = contacts(nested, net("g2"))
    [s_m] = contacts(m, net("s"))
    rp = route_point("ground_t", source = "ground.rail")
    segment("source", s_m, rp, layer = "m1", direction = "up")
    [s_nested] = contacts(nested, net("s"))
    s_up = land("s_up", s_nested, top = "m3")
    s_top = via("s_top", bottom = "m1", top = "m3", at = rp)
    segment("s_join", s_up, s_top, layer = "m3", direction = "up")
    return interface(
        exports = [
            d2_port,
            g1_port,
            expose(net("d1"), d),
            expose(net("g2"), cg),
            expose(net("s"), rp),
        ],
    )

def layout():
    """The outer subcell.

    Returns:
      The checked physical interface.
    """
    outer_row = cell("outer_row", subcell(outer))
    place_rows([outer_row])
    return interface(
        exports = [expose(port(signal), contacts(outer_row, net(signal))[0]) for signal in ("d1", "g1", "d2", "g2", "s")],
    )
