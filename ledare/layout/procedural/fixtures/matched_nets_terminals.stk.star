# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A pair's terminals selected by the schematic's intent, as by their nets:
of the inputs' gates, inp and inn as written, and of the outputs' drains,
the pair of `matched_nets(net("outp"))`, the contact of the first net accessed
on m2, and its mate's the access's image under mirror_x; each landing
ordered against the rows' bounds, between the pair and the tail below the
pair, between the loads and the pair above it, and each escape exported on
its net; and each of the tail's vss sources strapped down on m1 to a
terminal of the ground rail, the first exported."""

def matched(name, pair, signal, mate, terminals, side, bounds):
    [a] = terminals(pair, signal)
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
        top_to_bottom(bounds[0], landing, bounds[1], name = "%s.channel%d" % (name, i))
    return [expose(port(signal), first.escape), expose(port(mate), second.counterpart(first.escape))]

def layout():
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

    outputs = matched_nets(net("outp"))
    ports = []
    ports.extend(matched("inputs", pair, net("inp"), net("inn"), gate, "down", [bound(pair), bound(tail)]))
    ports.extend(matched("outputs", pair, outputs.a, outputs.b, contacts, "up", [bound(loads), bound(pair)]))
    for i, source in enumerate(contacts(tail, net("vss"))):
        rail_end = route_point("ground.rail%d" % i, source = "ground.rail")
        strap = segment("ground.strap%d" % i, source, rail_end, layer = "m1", direction = "down")
        if i == 0:
            ports.append(expose(port("vss"), strap))
    return interface(exports = ports)
