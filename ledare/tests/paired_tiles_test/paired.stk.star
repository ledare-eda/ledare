# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The symmetric pair C1 and C2 drawn in two tiles in a column on the block's
axis (parallel passives, step 3b): each tile, `tile(g)`, a subcell that draws
one unit of each in a mirrored row of units, `C1 | C2`, and so pictures the
pair about its axis at its x = 0, which its row of cells stands on the
block's. Where `through` is set, a subcell, `tiles`, places the two tiles,
and the block's own layout places `tiles`.

Each tile draws alike, its routes mirrored about its axis: its top plates
joined across, a run left to a column of top and its image right; and C1's
foot down to a track in a channel below the row, left to a column of bn, and
its image, C2's, right to a column of bp. Each column runs from the tile's
bottom edge to its top edge, the tile's pin, so that the tiles' columns
stand one above the other and are joined straight down across the gap
between them, 20 um, DE.4's space between their fill exclusions; and a tie
below them, the substrate's."""

plate = "m4"
above_plate = "m5"
column = "m3"

def _column(signal, stops):
    """`signal`'s column on `column`, as a list of segments.

    It runs from the cell's bottom edge through `stops` to its top edge.
    """
    points = [boundary(signal + ".bottom", layer = column, side = "bottom")] + stops
    points.append(boundary(signal + ".top", layer = column, side = "top"))
    return [
        segment(
            "%s.column%d" % (signal, k),
            points[k],
            points[k + 1],
            layer = column,
            direction = "up",
        )
        for k in range(len(points) - 1)
    ]

def tile(g):
    """One unit of C1 and one of C2, mirrored about the tile's axis.

    Args:
      g: The tile's number, which names its row.

    Returns:
      The authored physical interface.
    """
    row = capacitor_units("r%d" % g, "C1 | C2", legs = "down")
    exclude_fill(row, why = "the tile's units' fill exclusions, merged across its row (DE.4)")
    place_rows([row])

    pads = contacts(row, net("top"))
    segment(row.name + ".top.join", pads[0], pads[-1], layer = above_plate, direction = "right")
    [bn_foot] = contacts(row, net("bn"))
    [bp_foot] = contacts(row, net("bp"))

    # The left half: C1's foot to the column of bn, inside the column of
    # top, whose run reaches the top plates.
    landing = via(row.name + ".bn.via", bottom = plate, top = above_plate)
    stub = segment(row.name + ".bn.stub", bn_foot, landing, layer = plate, direction = "down")
    bn_drop = via(row.name + ".bn.drop", bottom = column, top = above_plate)
    track = segment(row.name + ".bn.track", bn_drop, landing, layer = above_plate, direction = "right")
    bn = _column("bn", [bn_drop])
    top_drop = via(row.name + ".top.drop", bottom = column, top = above_plate)
    top_run = segment(row.name + ".top.run", top_drop, pads[0], layer = above_plate, direction = "right")
    top = _column("top", [top_drop])

    side = image(
        "right",
        [landing, stub, bn_drop, track, top_drop, top_run] + bn + top,
        kind = "mirror_x",
        attach = {bn_foot: bp_foot, pads[0]: pads[-1]},
        about = (pads[0], pads[-1]),
    )

    top_to_bottom(bound(row), track, name = row.name + ".bn.held")
    top_to_bottom(bound(row), side.counterpart(track), name = row.name + ".bp.held")
    left_to_right(top[0], bn[0], bound(row), name = row.name + ".left")
    left_to_right(
        bound(row),
        side.counterpart(bn[0]),
        side.counterpart(top[0]),
        name = row.name + ".right",
    )
    return interface(
        exports = [
            expose(net("bn"), run(bn[-1])),
            expose(net("bp"), run(side.counterpart(bn[-1]))),
            expose(
                net("top"),
                sites = {
                    "left": run(top[-1]),
                    "right": run(side.counterpart(top[-1])),
                },
            ),
        ],
    )

def _join(rows, named):
    """Each net's columns of the tiles of `rows` joined, top to bottom.

    Each is joined straight down across the gaps between them, and returns
    the declarations exposing the first tile's pins, each net by `named`: `net`
    in a subcell, `port` in the block's own layout.
    """
    ports = []
    for signal in ("bn", "bp", "top"):
        pins = [contacts(row, net(signal)) for row in rows]
        for k in range(len(pins[0])):
            for r in range(len(rows) - 1):
                segment(
                    "%s.join%d.%d" % (signal, k, r),
                    pins[r][k],
                    pins[r + 1][k],
                    layer = column,
                    direction = "down",
                )
        if len(pins[0]) == 1:
            ports.append(expose(named(signal), pins[0][0]))
        else:
            ports.append(expose(named(signal), sites = {"left": pins[0][0], "right": pins[0][1]}))
    return ports

def tiles():
    """The two tiles in a column, 20 um apart, their columns joined.

    The block's own layout places it.
    """
    rows = [cell("t%d" % g, subcell(tile, g)) for g in range(2)]
    place_rows(rows, gaps = [exact_gap(rows[0], rows[1], 20000)])
    return interface(exports = _join(rows, net))

def layout():
    """The two tiles, or `tiles`, over a tie, the substrate's.

    Returns:
      The authored physical interface.
    """
    if p().through:
        col = cell("col", subcell(tiles))
        tie = rail("tie", net("vss"))
        place_rows([col, tie], gaps = [exact_gap(col, tie, 20000)])
        col_top = contacts(col, net("top"))
        ports = [
            expose(port("bn"), contacts(col, net("bn"))[0]),
            expose(port("bp"), contacts(col, net("bp"))[0]),
            expose(port("top"), sites = {"left": col_top[0], "right": col_top[1]}),
        ]
    else:
        rows = [cell("t%d" % g, subcell(tile, g)) for g in range(2)]
        tie = rail("tie", net("vss"))
        place_rows(
            rows + [tie],
            gaps = [exact_gap(rows[0], rows[1], 20000), exact_gap(rows[1], tie, 20000)],
        )
        ports = _join(rows, port)
    ports.append(expose(port("vss"), route_point("tie.pin", source = "tie.rail")))
    return interface(
        exports = ports,
        requires_from_parent = [connect(port("top"), any_of = ["left", "right"])],
    )
