"""The voltage divider's procedural layout: its unit resistors in one row of
resistors, `chain`, in the order of the chain, each turned over or not so
that it meets the next at the end they share, where a straight wire joins
them: on m1 on sky130A, its pins at the units' heads; on m2 on gf180mcuD,
each head that the chain leaves left by two landings, as its pictures run
it. It draws a chain of any length."""

if p().top_units < 1 or p().bottom_units < 1:
    fail("the divider needs at least one unit in each leg")

units = ["R%d" % k for k in range(p().top_units + p().bottom_units)]

# Every other unit turned over, the last upright, its ground end at the
# bottom above the tap's rail: an even chain turns the first.
place_rows([resistors("chain", " ".join(units), turned = units[len(units) % 2::2])])

def _end(unit, end, name = None):
    """A node at terminal `end` of `unit` on the row.

    `end` is "a" or "b", and the node is named `name`, or else by the
    unit's terminal, "R0.a".
    """
    return terminal(name or unit + "." + end, source = "chain.%s.%s" % (unit, end))

def _chain_on_m1():
    """The chain on m1, whose limits its current is well within.

    A straight wire where neighbouring units meet, the output's pin the one
    between the legs; the input's pin the first unit's free terminal; the
    ground's a wire from the last unit's end down to the tap's rail.
    """
    ends = {}
    for unit in units:
        for end in ("a", "b"):
            ends[unit + "." + end] = _end(unit, end)
    body = terminal("body", source = "chain.rail")
    export("vin", ends[units[0] + ".a"])
    for i in range(len(units) - 1):
        joint = segment(
            "join%d" % i,
            ends[units[i] + ".b"],
            ends[units[i + 1] + ".a"],
            layer = "m1",
            direction = "right",
        )
        if i + 1 == p().top_units:
            export("out", joint)
    ground = segment("body_return", ends[units[-1] + ".b"], body, layer = "m1", direction = "down")
    export("vss", ground)

def _head(name, width):
    """The head `name`, "R1.a", left by two landings joined on m2.

    A cut of via1 each, their cuts ordered left to right, so that the two
    cuts share the head's current; gives the two landings and the bridge.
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
    left_of(left, right, layers = ["via1"], name = name + ".landings")
    bridge = segment(name + ".bridge", left, right, layer = "m2", direction = "right", width = width)
    return left, right, bridge

def _chain_on_m2():
    """The chain on m2, as wide as the parameters state it.

    On gf180mcuD a head's current at 125 C falls short of the limits of an
    m1 run at its least width and of one cut: each head that the chain
    leaves is left by two landings, an m2 wire joins each unit's right
    landing to the next unit's left one, and the ground's pin is the last
    head's m2, which an m1 wire from its left landing joins to the tap's
    rail.
    """
    width = p().wire_width or 0
    export("vin", _end(units[0], "a"))
    heads = {}
    for name in [unit + "." + end for unit in units for end in ("a", "b")][1:]:
        heads[name] = _head(name, width)
    for i in range(len(units) - 1):
        joint = segment(
            "join%d" % i,
            heads[units[i] + ".b"][1],
            heads[units[i + 1] + ".a"][0],
            layer = "m2",
            direction = "right",
            width = width,
        )
        if i + 1 == p().top_units:
            export("out", joint)

    # Each unit's heads' m2 left of the next unit's, on either line.
    for left, right in zip(units, units[1:]):
        for one in (left + ".a", left + ".b"):
            for two in (right + ".a", right + ".b"):
                if one in heads and two in heads:
                    left_of(heads[one][2], heads[two][2], layers = ["m2"], name = one + "." + two)
    landing, other, ground = heads[units[-1] + ".b"]
    down = segment(
        "body_return",
        landing,
        terminal("body", source = "chain.rail"),
        layer = "m1",
        direction = "down",
    )
    left_of(down, other, layers = ["m1"], name = "body_return.side")
    export("vss", ground)

if pdk() == "gf180mcuD":
    _chain_on_m2()
else:
    _chain_on_m1()
