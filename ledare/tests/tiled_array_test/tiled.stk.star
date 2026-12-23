# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An 8-bit MIM capacitor array drawn in four tiles (16 rows x 16 units = 256
units of 5 um square on gf180mcuD), each tile a subcell that draws some units
of each bit, as a large array is drawn where one fill exclusion over it would
pass DE.3's 15,000 um^2 (parallel passives, step 3a).

Each tile, `tile(g)`, draws four rows of units, 32 of C7, 16 of C6, 8 of C5,
4 of C4, 2 of C3, one of C2 and one of [C0, C1, C1, CD] by the tile's
number, under one `exclude_fill` of its own, each row's feet joined below
it to a column of its net, on m3, from the tile's bottom edge to its top
edge, which is the tile's pin. Every tile draws its columns alike, the
tail's, C0's, C1's or CD's, at one place, so that the block's own layout
stands the tiles in a column, 20 um apart, DE.4's space between their fill
exclusions, and joins each net's columns straight down across the gaps,
on m3, as a column of one tile meets the same net's of the next; and a tie
below them, the substrate's."""

plate = "m4"
above_plate = "m5"
column = "m3"

# The four tiles' tails, the one unit of the small bits that each draws.
_TAILS = ["C0", "C1", "C1", "CD"]

# Each tile's columns, left to right of the order that `left_to_right` keeps
# them in: the top plates' first, then the bits', the tail's last.
_NETS = ["b7", "b6", "b5", "b4", "b3", "b2"]

_BOTTOM = {"C0": "b0", "C1": "b1", "CD": "bd"}

def _patterns(g):
    """The four 16-unit row patterns of tile `g` (0..3)."""
    return [
        " ".join(["C7"] * 16),
        " ".join(["C7"] * 16),
        " ".join(["C6"] * 16),
        " ".join(["C5"] * 8 + ["C4"] * 4 + ["C3"] * 2 + ["C2", _TAILS[g]]),
    ]

def _column(signal, stops):
    """`signal`'s pin, a column on m3 from the cell's bottom edge to its top."""
    points = [boundary(signal + "_column.bottom", layer = column, side = "bottom")] + stops
    points.append(boundary(signal + "_column.top", layer = column, side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s_column.%d" % (signal, k),
            points[k],
            points[k + 1],
            layer = column,
            direction = "up",
        )
    return piece

def _nets(placed, row):
    """The nets of `row`'s feet, left to right, each once."""
    feet = []
    for name, contact in placed.contacts.items():
        parts = name.split(".")
        if len(parts) == 4 and parts[0] == row.name and parts[2] == "b":
            feet.append(contact)
    nets = []
    for contact in sorted(feet, key = lambda contact: contact.rect.cx):
        if contact.net not in nets:
            nets.append(contact.net)
    return nets

def _channel(row, nets, below):
    """The channel below `row`: its feet's stubs, vias and tracks.

    Each net's track runs right to a drop on its column, above `below`, the
    next row's bound, where it has one.
    """
    drops = {}
    tracks = []
    for signal in nets:
        points = []
        for k, foot in enumerate(contacts(row, signal)):
            landing = via(
                "%s.%s.via%d" % (row.name, signal.name, k),
                bottom = plate,
                top = above_plate,
                cuts = "two_y",
            )
            segment(
                "%s.%s.stub%d" % (row.name, signal.name, k),
                foot,
                landing,
                layer = plate,
                direction = "down",
            )
            points.append(landing)
        drop = via(
            "%s.%s.drop" % (row.name, signal.name),
            bottom = column,
            top = above_plate,
            cuts = "two_y",
        )
        points.append(drop)
        for k in range(len(points) - 1):
            track = segment(
                "%s.%s.track%d" % (row.name, signal.name, k),
                points[k],
                points[k + 1],
                layer = above_plate,
                direction = "right",
            )
            if k == 0:
                tracks.append(track)
            top_to_bottom(bound(row), track, name = "%s.%s.held%d" % (row.name, signal.name, k))
        drops[signal] = drop
    top_to_bottom(name = row.name + ".channel", *([bound(row)] + tracks + below))
    return drops

def _top(row):
    """`row`'s top plates joined over them, left to a via down to their column."""
    pads = contacts(row, net("top"))
    drop = via(row.name + ".top.drop", bottom = column, top = above_plate, cuts = "two_y")
    segment(row.name + ".top.run", drop, pads[0], layer = above_plate, direction = "right")
    for k in range(len(pads) - 1):
        segment(
            "%s.top.%d" % (row.name, k),
            pads[k],
            pads[k + 1],
            layer = above_plate,
            direction = "right",
        )
    return drop

def tile(g):
    """Tile `g`'s four rows of units under one fill exclusion.

    Each row's feet are joined to its nets' columns, the tile's pins.

    Args:
      g: The tile's number, 0 to 3, which picks its rows' tail.

    Returns:
      The authored physical interface.
    """
    rows = [
        capacitor_units("r%d" % r, pattern, legs = "down")
        for r, pattern in enumerate(_patterns(g))
    ]
    exclude_fill(why = "the tile's units, one exclusion under DE.3's 15000 um^2", *rows)

    # Each row's channel below it: one track the first three rows', five
    # the last's, at its bottom, which the gap below the tile holds.
    gaps = [exact_gap(rows[k], rows[k + 1], 3600) for k in range(len(rows) - 1)]
    placed = place_rows(rows, gaps = gaps)

    track_drops = {}
    for k, row in enumerate(rows):
        below = [bound(rows[k + 1])] if k + 1 < len(rows) else []
        drops = _channel(row, _nets(placed, row), below)
        for signal, drop in drops.items():
            track_drops.setdefault(signal, []).append(drop)

    top_column = _column("top", [_top(row) for row in reversed(rows)])
    for row in rows:
        left_to_right(top_column, bound(row), name = "top." + row.name)
    tail = _BOTTOM.get(_TAILS[g], "")
    columns = [
        _column(signal, list(reversed(track_drops[net(signal)])))
        for signal in _NETS + [tail]
    ]
    left_to_right(name = "columns", *([top_column] + columns))
    for row in rows:
        left_to_right(name = "columns." + row.name, *([bound(row)] + columns))
    return interface(
        exports = [expose(net("top"), run(top_column))] + [
            expose(net(signal), run(col))
            for signal, col in zip(_NETS + [tail], columns)
        ],
    )

def layout():
    """The four tiles in a column, 20 um apart, over a tie.

    Each net's columns are joined across the gaps.

    Returns:
      The authored physical interface.
    """
    rows = [cell("t%d" % g, subcell(tile, g)) for g in range(4)]
    tie = rail("tie", net("vss"))
    gaps = [exact_gap(rows[g], rows[g + 1], 20000) for g in range(3)]
    gaps.append(exact_gap(rows[-1], tie, 20000))
    place_rows(rows + [tie], gaps = gaps)

    # Each net's columns, tile over tile, joined straight down across the
    # gaps; the top tile's pins, and the tail's of each tile that draws its
    # net alone, the block's.
    ports = []
    for signal in ["top"] + _NETS:
        pins = [contacts(row, net(signal))[0] for row in rows]
        for g in range(3):
            segment(
                "%s.join%d" % (signal, g),
                pins[g],
                pins[g + 1],
                layer = column,
                direction = "down",
            )
        ports.append(expose(port(signal), pins[0]))
    [b1_upper] = contacts(rows[1], net("b1"))
    [b1_lower] = contacts(rows[2], net("b1"))
    segment("b1.join", b1_upper, b1_lower, layer = column, direction = "down")
    ports.append(expose(port("b1"), b1_upper))
    ports.append(expose(port("b0"), contacts(rows[0], net("b0"))[0]))
    ports.append(expose(port("bd"), contacts(rows[3], net("bd"))[0]))

    # The substrate's tie, its rail the block's pin.
    ports.append(expose(port("vss"), route_point("tie.pin", source = "tie.rail")))
    return interface(exports = ports)
