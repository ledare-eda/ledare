# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `outer`, of M1 beside a nested subcell, `leaf`, of M2, whose
helper `emit` exports both the nested cell's d2 pin and M1's gate head:
because no pairing mirrors `g1` with another subcell's pin, naming `outer`'s
head by its path (`outer/m.g1.gate.0`) draws with one contact."""

def emit(net, pin):
    export(net, pin)

def leaf():
    """M2 and its three ports."""
    place_rows([rail("ground", "s"), row("n", "M2", sd = "up")])
    [s] = contacts("n", "s")
    rp = terminal("ground_t", source = "ground.rail")
    segment("source", s, rp, layer = "m1", direction = "up")
    export("s", rp)
    [g] = gate("n", "g2")
    [d] = contacts("n", "d2")
    export("g2", g)
    export("d2", d)

def outer():
    """M1 alongside leaf."""
    place_rows([rail("ground", "s"), row("m", "M1", sd = "up"), cells("nested", leaf)])
    [child] = contacts("nested", "d2")
    emit("d2", child)
    [g] = gate("m", "g1")
    g_wire = segment("g1_wire", g, boundary("g1_left", layer = "m1", side = "left"), layer = "m1", direction = "left")
    emit("g1", g_wire)
    [d] = contacts("m", "d1")
    export("d1", d)
    [cg] = contacts("nested", "g2")
    export("g2", cg)
    [s_m] = contacts("m", "s")
    rp = terminal("ground_t", source = "ground.rail")
    segment("source", s_m, rp, layer = "m1", direction = "up")
    [s_nested] = contacts("nested", "s")
    s_up = land("s_up", s_nested, top = "m3")
    s_top = via("s_top", bottom = "m1", top = "m3", at = rp)
    segment("s_join", s_up, s_top, layer = "m3", direction = "up")
    export("s", rp)

def layout():
    """The outer subcell."""
    place_rows([cells("outer_row", outer)])
    for net in ("d1", "g1", "d2", "g2", "s"):
        [p] = contacts("outer_row", net)
        export(net, p)
