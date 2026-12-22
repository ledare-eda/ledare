# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `outer`, of M1 beside a nested subcell, `leaf`, of M2, whose
helper `emit` exports both the nested cell's d2 pin and M1's gate head:
because no pairing mirrors `g1` with another subcell's pin, naming `outer`'s
head by its path (`outer/m.g1.gate.0`) draws with one contact."""

def emit(net, pin):
    return port(net, pin)

def leaf():
    """M2 and its three ports.

    Returns:
      The checked physical interface.
    """
    n = row("n", "M2", sd = "up")
    place_rows([rail("ground", "s"), n])
    [s] = contacts(n, "s")
    rp = terminal("ground_t", source = "ground.rail")
    segment("source", s, rp, layer = "m1", direction = "up")
    [g] = gate(n, "g2")
    [d] = contacts(n, "d2")
    return interface(ports = [port("s", rp), port("g2", g), port("d2", d)])

def outer():
    """M1 alongside leaf.

    Returns:
      The checked physical interface.
    """
    m = row("m", "M1", sd = "up")
    nested = cells("nested", leaf)
    place_rows([rail("ground", "s"), m, nested])
    [child] = contacts(nested, "d2")
    d2_port = emit("d2", child)
    [g] = gate(m, "g1")
    g_wire = segment("g1_wire", g, boundary("g1_left", layer = "m1", side = "left"), layer = "m1", direction = "left")
    g1_port = emit("g1", g_wire)
    [d] = contacts(m, "d1")
    [cg] = contacts(nested, "g2")
    [s_m] = contacts(m, "s")
    rp = terminal("ground_t", source = "ground.rail")
    segment("source", s_m, rp, layer = "m1", direction = "up")
    [s_nested] = contacts(nested, "s")
    s_up = land("s_up", s_nested, top = "m3")
    s_top = via("s_top", bottom = "m1", top = "m3", at = rp)
    segment("s_join", s_up, s_top, layer = "m3", direction = "up")
    return interface(
        ports = [
            d2_port,
            g1_port,
            port("d1", d),
            port("g2", cg),
            port("s", rp),
        ],
    )

def layout():
    """The outer subcell.

    Returns:
      The checked physical interface.
    """
    outer_row = cells("outer_row", outer)
    place_rows([outer_row])
    return interface(
        ports = [port(net, contacts(outer_row, net)[0]) for net in ("d1", "g1", "d2", "g2", "s")],
    )
