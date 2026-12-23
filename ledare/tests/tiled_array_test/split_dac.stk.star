# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A split DAC bit's 27 MIM units dealt over three tiles of one row each, nine
places a row, so that C6, C7_0 and C7_2 share one centroid and one second
moment (split_dac.schi.star).

The places fall in three sets, columns 0, 5 and 7, 1, 3 and 8, and 2, 4 and 6,
each of which sums to 12, and each row gives each capacitor one set, the next
row the next, so that each capacitor stands once in every column and three
times in every row. Each tile draws its row's units, its pads joined over them
left to a column of top and its feet tracked right, in a channel below, to a
column of each bottom plate's net, its pins, every tile's columns alike; the
block's own layout stands the tiles in a column, each gap pinned, joins each
net's columns straight down and ties the substrate below them."""

plate = "m4"
above_plate = "m5"
column = "m3"

# The capacitors, in the order in which the first row gives them the sets.
_NAMES = ["C6", "C7_0", "C7_2"]

# Each place's set, left to right.
_SETS = [0, 1, 2, 1, 2, 0, 2, 0, 1]

_BOTTOMS = ["b6", "b7"]

_BOTTOM = {"C6": "b6", "C7_0": "b7", "C7_2": "b7"}

def pattern(r):
    """Row `r`'s nine places, each set's capacitor the next of the row above's."""
    return " ".join([_NAMES[(s + r) % 3] for s in _SETS])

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

def tile(r):
    """Row `r`'s units, its channel and its columns, the tile's pins.

    Each capacitor's feet join a track of its own, C7_0's and C7_2's both
    b7's, so that each bit's tracks are as many as its halves; the tracks
    stand in the channel in the row's order of the capacitors, the next
    tile's the next, so that each capacitor's takes each place once.

    Args:
      r: The row's number, 0 to 2, which picks its places' capacitors.

    Returns:
      The authored physical interface.
    """
    declared = capacitor_units("r", pattern(r), legs = "down")
    exclude_fill(declared, why = "the row's units, one exclusion")
    place_rows([declared])
    pads = contacts(declared, net("top"))
    top = via("r.top.drop", bottom = column, top = above_plate, cuts = "two_y")
    segment("r.top.run", top, pads[0], layer = above_plate, direction = "right")
    for k in range(len(pads) - 1):
        segment(
            "r.top.%d" % k,
            pads[k],
            pads[k + 1],
            layer = above_plate,
            direction = "right",
        )

    # Each capacitor's feet, left to right: of its net's, those at its places.
    by_net = {signal: contacts(declared, net(signal)) for signal in _BOTTOMS}
    feet = {}
    for name in pattern(r).split(" "):
        signal = _BOTTOM[name]
        feet.setdefault(name, []).append(by_net[signal][0])
        by_net[signal] = by_net[signal][1:]
    drops = {}
    tracks = []
    lasts = []
    for name in [_NAMES[(k + r) % 3] for k in range(3)]:
        signal = _BOTTOM[name]
        points = []
        for k, foot in enumerate(feet[name]):
            landing = via("r.%s.via%d" % (name, k), bottom = plate, top = above_plate, cuts = "two_y")
            segment("r.%s.stub%d" % (name, k), foot, landing, layer = plate, direction = "down")
            points.append(landing)
        lasts.append(points[-1])
        drop = via("r.%s.drop" % name, bottom = column, top = above_plate, cuts = "two_y")
        points.append(drop)
        for k in range(len(points) - 1):
            track = segment(
                "r.%s.track%d" % (name, k),
                points[k],
                points[k + 1],
                layer = above_plate,
                direction = "right",
            )
            if k == 0:
                tracks.append(track)
            top_to_bottom(bound(declared), track, name = "r.%s.held%d" % (name, k))
        drops.setdefault(signal, []).append(drop)

    # Under the tracks, one of top's from its column to the row's last
    # foot, so that the lowest track faces top's metal in every tile, the
    # last over the tie as the others over the next tile's row.
    guard = via("r.top.guard", bottom = column, top = above_plate, cuts = "two_y")
    end = junction("r.top.guard_end", layer = above_plate)
    guard_track = segment("r.top.guard_track", guard, end, layer = above_plate, direction = "right")
    for k, landing in enumerate(lasts):
        left_to_right(landing, end, name = "r.top.guard_reach%d" % k)
    top_to_bottom(name = "r.channel", *([bound(declared)] + tracks + [guard_track]))
    top_column = _column("top", [guard, top])
    left_to_right(top_column, bound(declared), name = "top.r")
    columns = [_column(signal, list(reversed(drops[signal]))) for signal in _BOTTOMS]
    left_to_right(name = "columns", *([bound(declared)] + columns))
    left_to_right(end, columns[0], name = "r.top.guard_short")
    return interface(
        exports = [expose(net("top"), run(top_column))] + [
            expose(net(signal), run(col))
            for signal, col in zip(_BOTTOMS, columns)
        ],
    )

def layout():
    """The three tiles in a column, each gap pinned, over a tie.

    Each net's columns are joined across the gaps.

    Returns:
      The authored physical interface.
    """
    rows = [cell("t%d" % r, subcell(tile, r)) for r in range(3)]
    tie = rail("tie", net("vss"))
    gaps = [exact_gap(rows[r], rows[r + 1], 0) for r in range(2)]
    gaps.append(exact_gap(rows[-1], tie, 4000))
    exclude_fill(why = "the tiles' exclusions, merged over the gaps between them", *rows)
    place_rows(rows + [tie], gaps = gaps)
    ports = []
    for signal in ["top"] + _BOTTOMS:
        pins = [contacts(row, net(signal))[0] for row in rows]
        for r in range(2):
            segment(
                "%s.join%d" % (signal, r),
                pins[r],
                pins[r + 1],
                layer = column,
                direction = "down",
            )
        ports.append(expose(port(signal), pins[0]))
    ports.append(expose(port("vss"), route_point("tie.pin", source = "tie.rail")))
    return interface(exports = ports)
