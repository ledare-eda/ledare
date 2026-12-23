# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Units of MIM capacitors standing turned in tiles (parallel passives, step
3a), each tile a call of `unit`, one unit of a capacitor at a turn, its
columns its pins: CL's two units at a quarter and three quarters, which stand
alike; CS's four at the four turns; CQ's two at a quarter each, which one
record of the block's holds together; and two wrappers, each a call of `wrap`,
which places a tile a quarter turned and passes its pins through, CU's unit
upright in it, which stands a quarter turned, and CN's a quarter turned in
it, which stands a half turned.

The block's own layout stands the tiles in a column, 25 um apart, CL's two,
then CS's four, CQ's two, then the wrappers, and joins each capacitor's tiles' columns
straight down across the gaps, as every tile of a capacitor draws its
columns at one place, over a tie of the substrate's."""

plate = "m4"
above_plate = "m5"
column = "m3"

# The tiles' pin columns' width: wider than m3's least, so that a placer's
# join, which stands on a pin within its width, meets two cells' pins that
# their rows of cells centre a few nm apart.
PIN_WIDTH = 600

# Each capacitor's top and bottom plates' nets.
NETS = {
    "CL": ("top_l", "bl"),
    "CN": ("top_n", "bn"),
    "CQ": ("top_q", "bq"),
    "CS": ("top_s", "bs"),
    "CU": ("top_u", "bu"),
}

def _column(signal, stops):
    """`signal`'s pin, a column on m3, `PIN_WIDTH` wide.

    It runs from the cell's bottom edge through `stops` to its top edge.
    """
    points = [boundary(signal + ".bottom", layer = column, side = "bottom")] + stops
    points.append(boundary(signal + ".top", layer = column, side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s.column%d" % (signal, k),
            points[k],
            points[k + 1],
            layer = column,
            direction = "up",
            min_width = PIN_WIDTH,
        )
    return piece

def unit(capacitor, turn, copy = 0):
    """One unit of a capacitor at a turn, its columns its pins.

    Its pad's run goes left to a column of its top plates' net and its
    foot's track right, in a channel below it, to a column of its bottom
    plates' net.

    Args:
      capacitor: The capacitor, a key of `NETS`.
      turn: Its unit's turn, in degrees, 0, 90, 180 or 270.
      copy: Which of a capacitor's tiles at one turn it is, so that each is
        a call of its own, which names its channel.

    Returns:
      The authored physical interface.
    """
    top_net, bottom_net = NETS[capacitor]
    turned = {part(capacitor): turn} if turn else {}
    u = capacitor_units("u", capacitor, legs = "down", turned = turned)
    place_rows([u])
    [pad] = contacts(u, net(top_net))
    top = via("u.top.drop", bottom = column, top = above_plate, cuts = "two_y")
    segment("u.top.run", top, pad, layer = above_plate, direction = "right")
    [foot] = contacts(u, net(bottom_net))
    landing = via("u.bottom.via", bottom = plate, top = above_plate, cuts = "two_y")
    segment("u.bottom.stub", foot, landing, layer = plate, direction = "down")
    bottom = via("u.bottom.drop", bottom = column, top = above_plate, cuts = "two_y")
    track = segment("u.bottom.track", landing, bottom, layer = above_plate, direction = "right")
    top_to_bottom(bound(u), track, name = "u.channel%d" % copy)
    top_column = _column(top_net, [top])
    bottom_column = _column(bottom_net, [bottom])
    left_to_right(top_column, bound(u), name = "top.u")
    left_to_right(bound(u), bottom_column, name = "bottom.u")
    return interface(
        exports = [
            expose(net(top_net), run(top_column)),
            expose(net(bottom_net), run(bottom_column)),
        ],
    )

def wrap(capacitor, turn):
    """A tile placed a quarter turned, its pins passed through.

    Args:
      capacitor: The tile's capacitor, a key of `NETS`.
      turn: Its unit's turn in the tile's own rows, in degrees.

    Returns:
      The authored physical interface.
    """
    tile = subcell(unit, capacitor, turn)
    v = cell("v", tile, turned = 90)
    place_rows([v])
    return interface(
        exports = [expose(net(signal), contacts(v, net(signal))[0]) for signal in NETS[capacitor]],
    )

def layout():
    """The tiles in a column, over a tie of the substrate's.

    Each capacitor's columns are joined across the gaps, and the wrappers'
    pins passed through.

    Returns:
      The authored physical interface.
    """
    tiles = [
        ("l0", subcell(unit, "CL", 90)),
        ("l1", subcell(unit, "CL", 270)),
        ("s0", subcell(unit, "CS", 0)),
        ("s1", subcell(unit, "CS", 90)),
        ("s2", subcell(unit, "CS", 180)),
        ("s3", subcell(unit, "CS", 270)),
        ("q0", subcell(unit, "CQ", 90)),
        ("q1", subcell(unit, "CQ", 90, 1)),
        ("wu", subcell(wrap, "CU", 0)),
        ("wn", subcell(wrap, "CN", 90)),
    ]
    rows = [cell(name, tile) for name, tile in tiles]
    tie = rail("tie", net("vss"))
    gaps = [exact_gap(rows[k], rows[k + 1], 25000) for k in range(len(rows) - 1)]
    gaps.append(exact_gap(rows[-1], tie, 10000))
    place_rows(rows + [tie], gaps = gaps)

    # Each capacitor's tiles' columns joined straight down, the first
    # tile's pins the block's.
    ports = []
    for capacitor, joined in (("CL", rows[0:2]), ("CS", rows[2:6]), ("CQ", rows[6:8])):
        for signal in NETS[capacitor]:
            pins = [contacts(row, net(signal))[0] for row in joined]
            for k in range(len(pins) - 1):
                segment(
                    "%s.%s.join%d" % (capacitor, signal, k),
                    pins[k],
                    pins[k + 1],
                    layer = column,
                    direction = "down",
                )
            ports.append(expose(port(signal), pins[0]))
    for row, capacitor in ((rows[8], "CU"), (rows[9], "CN")):
        for signal in NETS[capacitor]:
            ports.append(expose(port(signal), contacts(row, net(signal))[0]))
    ports.append(expose(port("vss"), route_point("tie.pin", source = "tie.rail")))
    return interface(exports = ports)
