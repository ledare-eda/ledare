# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A pair's terminals selected by the schematic's intent, as by their nets:
of the inputs' gates, inp and inn as written, and of the outputs' drains,
the pair of `matched_nets("outp")`, the contact of the first net accessed
on m2, and its mate's the access's image under mirror_x; each landing
ordered against the rows' bounds, between the pair and the tail below the
pair, between the loads and the pair above it, and each escape exported on
its net; and each of the tail's vss sources strapped down on m1 to a
terminal of the ground rail, the first exported."""

def matched(name, pair, net, mate, terminals, side, bounds):
    [a] = terminals(pair, net)
    [b] = terminals(pair, mate)
    first = access(name + ".first", a, layer = "m2", side = side)
    second = image(
        name + ".second",
        [first],
        kind = "mirror_x",
        attach = {a: b},
        about = (a, b),
    )
    for i, landing in enumerate([first.landing, second.counterpart(first.landing)]):
        above(bounds[0], landing, bounds[1], name = "%s.channel%d" % (name, i))
    return [port(net, first.escape), port(mate, second.counterpart(first.escape))]

def layout():
    loads = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", "vdd"),
        loads,
        pair,
        tail,
        rail("ground", "vss"),
    ])

    outputs = matched_nets("outp")
    ports = []
    ports.extend(matched("inputs", pair, "inp", "inn", gate, "down", [bound(pair), bound(tail)]))
    ports.extend(matched("outputs", pair, outputs.a, outputs.b, contacts, "up", [bound(loads), bound(pair)]))
    for i, source in enumerate(contacts(tail, "vss")):
        rail_end = terminal("ground.rail%d" % i, source = "ground.rail")
        strap = segment("ground.strap%d" % i, source, rail_end, layer = "m1", direction = "down")
        if i == 0:
            ports.append(port("vss", strap))
    return interface(ports = ports)
