# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The capacitor array: its units on a common-centroid grid, as rows of
capacitor units stacked from the top down, row 0 of the grid the lowest,
over a tie of the substrate to vss.

Below each row is its channel: a track for each bottom plate's net of the
row, on the metal above the bottom plates, between two shields on vss at its
edges, and a third shield above the top row. Each unit's foot is left by a
stub on the bottom plates' metal, down under the tracks above its own, to a
via onto its net's track, which an order of its own holds below the row's
bound, next to it, so that its pad stands the plate's space from the plate
as the decks take it; each track runs right to its net's column on m3,
right of the rows, which is the net's pin over the cell's height, and each
shield from the cell's left edge to vss's column on m2, the outermost. The
top plates of a row are joined over them on the tracks' metal, left to the
top plate's column on m3, the leftmost, so that the top plates' wiring and
the bottom plates' never cross. The tie's rail runs on right on m1, under
the columns, to vss's, which it lands on by a via1.

The vias where a track or a shield lands on its column keep one cut, by
name, as the parameters' `single_cuts` state: the columns stand at their
least pitch. The bottom plates and their nets are the schematic's
(cdac.schi.star): each unit's foot is on its capacitor's `b`, the nets in
the order of their names, LSB first, then the dummy's; the layout verifies
that the set of collected bottom-plate nets equals the schematic's
`bottom_plates` port group.
"""

plate = "m4" if pdk() == "gf180mcuD" else "m3"
above_plate = "m5" if pdk() == "gf180mcuD" else "m4"
column = "m3"
ground = "m2"

def _isqrt(n):
    """The largest whole number whose square is at most `n`."""
    root = 0
    for k in range(n + 1):
        if k * k <= n:
            root = k
    return root

def _shape(units):
    """The rows and columns of the grid for `units` units.

    Both are odd, so that a cell is at the centre, as square as that allows
    with one cell more than the units, for the empty mirror image of the
    dummy's.
    """
    cells = units + 1
    rows = max(1, _isqrt(cells))
    rows -= 1 - rows % 2
    columns = (cells + rows - 1) // rows
    columns += 1 - columns % 2
    return rows, columns

def _angle(dy, dx):
    """A key in the order of `atan2(dy, dx)`, of the two differences alone.

    It is the diamond angle, which grows with the angle from the x axis, 0
    to 4 round the turn, less 4 below the axis, so that it runs from below
    -pi up to pi as `atan2` does.
    """
    if dy >= 0:
        if dx >= 0:
            return float(dy) / (dx + dy)
        return 1 - float(dx) / (dy - dx)
    if dx < 0:
        return 2 - float(dy) / (-dx - dy) - 4
    return 3 + float(dx) / (dx - dy) - 4

def _mirror(cell, rows, columns):
    """`cell`'s mirror image through the centre of a `rows` by `columns` grid."""
    return (rows - 1 - cell[0], columns - 1 - cell[1])

def _order(cell, rows, columns):
    """`cell`'s place in the deal.

    Rings from the centre out, by the distance from the nearest edge, and
    round each ring, the corners last.
    """
    r, c = cell
    ring = min(r, rows - 1 - r, c, columns - 1 - c)
    corner = 1 if r in (0, rows - 1) and c in (0, columns - 1) else 0
    return (-ring, corner, _angle(r - rows // 2, c - columns // 2))

def _common_centroid(bits):
    """The units of an array of `bits` bits on a common-centroid grid.

    C0 has one unit, C1 two, ... and the dummy LSB CD one, on a grid, row 0
    at the bottom, each cell a capacitor's name or "" for an empty one,
    whose every capacitor but the dummy has its centroid at the grid's
    centre. C0 is in the centre cell; the other capacitors have pairs of cells that
    are mirror images through the centre, dealt from the centre outwards,
    round each ring with the corners last, each to the capacitor furthest
    behind its share. The dummy and the empty cells take the corners.
    """
    if bits < 1:
        fail("an array needs at least one bit, not %d" % bits)
    rows, columns = _shape(1 << bits)
    grid = [["" for _ in range(columns)] for _ in range(rows)]
    grid[rows // 2][columns // 2] = "C0"
    cells = sorted(
        [
            (r, c)
            for r in range(rows)
            for c in range(columns)
            if (r, c) < _mirror((r, c), rows, columns)
        ],
        key = lambda cell: _order(cell, rows, columns),
    )
    pairs = {"C%d" % k: 1 << (k - 1) for k in range(1, bits)}
    total = 0
    for share in pairs.values():
        total += share
    dealt = {name: 0 for name in pairs}
    for index in range(total):
        # The first capacitor furthest behind its share, its share of the
        # pairs dealt so far less its pairs, in whole multiples of 1 / total.
        name = None
        behind = None
        for n in pairs:
            b = (index + 1) * pairs[n] - dealt[n] * total
            if behind == None or b > behind:
                name, behind = n, b
        dealt[name] += 1
        for r, c in (cells[index], _mirror(cells[index], rows, columns)):
            grid[r][c] = name
    r, c = cells[-1]
    grid[r][c] = "CD"
    return grid

def _channel_height(grid):
    """The channels' height, which `grid`'s rows are pinned apart by.

    It is the parameters' `channel_base`, and their `track_pitch` for each
    track of the row with the most bottom plates' nets, so that it follows
    from `bits`. The pitch is a parameter because it is more than the
    tracks' metal's least width and space: the lowering keeps the room of a
    track's landing via's pad, which `rules()` doesn't give.
    """
    r = rules()
    tracks = max([len({name: None for name in row if name}) for row in grid])
    return r.snap_up(p().channel_base + tracks * p().track_pitch)

def _row(r):
    """The name of the grid's row `r`."""
    return "row%d" % r

def _nets(placed, row):
    """The nets of `row`'s feet, each once, in the order of their names."""
    nets = []
    for name, contact in placed.contacts.items():
        parts = name.split(".")
        if len(parts) == 4 and parts[0] == row.name and parts[2] == "b" and contact.net not in nets:
            nets.append(contact.net)
    return sorted(nets, key = lambda signal: signal.name)

def _shield(name):
    """A shield on vss named `name`, and its via down to vss's column.

    It runs from the cell's left edge right on the tracks' metal to the via,
    which keeps one cut by name. Gives the shield and the via.
    """
    drop = via(name + ".drop", bottom = ground, top = above_plate)
    shield = segment(
        name,
        boundary(name + ".left", layer = above_plate, side = "left"),
        drop,
        layer = above_plate,
        direction = "right",
    )
    return shield, drop

def _channel(row, nets, below):
    """The channel below `row`: its shields, its feet's stubs and its tracks.

    Each of `nets`' feet is left down by a stub on the bottom plates' metal
    to a via onto its net's track, which runs right to a via down to its
    column, its drop. Each via is ordered below the row's bound, next to it,
    which holds its pad the plate's space from the plate, as the lowering
    holds apart only an order's neighbours; and the shields' and the tracks'
    own shapes from the top down below the bound, above `below`, without
    their pads, which would hold the drops' pads at the columns, right of
    the rows, the plate's space from them too. The lower shield is held the
    plate's space from the row below with its pads, as the Python's stood,
    which keeps the top plates' capacitance to vss down; the upper, beside
    the feet, by its own shapes alone. Gives each net's drop and the shields'
    drops.
    """
    upper, upper_drop = _shield(row.name + ".shield.upper")
    drops = {}
    tracks = []
    for signal in nets:
        points = []
        for k, foot in enumerate(contacts(row, signal)):
            landing = via("%s.%s.via%d" % (row.name, signal.name, k), bottom = plate, top = above_plate)
            segment(
                "%s.%s.stub%d" % (row.name, signal.name, k),
                foot,
                landing,
                layer = plate,
                direction = "down",
            )
            top_to_bottom(bound(row), landing, name = "%s.%s.held%d" % (row.name, signal.name, k))
            points.append(landing)
        drop = via("%s.%s.drop" % (row.name, signal.name), bottom = column, top = above_plate)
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
        drops[signal] = drop
    lower, lower_drop = _shield(row.name + ".shield.lower")
    top_to_bottom(name = row.name + ".channel", own = True, *([bound(row), upper] + tracks + [lower, below]))
    top_to_bottom(lower, below, name = row.name + ".shield.lower.held")
    return drops, [lower_drop, upper_drop]

def _top(row):
    """`row`'s top plates joined over them, left to the top plate's column.

    Gives the via down to the column, the column's stop at the row.
    """
    pads = contacts(row, net("top"))
    drop = via(row.name + ".top.drop", bottom = column, top = above_plate)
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

_METALS = ["m1", "m2", "m3", "m4", "m5"]

def _column_width(layer):
    """A pin column's width on `layer`, as `Layout.column` draws one.

    It is the layer's least, or the widest pad across it of a via to it,
    from below or above, a multiple of twice the grid, so that a parent's
    via lands within the pin (stick_format.md, "Pins").
    """
    r = rules()
    width = r.width(layer)
    k = _METALS.index(layer)
    for below, above in ((_METALS[k - 1], layer), (layer, _METALS[k + 1])):
        cut = r.cut_between(below, above)
        width = max(width, cut.size_nm + 2 * r.enclosure(layer, cut.name).sides)
    step = 2 * r.grid
    return (width + step - 1) // step * step

def _column(name, stops, layer, width = None):
    """The pin of the net `name`, a column on `layer` over the cell's height.

    It runs from the cell's bottom edge to its top through `stops`, from the
    bottom up, `width` wide, or a via's pad where it is None. Gives its top
    piece.
    """
    points = [boundary(name + "_column.bottom", layer = layer, side = "bottom")] + stops
    points.append(boundary(name + "_column.top", layer = layer, side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s_column.%d" % (name, k),
            points[k],
            points[k + 1],
            layer = layer,
            direction = "up",
            min_width = width or _column_width(layer),
        )
    return piece

def layout():
    """The rows of units, their channels, the columns and the tie's run to vss.

    Returns:
      The authored physical interface of the capacitor array.
    """
    bottom_plates = [member.net for member in port_group("bottom_plates")]
    grid = _common_centroid(p().bits)
    rows = [r for r in reversed(range(len(grid)))]
    declared = [
        capacitor_units(
            _row(r),
            " ".join([name or "-" for name in grid[r]]),
            legs = "down",
        )
        for r in rows
    ]
    exclude_fill(
        why = "the array has no diffusion across gaps of 20 um and more, which " +
              "fill would otherwise have to meet, and fill in it would change its " +
              "units' parasitics and matching",
        *declared
    )
    if (p().channel_base == None) != (p().track_pitch == None):
        fail("the parameters' channel_base and track_pitch are set together, or neither is")
    gaps = []
    if p().channel_base != None:
        channel = _channel_height(grid)
        gaps = [exact_gap(declared[k], declared[k + 1], channel) for k in range(len(declared) - 1)]
    tie = rail("tie", net("vss"))
    placed = place_rows(declared + [tie], gaps = gaps)

    # The channels, each below its row, from the top down, and the shield
    # above the top row.
    top_shield, top_shield_drop = _shield("shield.top")
    top_to_bottom(top_shield, bound(declared[0]), name = "shield.top.over")
    track_drops = {}
    shield_drops = [top_shield_drop]
    for k, row in enumerate(declared):
        below = bound(declared[k + 1]) if k + 1 < len(declared) else bound(tie)
        drops, shields = _channel(row, _nets(placed, row), below)
        for signal, drop in drops.items():
            track_drops.setdefault(signal, []).append(drop)
        shield_drops = shields + shield_drops

    # Verify the collected bottom-plate nets equal the schematic's declared
    # `bottom_plates` port group, while keeping the deliberate sorted column
    # placement order.
    extra_plates = [signal.name for signal in track_drops if signal not in bottom_plates]
    missing_plates = [signal.name for signal in bottom_plates if signal not in track_drops]
    if extra_plates or missing_plates:
        parts = []
        if extra_plates:
            parts.append("unexpected nets %r" % (sorted(extra_plates),))
        if missing_plates:
            parts.append("missing nets %r" % (missing_plates,))
        fail(
            "collected bottom-plate nets do not match port_group(\"bottom_plates\"): %s" %
            "; ".join(parts),
        )

    # The top plate's column, left of the rows, through each row's drop from
    # the bottom up.
    top_column = _column("top", [_top(row) for row in reversed(declared)], column)
    for row in declared + [tie]:
        left_to_right(top_column, bound(row), name = "top." + row.name)

    # The bottom plates' columns right of the rows, in the order of their
    # nets, each through its drops from the bottom up, then vss's on m2,
    # which the tie's rail runs on to.
    plate_columns = {
        signal: _column(signal.name, list(reversed(track_drops[signal])), column)
        for signal in sorted(track_drops, key = lambda signal: signal.name)
    }
    columns = list(plate_columns.values())
    rail_end = route_point("tie.end", source = "tie.rail", continues = True)
    tie_drop = via("vss.tie", bottom = "m1", top = ground)
    segment("vss.rail", rail_end, tie_drop, layer = "m1", direction = "right")
    vss_column = _column("vss", [tie_drop] + shield_drops, ground, p().vss_width)
    columns.append(vss_column)
    for row in declared:
        left_to_right(name = "columns." + row.name, *([bound(row)] + columns))

    return interface(
        exports = [
            expose(port("top"), run(top_column)),
        ] + [
            expose(port(signal), run(plate_columns[signal]))
            for signal in bottom_plates
        ] + [
            expose(port("vss"), run(vss_column)),
        ],
        guarantees = [
            reaches(port("top"), to = "top"),
        ],
    )
