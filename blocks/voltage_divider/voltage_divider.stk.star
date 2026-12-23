# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The voltage divider's procedural layout: its unit resistors in one row of
resistors, `chain`, in the order of the chain, each turned over or not so
that it meets the next at the end they share, where a straight wire joins
them: on m1 on sky130A; on m2 on gf180mcuD, each head that the chain leaves
left by two landings, as its pictures ran it. Its pins are the default
layout's, which a parent reaches from outside the cell: vin's and vss's m3
straps beside the row, from the bottom edge to the top, and out's m3 column
from the joint between the legs to the edge nearer it. It draws a chain of
any length."""

if p().top_units < 1 or p().bottom_units < 1:
    fail("the divider needs at least one unit in each leg")

units = ["R%d" % k for k in range(p().top_units + p().bottom_units)]

# Every other unit turned over, the last upright, its ground end at the
# bottom above the tap's rail: an even chain turns the first.
turned = units[len(units) % 2::2]

# The joint between the legs is at the last top unit's b end: at the row's
# top where that unit is turned over, else at its bottom.
out_side = "top" if units[p().top_units - 1] in turned else "bottom"

def _end(unit, end, name = None):
    """A node at terminal `end` of `unit` on the row.

    `end` is "a" or "b", and the node is named `name`, or else by the
    unit's terminal, "R0.a".
    """
    return route_point(name or unit + "." + end, source = "chain.%s.%s" % (unit, end))

def _strap(signal, landing, side, width):
    """`signal`'s pin, an m3 strap from the cell's bottom edge to its top.

    It stands `side` of the row, "left" or "right", joined at a junction on
    m3 to `landing`, a via that rises to m3 from the chain; gives its piece
    above the junction. The strap meets m3 at a junction, not at a via, so
    that the order that keeps it beside the row holds its own metal alone,
    as no via's pads stand at its ends.
    """
    joint = junction(signal + "_pin.joint", layer = "m3")
    if side == "left":
        segment(signal + "_strap", joint, landing, layer = "m3", direction = "right", min_width = width)
    else:
        segment(signal + "_strap", landing, joint, layer = "m3", direction = "right", min_width = width)
    segment(
        signal + "_pin.below",
        boundary(signal + "_pin.bottom", layer = "m3", side = "bottom"),
        joint,
        layer = "m3",
        direction = "up",
        min_width = width,
    )
    above = segment(
        signal + "_pin.above",
        joint,
        boundary(signal + "_pin.top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
        min_width = width,
    )
    return above

def _column(via, width):
    """out's pin, an m3 column from `via` to the edge nearer it.

    `via` stands on the joint between the legs; gives the column.
    """
    column = segment(
        "out_pin",
        via,
        boundary("out_pin." + out_side, layer = "m3", side = out_side),
        layer = "m3",
        direction = "up" if out_side == "top" else "down",
        min_width = width,
    )
    return column

def _beside(chain, vin, out, vss):
    """vin's strap left of the row `chain` and of out's column, vss's right of both.

    So no metal of the straps stands over a unit.
    """
    left_to_right(vin, bound(chain), name = "vin_pin.side")
    left_to_right(bound(chain), vss, name = "vss_pin.side")
    left_to_right(vin, out, vss, layers = ["m3"], name = "pins")

def _chain_on_m1(chain):
    """The row `chain` on m1, whose limits its current is well within.

    A straight wire where neighbouring units meet, the one between the legs
    in two at the via up to out's column; the first unit's free terminal
    and the last unit's end each landed on by a via up to m3, two cuts one
    above the other on the tall head, on which m3 runs to vin's and vss's
    straps; and the last unit's end joined down to the tap's rail on m1.
    """
    ends = {}
    for unit in units:
        for end in ("a", "b"):
            ends[unit + "." + end] = _end(unit, end)
    vin_via = via(
        "vin_pin.landing",
        bottom = "m1",
        top = "m3",
        at = ends[units[0] + ".a"],
        cuts = "two_y",
    )
    vin = _strap("vin", vin_via, "left", 0)
    out = None
    for i in range(len(units) - 1):
        start, end = ends[units[i] + ".b"], ends[units[i + 1] + ".a"]
        if i + 1 == p().top_units:
            out_via = via("out_pin.via", bottom = "m1", top = "m3")
            segment("join%d" % i, start, out_via, layer = "m1", direction = "right")
            segment("join%d.on" % i, out_via, end, layer = "m1", direction = "right")
            out = _column(out_via, 0)
        else:
            segment("join%d" % i, start, end, layer = "m1", direction = "right")
    last = ends[units[-1] + ".b"]
    segment("body_return", last, route_point("body", source = "chain.rail"), layer = "m1", direction = "down")
    vss_via = via(
        "vss_pin.landing",
        bottom = "m1",
        top = "m3",
        at = _end(units[-1], "b", "vss_pin.landing.pin"),
        cuts = "two_y",
    )
    vss = _strap("vss", vss_via, "right", 0)
    _beside(chain, vin, out, vss)
    return vin, out, vss

def _head(name, width, up = None):
    """The head `name`, "R1.a", left by two landings joined on m2.

    A cut of via1 each, their cuts ordered left to right, so that the two
    cuts share the head's current; gives the two landings and the bridge's
    pieces, the bridge in two at a via up to m3 named `up`, where `up` is
    given, and that via, else None.
    """
    unit, end = name.split(".")
    left = via(
        name + ".left",
        bottom = "m1",
        top = "m2",
        at = _end(unit, end, name + ".left.pin"),
    )
    right = via(
        name + ".right",
        bottom = "m1",
        top = "m2",
        at = _end(unit, end, name + ".right.pin"),
    )
    left_to_right(left, right, layers = ["via1"], name = name + ".landings")
    if up == None:
        bridge = segment(name + ".bridge", left, right, layer = "m2", direction = "right", min_width = width)
        return left, right, [bridge], None
    rise = via(up, bottom = "m2", top = "m3")
    pieces = [
        segment(name + ".bridge", left, rise, layer = "m2", direction = "right", min_width = width),
        segment(name + ".bridge.on", rise, right, layer = "m2", direction = "right", min_width = width),
    ]
    return left, right, pieces, rise

def _chain_on_m2(chain):
    """The row `chain` on m2, as wide as the parameters state it.

    On gf180mcuD a head's current at 125 C falls short of the limits of an
    m1 run at its least width and of one cut: each head is left by two
    landings joined on m2, the first unit's free head, vin's, too, so that
    the matched units' heads are landed on alike; an m2 wire joins each
    unit's right landing to the next unit's left one, the one between the
    legs in two at the via up to out's column; the first and the last
    heads' bridges each in two at a via up to m3, which runs to vin's and
    vss's straps; and an m1 wire from the last head's left landing to the
    tap's rail. The straps and the column are as wide as the chain.
    """
    width = p().wire_width or 0
    names = [unit + "." + end for unit in units for end in ("a", "b")]
    ups = {names[0]: "vin_pin.landing", names[-1]: "vss_pin.landing"}
    heads = {}
    for name in names:
        heads[name] = _head(name, width, ups.get(name))
    vin = _strap("vin", heads[names[0]][3], "left", width)
    out = None
    for i in range(len(units) - 1):
        start, end = heads[units[i] + ".b"][1], heads[units[i + 1] + ".a"][0]
        if i + 1 == p().top_units:
            out_via = via("out_pin.via", bottom = "m2", top = "m3")
            segment("join%d" % i, start, out_via, layer = "m2", direction = "right", min_width = width)
            segment("join%d.on" % i, out_via, end, layer = "m2", direction = "right", min_width = width)
            out = _column(out_via, width)
        else:
            segment("join%d" % i, start, end, layer = "m2", direction = "right", min_width = width)

    # Each unit's heads' m2 left of the next unit's, on either line.
    for left, right in zip(units, units[1:]):
        for one in (left + ".a", left + ".b"):
            for two in (right + ".a", right + ".b"):
                left_to_right(heads[one][2][-1], heads[two][2][0], layers = ["m2"], name = one + "." + two)
    landing, other, _, rise = heads[names[-1]]
    down = segment(
        "body_return",
        landing,
        route_point("body", source = "chain.rail"),
        layer = "m1",
        direction = "down",
    )
    left_to_right(down, other, layers = ["m1"], name = "body_return.side")
    vss = _strap("vss", rise, "right", width)
    _beside(chain, vin, out, vss)
    return vin, out, vss

def layout():
    chain = resistors("chain", " ".join(units), tap = "down", turned = [part(unit) for unit in turned])
    place_rows([chain])
    vin, out, vss = _chain_on_m2(chain) if pdk() == "gf180mcuD" else _chain_on_m1(chain)
    return interface(
        exports = [
            expose(port("vin"), run(vin)),
            expose(port("out"), out),
            expose(port("vss"), run(vss)),
        ],
        guarantees = [
            reaches(port("vin"), to = ["top", "bottom"]),
            reaches(port("out"), to = out_side),
            reaches(port("vss"), to = ["top", "bottom"]),
        ],
    )
