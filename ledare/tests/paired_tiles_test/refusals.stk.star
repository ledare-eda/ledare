# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Drawings of a symmetric pair, C1 and C2, that the rows refuse (parallel
passives, step 3b), each case a layout of refusals_test.py's, which rewrites
`CASE`. Each places `tile(0)`, one unit of each member in a mirrored row of
units about its axis, routed as paired.stk.star's tiles are, beside the rest
of the pair's units:

- "flat": a second tile, `flat`, of one unit of each in a row without an
  axis;
- "selfish": a second tile, `selfish`, of two units of each in a mirrored
  row that gives each member itself as its image, `C1 C2 | C2 C1`;
- "imaged": the block's own rows of one unit of each, which `images`
  pictures top to bottom;
- "unmirrored": the block's own row of one unit of each, without an axis;
- "crossed": a second pair, C3 and C4, in a second tile, `tile(1)`, and the
  block's own mirrored row of one unit of each of the four, which pictures
  each member of one pair as a member of the other, `C1 C3 | C2 C4`.
"""

plate = "m4"
above_plate = "m5"
column = "m3"

CASE = "flat"

# Each tile's pair, by its number: the members, left and right of its axis,
# and their bottom plates' nets.
PAIRS = [("C1", "C2", "bn", "bp"), ("C3", "C4", "cn", "cp")]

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

def tile(k):
    """One unit of each member of a pair, mirrored about the tile's axis.

    Each is routed to its columns, the tile's pins.

    Args:
      k: The tile's number, an index of `PAIRS`, its pair.

    Returns:
      The authored physical interface.
    """
    left, right, ln, rn = PAIRS[k]
    row = capacitor_units("r%d" % k, "%s | %s" % (left, right), legs = "down")
    exclude_fill(row, why = "the tile's units' fill exclusions, merged across its row (DE.4)")
    place_rows([row])

    pads = contacts(row, net("top"))
    segment(row.name + ".top.join", pads[0], pads[-1], layer = above_plate, direction = "right")
    [left_foot] = contacts(row, net(ln))
    [right_foot] = contacts(row, net(rn))
    landing = via(row.name + ".foot.via", bottom = plate, top = above_plate)
    stub = segment(row.name + ".foot.stub", left_foot, landing, layer = plate, direction = "down")
    drop = via(row.name + ".foot.drop", bottom = column, top = above_plate)
    track = segment(row.name + ".foot.track", drop, landing, layer = above_plate, direction = "right")
    foot = _column(ln, [drop])
    top_drop = via(row.name + ".top.drop", bottom = column, top = above_plate)
    top_run = segment(row.name + ".top.run", top_drop, pads[0], layer = above_plate, direction = "right")
    top = _column("top", [top_drop])
    side = image(
        "right",
        [landing, stub, drop, track, top_drop, top_run] + foot + top,
        kind = "mirror_x",
        attach = {left_foot: right_foot, pads[0]: pads[-1]},
        about = (pads[0], pads[-1]),
    )
    top_to_bottom(bound(row), track, name = row.name + ".left.held")
    top_to_bottom(bound(row), side.counterpart(track), name = row.name + ".right.held")
    left_to_right(top[0], foot[0], bound(row), name = row.name + ".left")
    left_to_right(bound(row), side.counterpart(foot[0]), side.counterpart(top[0]), name = row.name + ".right")
    return interface(
        exports = [
            expose(net(ln), run(foot[-1])),
            expose(net(rn), run(side.counterpart(foot[-1]))),
            expose(
                net("top"),
                sites = {
                    "left": run(top[-1]),
                    "right": run(side.counterpart(top[-1])),
                },
            ),
        ],
    )

def flat():
    """One unit of each member in a row without an axis."""
    place_rows([capacitor_units("r", "C1 C2", legs = "down")])

def selfish():
    """Two units of each member, each member its own image about the axis."""
    place_rows([capacitor_units("r", "C1 C2 | C2 C1", legs = "down")])

def layout():
    """`tile(0)` beside the case's other units of the pair, over a tie."""
    rows = [cell("t0", subcell(tile, 0))]
    images = []
    if CASE == "flat":
        rows.append(cell("t1", subcell(flat)))
    elif CASE == "selfish":
        rows.append(cell("t1", subcell(selfish)))
    elif CASE == "imaged":
        c1 = capacitor_units("c1", "C1", legs = "up")
        c2 = capacitor_units("c2", "C2", legs = "down")
        rows.extend([c1, c2])
        images = [(c1, c2)]
    elif CASE == "unmirrored":
        rows.append(capacitor_units("own", "C1 C2", legs = "down"))
    elif CASE == "crossed":
        rows.append(cell("t1", subcell(tile, 1)))
        rows.append(capacitor_units("own", "C1 C3 | C2 C4", legs = "down"))
    place_rows(rows + [rail("tie", net("vss"))], images = images)
