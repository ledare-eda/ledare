# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Drawings of paired.schi.star's pair C1 and C2 that the rows refuse
(parallel passives, step 3b), each case a layout of refusals_test.py's,
which rewrites `CASE`. Each places `tile`, one unit of each member in a
mirrored row of units about its axis, routed as paired.stk.star's tiles
are, beside the rest of the pair's units:

- "flat": a second tile, `flat`, of one unit of each in a row without an
  axis;
- "selfish": a second tile, `selfish`, of one unit of each in a mirrored
  row that gives each member itself as its image, `C1 C2 | C2 C1`;
- "imaged": the block's own rows of one unit of each, which `images`
  pictures top to bottom;
- "unmirrored": the block's own row of one unit of each, without an axis.
"""

plate = "m4"
above_plate = "m5"
column = "m3"

CASE = "flat"

def _column(net, stops):
    """`net`'s column on `column`, from the cell's bottom edge through `stops`
    to its top edge, as a list of segments."""
    points = [boundary(net + ".bottom", layer = column, side = "bottom")] + stops
    points.append(boundary(net + ".top", layer = column, side = "top"))
    return [
        segment(
            "%s.column%d" % (net, k),
            points[k],
            points[k + 1],
            layer = column,
            direction = "up",
        )
        for k in range(len(points) - 1)
    ]

def tile():
    """One unit of C1 and one of C2, mirrored about the tile's axis, routed
    to its columns, its pins."""
    units = capacitor_units("r", "C1 | C2", legs = "down")
    exclude_fill("r", why = "the tile's units' fill exclusions, merged across its row (DE.4)")
    place_rows([units])

    pads = contacts("r", "top")
    segment("r.top.join", pads[0], pads[-1], layer = above_plate, direction = "right")
    [bn_foot] = contacts("r", "bn")
    [bp_foot] = contacts("r", "bp")
    landing = via("r.bn.via", bottom = plate, top = above_plate)
    stub = segment("r.bn.stub", bn_foot, landing, layer = plate, direction = "down")
    bn_drop = via("r.bn.drop", bottom = column, top = above_plate)
    track = segment("r.bn.track", bn_drop, landing, layer = above_plate, direction = "right")
    bn = _column("bn", [bn_drop])
    top_drop = via("r.top.drop", bottom = column, top = above_plate)
    run = segment("r.top.run", top_drop, pads[0], layer = above_plate, direction = "right")
    top = _column("top", [top_drop])
    side = image(
        "right",
        [landing, stub, bn_drop, track, top_drop, run] + bn + top,
        kind = "mirror_x",
        attach = {bn_foot: bp_foot, pads[0]: pads[-1]},
        about = (pads[0], pads[-1]),
    )
    export("bn", bn[-1], run = True)
    export("bp", side.counterpart(bn[-1]), run = True)
    export("top", top[-1], run = True)
    export("top", side.counterpart(top[-1]), run = True)
    above(bound("r"), track, name = "r.bn.held")
    above(bound("r"), side.counterpart(track), name = "r.bp.held")
    left_of(top[0], bn[0], bound("r"), name = "r.left")
    left_of(bound("r"), side.counterpart(bn[0]), side.counterpart(top[0]), name = "r.right")

def flat():
    """One unit of each member in a row without an axis."""
    place_rows([capacitor_units("r", "C1 C2", legs = "down")])

def selfish():
    """One unit of each member, each its own image about the axis."""
    place_rows([capacitor_units("r", "C1 C2 | C2 C1", legs = "down")])

def layout():
    """`tile` beside the case's other units of the pair, over a tie."""
    rows = [cells("t0", tile)]
    images = []
    if CASE == "flat":
        rows.append(cells("t1", flat))
    elif CASE == "selfish":
        rows.append(cells("t1", selfish))
    elif CASE == "imaged":
        rows.append(capacitor_units("c1", "C1", legs = "up"))
        rows.append(capacitor_units("c2", "C2", legs = "down"))
        images = [("c1", "c2")]
    elif CASE == "unmirrored":
        rows.append(capacitor_units("own", "C1 C2", legs = "down"))
    place_rows(rows + [rail("tie", "vss")], images = images)
