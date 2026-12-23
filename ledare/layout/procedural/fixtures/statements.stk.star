# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every statement's word: the rows' poly figures at the least, before the
rows, then a spacing, a width on m2 and one on every metal, the same metal
over the matched pair, a relaxation of the outputs' spaces on m2, a row
kept clear and a span of two, a shield, unrelated conductors allowed over
the pair, the edges that the cell abuts, an order of two landings and a
pad's side of a row's bound and of the existing geometry."""

def layout():
    allow_min_space(layers = ["poly"], why = "the fixtures' rows keep the PDK's least poly space")
    loads = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        loads,
        pair,
        tail,
        rail("ground", net("vss")),
    ])

    spacing([net("outp")], [net("outn")], times = 2)
    min_width([net("outp"), net("outn")], 400, layers = ["m2"])
    min_width([net("bias")], 300)
    same_metal([part("M1"), part("M2")], coverage = "equal")
    allow_min_space(nets = [net("outp"), net("outn")], layers = ["m2"], why = "the outputs' tracks are dense")
    no_widening(nets = [net("tail")], layers = ["m3"], why = "the tail's capacitance")
    keep_clear(tail)
    keep_clear(loads, through = pair)
    shield(net("bias"), by = net("vss"))
    allow_unrelated_conductors([part("M1"), part("M2")], why = "the fixtures' pair allows them")
    [outp] = contacts(pair, net("outp"))
    [outn] = contacts(pair, net("outn"))
    left = access("outn_reach", outn, layer = "m2", side = "up")
    right = access("outp_reach", outp, layer = "m2", side = "up")
    order(left.landing, right.landing, "left of", layers = ["m2"])
    side(left.landing, bound(pair), "above", layer = "m2")
    side(right.landing, "existing geometry", "above", layer = "m2", shape = 0)
    return interface(exports = [], guarantees = [abut("top", "bottom")])
