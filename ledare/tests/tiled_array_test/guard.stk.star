# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tiles of capacitor units that the centroid guard holds (parallel passives,
step 3a), each case a layout of guard_test.py's, which rewrites `CASE`:

- "rows", "rows_pinned": two tiles, CA's and CB's units in unequal shares,
  in two rows of cells across a gap that the lowering derives, or pinned,
  the block's own layout waiving the group's keep-off where it is pinned;
- "split": two tiles across a pinned gap, all of C7_0's units and half of
  C6's in one and all of C7_2's and the rest of C6's in the other, C7_0 and
  C7_2 in parallel from top to b7, each tile's columns those of top, b6 and
  b7, waived as "rows_pinned" waives its group;
- "tile": a tile of CA's units over CB's, two rows across a derived gap;
- "outer": a subcell `outer` that places two tiles of all of CA's units,
  across a derived gap, beside a tile of CB's;
- "whole": a row of one of CT's units over CW in a row of its own over a
  tile of CT's other unit, across derived gaps;
- "waive_tile": "rows_pinned" with the first tile waiving the group's
  keep-off of other nets' conductors;
- "waive_outer": a subcell `whole_group` that places two tiles of every
  unit of CA and CB, and waives the group;
- "frames": a subcell `framed` of CA's units and CB's in two frames side
  by side, the gaps pinned, beside a tile of the rest;
- "half": the MOSFETs M1 and M2 of a precise group, each in a subcell
  `half` over a tie, across a gap in the subcell that the lowering derives;
- "halves": M1 in a subcell `half`, the gap there pinned, in a row of cells
  between two rows of M2's fingers, under a tie, across gaps that the
  lowering derives.

Each tile draws its rows' units, each row's pads run left to a column of
top and its feet tracked right, in a channel below it, to a column of each
bottom plates' net, its pins, every tile's columns alike, so that a column
of one tile stands where another's does."""

plate = "m4"
above_plate = "m5"
column = "m3"
PIN_WIDTH = 600

CASE = "rows"

# Each tile's rows' patterns, by its number.
TILES = {
    0: ["CA CA CA CB"],
    1: ["CA CB CB CB"],
    2: ["CA CA", "CB CB"],
    3: ["CA CA CB CB"],
    4: ["CA CA"],
    5: ["CB CB CB CB"],
    6: ["CT"],
    7: ["CA CA"],
    8: ["CA CA CB CB"],
    9: ["CB CB CA CA"],
    10: ["C7_0 C6 C6 C7_0"],
    11: ["C7_2 C6 C6 C7_2"],
}

BOTTOMS = {"C6": "b6", "C7_0": "b7", "C7_2": "b7", "CA": "ba", "CB": "bb", "CT": "bt"}

def _bottoms(patterns):
    """The bottom plates' nets of `patterns`' capacitors, sorted."""
    nets = []
    for pattern in patterns:
        for name in pattern.split(" "):
            if BOTTOMS[name] not in nets:
                nets.append(BOTTOMS[name])
    return sorted(nets)

def _channel(row, nets, below):
    """A row's pads run left to top's column, its feet's tracks right.

    In the channel below the row, above `below`, each foot's stub and via,
    then its net's track to a drop on its column.
    """
    pads = contacts(row, net("top"))
    top = via(row.name + ".top.drop", bottom = column, top = above_plate, cuts = "two_y")
    segment(row.name + ".top.run", top, pads[0], layer = above_plate, direction = "right")
    for k in range(len(pads) - 1):
        segment(
            "%s.top.%d" % (row.name, k),
            pads[k],
            pads[k + 1],
            layer = above_plate,
            direction = "right",
        )
    drops = {}
    tracks = []
    for signal in nets:
        points = []
        for k, foot in enumerate(contacts(row, net(signal))):
            landing = via("%s.%s.via%d" % (row.name, signal, k), bottom = plate, top = above_plate, cuts = "two_y")
            segment("%s.%s.stub%d" % (row.name, signal, k), foot, landing, layer = plate, direction = "down")
            points.append(landing)
        drop = via("%s.%s.drop" % (row.name, signal), bottom = column, top = above_plate, cuts = "two_y")
        points.append(drop)
        for k in range(len(points) - 1):
            track = segment(
                "%s.%s.track%d" % (row.name, signal, k),
                points[k],
                points[k + 1],
                layer = above_plate,
                direction = "right",
            )
            if k == 0:
                tracks.append(track)
            top_to_bottom(bound(row), track, name = "%s.%s.held%d" % (row.name, signal, k))
        drops[signal] = drop
    top_to_bottom(name = row.name + ".channel", *([bound(row)] + tracks + below))
    return top, drops

def _column(signal, stops):
    """`signal`'s pin, a column on m3 from the cell's bottom edge to its top.

    It runs through `stops`, bottom up.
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

def tile(k):
    """A tile's rows of units, their channels and columns, its pins.

    Args:
      k: The tile's number, a key of `TILES`, its rows' patterns.

    Returns:
      The authored physical interface.
    """
    patterns = TILES[k]
    nets = _bottoms(patterns)
    declared = [
        capacitor_units("r%d" % r, pattern, legs = "down")
        for r, pattern in enumerate(patterns)
    ]
    exclude_fill(why = "the tile's units, one exclusion", *declared)

    # The tile "tile" leaves its gap to the lowering; every other pins it.
    gaps = [] if CASE == "tile" else [
        exact_gap(declared[r], declared[r + 1], 6000)
        for r in range(len(declared) - 1)
    ]
    place_rows(declared, gaps = gaps)
    tops = []
    drops = {}
    for r, row in enumerate(declared):
        below = [bound(declared[r + 1])] if r + 1 < len(declared) else []
        top, found = _channel(row, _bottoms([patterns[r]]), below)
        tops.append(top)
        for signal, drop in found.items():
            drops.setdefault(signal, []).append(drop)
    top_column = _column("top", list(reversed(tops)))
    columns = [_column(signal, list(reversed(drops[signal]))) for signal in nets]
    for row in declared:
        left_to_right(top_column, bound(row), name = "top." + row.name)
        left_to_right(name = "columns." + row.name, *([bound(row)] + columns))
    if CASE == "waive_tile" and k == 0:
        allow_unrelated_conductors([part("CA"), part("CB")], why = "a tile's own wiring")
    return interface(
        exports = [expose(net("top"), run(top_column))] + [
            expose(net(signal), run(col))
            for signal, col in zip(nets, columns)
        ],
    )

def framed():
    """CA's units and CB's, two each, in two frames side by side, the gap between them pinned."""
    r0 = capacitor_units("r0", "CA CA", legs = "down")
    left = frame("left", [r0])
    r1 = capacitor_units("r1", "CB CB", legs = "down")
    right = frame("right", [r1])
    exclude_fill(r0, why = "CA's units, one exclusion")
    exclude_fill(r1, why = "CB's units, one exclusion")
    place_rows([left, right], gaps = [exact_gap(left, right, 6000)], align = "top")

def half(name):
    """`name`, a MOSFET of the pair, over a tie, routed to its pins.

    Its gate rises to the top edge on m3, its drain falls to the bottom edge
    from a foot between the row and the tie, and its sources are strapped to
    the tie, whose rail goes on right to the ground's column, as
    script_layout_test's drawn_cut.stk.star routes its pair.

    Args:
      name: The MOSFET's name, M1 or M2.

    Returns:
      The authored physical interface.
    """
    drain = {"M1": "da", "M2": "db"}[name]
    m = row("m", name, sd = "down")
    tie = rail("tie", net("vss"))
    gaps = [] if CASE == "half" else [exact_gap(m, tie, 4000)]
    place_rows([m, tie], gaps = gaps)
    [g] = gate(m, net("g"))
    reach = access("g_reach", g, layer = "m3", side = "up")
    gate_column = segment(
        "g_column",
        reach.landing,
        boundary("g_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    [d] = contacts(m, net(drain))
    foot = access(drain + "_reach", d, layer = "m3", side = "down").landing
    drain_column = segment(
        drain + "_column",
        foot,
        boundary(drain + "_bottom", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
    for i, contact in enumerate(contacts(m, net("vss"))):
        at_pin = route_point("vss_rail%d" % i, source = "tie.rail")
        segment("vss_strap%d" % i, contact, at_pin, layer = "m1", direction = "down")
    landing = via("vss_landing", bottom = "m1", top = "m3")
    segment(
        "vss_rail_on",
        route_point("vss_rail_end", source = "tie.rail"),
        landing,
        layer = "m1",
        direction = "right",
        continues = True,
    )
    ground = segment(
        "vss_column",
        landing,
        boundary("vss_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    top_to_bottom(bound(m), foot, bound(tie), name = "drain_lane")
    left_to_right(gate_column, ground, layers = ["m3"], name = "gate_ground")
    left_to_right(drain_column, ground, layers = ["m3"], name = "drain_ground")
    return interface(
        exports = [
            expose(net("g"), gate_column),
            expose(net(drain), drain_column),
            expose(net("vss"), ground),
        ],
    )

def outer():
    """Two tiles of all of CA's units, across a gap that the lowering derives."""
    place_rows([cell("a0", subcell(tile, 4)), cell("a1", subcell(tile, 7))])

def whole_group():
    """Two tiles of every unit of CA and CB, which it waives."""
    w0 = cell("w0", subcell(tile, 8))
    w1 = cell("w1", subcell(tile, 9))
    place_rows(
        [w0, w1],
        gaps = [exact_gap(w0, w1, 25000)],
    )
    allow_unrelated_conductors([part("CA"), part("CB")], why = "its tiles' wiring")

def layout():
    """The case's rows over a tie, their columns joined where they draw.

    Returns:
      The authored physical interface.
    """
    if CASE in ("rows", "rows_pinned", "waive_tile"):
        rows = [("t0", subcell(tile, 0)), ("t1", subcell(tile, 1))]
    elif CASE == "split":
        rows = [("t0", subcell(tile, 10)), ("t1", subcell(tile, 11))]
    elif CASE == "waive_outer":
        rows = [("g", subcell(whole_group))]
    elif CASE == "tile":
        rows = [("t2", subcell(tile, 2)), ("t3", subcell(tile, 3))]
    elif CASE == "outer":
        rows = [("o", subcell(outer)), ("t5", subcell(tile, 5))]
    elif CASE == "frames":
        rows = [("f", subcell(framed)), ("t3", subcell(tile, 3))]
    elif CASE == "half":
        rows = [("h1", subcell(half, "M1")), ("h2", subcell(half, "M2"))]
    elif CASE == "halves":
        rows = [("h1", subcell(half, "M1"))]
    else:
        rows = [("t6", subcell(tile, 6))]
    declared = [cell(name, child) for name, child in rows]
    tie_row = rail("tie", net("vss"))
    gaps = [exact_gap(declared[-1], tie_row, 10000)]
    if CASE not in ("rows", "halves"):
        gaps += [exact_gap(declared[k], declared[k + 1], 25000) for k in range(len(declared) - 1)]
    if CASE == "whole":
        declared = [
            capacitor_units("units", "CT", legs = "down"),
            capacitors("whole", "CW", contacts = "left"),
        ] + declared
    if CASE == "halves":
        # A tie over the upper row of M2 too, within the latch-up rule's
        # reach of its diffusion.
        declared = [rail("cap", net("vss")), row("top", "M2", sd = "down")] + declared + [
            row("bottom", "M2", sd = "down"),
        ]
        gaps = [exact_gap(declared[-1], tie_row, 10000)]
    place_rows(declared + [tie_row], gaps = gaps)
    ports = []
    if CASE in ("rows", "rows_pinned", "split"):
        nets = ("top", "b6", "b7") if CASE == "split" else ("top", "ba", "bb")
        for signal in nets:
            [upper] = contacts(declared[0], net(signal))
            [lower] = contacts(declared[1], net(signal))
            segment(signal + ".join", upper, lower, layer = column, direction = "down")
            ports.append(expose(port(signal), upper))
        ports.append(expose(port("vss"), route_point("tie.pin", source = "tie.rail")))
    if CASE == "rows_pinned":
        allow_unrelated_conductors([part("CA"), part("CB")], why = "the tiles' columns")
    if CASE == "split":
        allow_unrelated_conductors([part("C6"), part("C7_0"), part("C7_2")], why = "the tiles' columns")
    return interface(exports = ports) if ports else None
