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

def _column(net, stops):
    """`net`'s pin, a column on m3 from the cell's bottom edge to its top."""
    points = [boundary(net + "_column.bottom", layer = column, side = "bottom")] + stops
    points.append(boundary(net + "_column.top", layer = column, side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s_column.%d" % (net, k),
            points[k],
            points[k + 1],
            layer = column,
            direction = "up",
        )
    return piece

def _nets(placed, row):
    """The nets of `row`'s feet, left to right, each once."""
    feet = []
    for name, pin in placed.pins.items():
        parts = name.split(".")
        if len(parts) == 4 and parts[0] == row and parts[2] == "b":
            feet.append(pin)
    nets = []
    for pin in sorted(feet, key = lambda pin: pin.rect.cx):
        if pin.net not in nets:
            nets.append(pin.net)
    return nets

def _channel(row, nets, below):
    """The channel below `row`: each foot's stub and via, and each net's track."""
    drops = {}
    tracks = []
    for net in nets:
        points = []
        for k, foot in enumerate(contacts(row, net)):
            landing = via(
                "%s.%s.via%d" % (row, net, k),
                bottom = plate,
                top = above_plate,
                cuts = "two_y",
            )
            segment(
                "%s.%s.stub%d" % (row, net, k),
                foot,
                landing,
                layer = plate,
                direction = "down",
            )
            points.append(landing)
        drop = via(
            "%s.%s.drop" % (row, net),
            bottom = column,
            top = above_plate,
            cuts = "two_y",
        )
        points.append(drop)
        for k in range(len(points) - 1):
            track = segment(
                "%s.%s.track%d" % (row, net, k),
                points[k],
                points[k + 1],
                layer = above_plate,
                direction = "right",
            )
            if k == 0:
                tracks.append(track)
            above(bound(row), track, name = "%s.%s.held%d" % (row, net, k))
        drops[net] = drop
    above(name = row + ".channel", *([bound(row)] + tracks + [below]))
    return drops

def _top(row):
    """`row`'s top plates joined over them, left to a via down to their column."""
    pads = contacts(row, "top")
    drop = via(row + ".top.drop", bottom = column, top = above_plate, cuts = "two_y")
    segment(row + ".top.run", drop, pads[0], layer = above_plate, direction = "right")
    for k in range(len(pads) - 1):
        segment(
            "%s.top.%d" % (row, k),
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
    declared = []
    names = []
    for g in range(4):
        group_names = []
        for r, pattern in enumerate(_group_patterns(g)):
            row_name = "g%dr%d" % (g, r)
            declared.append(capacitor_units(row_name, pattern, legs = "down"))
            names.append(row_name)
            group_names.append(row_name)
        exclude_fill(
            why = "group %d of the 8-bit array, keeping its fill exclusion under DE.3's 15000 um^2" % g,
            *group_names
        )

    # Pin every row-to-row gap: 3.6 um for the 1-track channels within a group,
    # 20.0 um for DE.4 between adjacent groups (holding the 5-track channel too),
    # and 10.0 um above the substrate tie for the bottom 5-track channel.
    gaps = []
    for k in range(len(names) - 1):
        gap_nm = 20000 if (k % 4) == 3 else 3600
        gaps.append(exact_gap(names[k], names[k + 1], gap_nm))
    gaps.append(exact_gap(names[-1], "tie", 10000))

    placed = place_rows(declared + [rail("tie", "vss")], gaps = gaps)

    track_drops = {}
    for k, row_name in enumerate(names):
        below = bound(names[k + 1]) if k + 1 < len(names) else bound("tie")
        drops = _channel(row_name, _nets(placed, row_name), below)
        for net, drop in drops.items():
            track_drops.setdefault(net, []).append(drop)

    top_column = _column("top", [_top(row_name) for row_name in reversed(names)])
    for row_name in names + ["tie"]:
        left_of(top_column, bound(row_name), name = "top." + row_name)

    bit_nets = ["b7", "b6", "b5", "b4", "b3", "b2", "b1", "b0", "bd"]
    bit_columns = [
        _column(net, list(reversed(track_drops[net])))
        for net in bit_nets
    ]
    rail_end = terminal("tie.end", source = "tie.rail")
    vss_drop = via("vss.drop", bottom = "m1", top = column, cuts = "two_y")
    segment("vss.rail", rail_end, vss_drop, layer = "m1", direction = "right", continues = True)
    vss_column = _column("vss", [vss_drop])
    columns = bit_columns + [vss_column]
    for row_name in names:
        left_of(name = "columns." + row_name, *([bound(row_name)] + columns))
    return interface(
        ports = [port("top", run(top_column))] +
                [port(net, run(col)) for net, col in zip(bit_nets, bit_columns)] +
                [port("vss", run(vss_column))],
    )
