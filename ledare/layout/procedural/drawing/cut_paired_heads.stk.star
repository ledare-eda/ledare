# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two separately drawn subcells, `half` called for M1 and for M2, each with
an m1 segment from its gate head to its bottom edge exported as its gate's
pin, and the block's correspondence pairing the two gate pins: a head of
one named by its path would keep one cut where the other keeps two, as no
check holds two subcells' heads alike, so the subcell's run refuses it
at the export of its net."""

def half(n, d, g, s):
    """One transistor with a pin on its head's metal.

    Args:
        n: the transistor's name.
        d: its drain's net.
        g: its gate's net.
        s: its source's net.
    """
    place_rows([rail("ground", s), row("m", n, sd = "up")])
    [gate_pin] = gate("m", g)
    wire = segment("gate_wire", gate_pin, boundary("gate_edge", layer = "m1", side = "bottom"), layer = "m1", direction = "down")
    export(g, wire)
    [drain] = contacts("m", d)
    route = access("drain", drain, layer = "m3", side = "up")
    export(d, segment("d_wire", route.landing, boundary("d_edge", layer = "m3", side = "top"), layer = "m3", direction = "up"))
    [src] = contacts("m", s)
    rail_pin = terminal("ground_t", source = "ground.rail")
    segment("source", src, rail_pin, layer = "m1", direction = "up")
    export(s, rail_pin)

def layout():
    """Two separate subcells whose gate pins are paired."""
    left = subcell(half, "M1", "d1", "g1", "s")
    right = subcell(half, "M2", "d2", "g2", "s")
    place_rows([cells("pair", [left, right])])
    [g1] = contacts("pair", "g1")
    [g2] = contacts("pair", "g2")
    correspondence("gates", [(g1, g2)], kind = "half_turn", about = (g1, g2), free = ["y"])
    for net in ("d1", "d2", "g1", "g2"):
        [pin] = contacts("pair", net)
        if net in ("g1", "g2"):
            export(net, segment("exit_" + net, pin, boundary("edge_" + net, layer = "m1", side = "bottom"), layer = "m1", direction = "down"))
        else:
            export(net, pin)
    [s1, s2] = contacts("pair", "s")
    v1 = land("v1", s1, top = "m4")
    v2 = land("v2", s2, top = "m4")
    j1 = junction("j1", layer = "m4")
    j2 = junction("j2", layer = "m4")
    export("s", segment("sources_1", v1, j1, layer = "m4", direction = "up"))
    segment("sources_2", j1, j2, layer = "m4", direction = "right")
    segment("sources_3", j2, v2, layer = "m4", direction = "down")
