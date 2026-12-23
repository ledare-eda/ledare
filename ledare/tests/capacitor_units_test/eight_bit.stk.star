# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An 8-bit MIM capacitor array in one layout with four `exclude_fill`
statements of four rows each (16 rows x 16 units = 256 units of 5 um square on
gf180mcuD).

All 16 rows in one exclusion would exceed DE.3's 15,000 um^2. Splitting the
rows into four 4-row statements puts C2..C7 across all four statements and C1
across two, keeping each group's exclusion around 4,400 um^2 and holding DE.4's
20 um between the four groups' exclusions. Within each group, rows 0..2 carry a
single bottom-plate net each (1-track channel, 3.6 um pinned); row 3 carries
five nets (5-track channel), placed in the 20 um DE.4 gap between groups (and
above the bottom substrate tie)."""

plate = "m4"
above_plate = "m5"
column = "m3"

# Four 4-row groups: each holds 32 x C7, 16 x C6, 8 x C5, 4 x C4, 2 x C3,
# 1 x C2, plus one unit from [C0, C1, C1, CD] across the four groups.
_TAILS = ["C0", "C1", "C1", "CD"]

def _group_patterns(group):
    """The four 16-unit row patterns of `group` (0..3)."""
    return [
        " ".join(["C7"] * 16),
        " ".join(["C7"] * 16),
        " ".join(["C6"] * 16),
        " ".join(["C5"] * 8 + ["C4"] * 4 + ["C3"] * 2 + ["C2", _TAILS[group]]),
    ]

def _column(name, stops):
    """`name`'s pin, a column on m3 from the cell's bottom edge to its top."""
    points = [boundary(name + "_column.bottom", layer = column, side = "bottom")] + stops
    points.append(boundary(name + "_column.top", layer = column, side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s_column.%d" % (name, k),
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
    """The channel below `row`: each foot's stub and via, and each net's track."""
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
    top_to_bottom(name = row.name + ".channel", *([bound(row)] + tracks + [below]))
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

def layout():
    """Sixteen rows of units in four `exclude_fill` statements over a tie.

    Returns:
      The authored physical interface.
    """
    rows = []
    for g in range(4):
        group = []
        for r, pattern in enumerate(_group_patterns(g)):
            group.append(capacitor_units("g%dr%d" % (g, r), pattern, legs = "down"))
        rows.extend(group)
        exclude_fill(
            why = "group %d of the 8-bit array, keeping its fill exclusion under DE.3's 15000 um^2" % g,
            *group
        )

    # Pin every row-to-row gap: 3.6 um for the 1-track channels within a group,
    # 20.0 um for DE.4 between adjacent groups (holding the 5-track channel too),
    # and 10.0 um above the substrate tie for the bottom 5-track channel.
    tie = rail("tie", net("vss"))
    gaps = []
    for k in range(len(rows) - 1):
        gap_nm = 20000 if (k % 4) == 3 else 3600
        gaps.append(exact_gap(rows[k], rows[k + 1], gap_nm))
    gaps.append(exact_gap(rows[-1], tie, 10000))

    placed = place_rows(rows + [tie], gaps = gaps)

    track_drops = {}
    for k, row in enumerate(rows):
        below = bound(rows[k + 1]) if k + 1 < len(rows) else bound(tie)
        drops = _channel(row, _nets(placed, row), below)
        for signal, drop in drops.items():
            track_drops.setdefault(signal, []).append(drop)

    top_column = _column("top", [_top(row) for row in reversed(rows)])
    for row in rows + [tie]:
        left_to_right(top_column, bound(row), name = "top." + row.name)

    bit_nets = [net(name) for name in ("b7", "b6", "b5", "b4", "b3", "b2", "b1", "b0", "bd")]
    bit_columns = [
        _column(signal.name, list(reversed(track_drops[signal])))
        for signal in bit_nets
    ]
    rail_end = route_point("tie.end", source = "tie.rail")
    vss_drop = via("vss.drop", bottom = "m1", top = column, cuts = "two_y")
    segment("vss.rail", rail_end, vss_drop, layer = "m1", direction = "right", continues = True)
    vss_column = _column("vss", [vss_drop])
    columns = bit_columns + [vss_column]
    for row in rows:
        left_to_right(name = "columns." + row.name, *([bound(row)] + columns))
    return interface(
        exports = [expose(port("top"), run(top_column))] +
                  [expose(port(signal), run(col)) for signal, col in zip(bit_nets, bit_columns)] +
                  [expose(port("vss"), run(vss_column))],
    )
