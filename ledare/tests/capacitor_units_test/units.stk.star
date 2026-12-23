# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rows of capacitor units, as the capacitor array's are drawn: the units of
`p().upper` over those of `p().lower`, each turned as the parameters say,
their legs down into a channel below each row, over a tie of the substrate
to vss. In each channel, each unit's foot is left by a stub on the bottom
plates' metal, down to a via onto its net's track on the metal above, which
an order of its own holds below the row's bound, next to it, so that its pad
stands the plate's space from the plate as the decks take it; each track
runs right to its net's column on m3, right of the rows, which is the net's
pin over the cell's height. Each row's top plates are joined over them on
the metal above, to the top plates' column, left of the rows. The tie's
rail runs on right on m1, under the columns, to vss's, the outermost. The
units' fill exclusions merge over both rows, which gf180mcuD's DE.4 asks."""

plate = "m4" if pdk() == "gf180mcuD" else "m3"
above_plate = "m5" if pdk() == "gf180mcuD" else "m4"
column = "m3"

def _column(name, stops):
    """`name`'s pin, a column on m3 from the cell's bottom edge to its top.

    It passes through `stops`, from the bottom up; gives its top piece,
    which it exports.
    """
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
    """The channel below `row`: each foot's stub and via, and each net's track.

    Each of `nets`' feet is left down by a stub on the bottom plates' metal
    to a via onto its net's track, which runs right to a via down to its
    column, its drop. Each piece of a track is ordered below the row's
    bound, next to it, which holds each via's pad the plate's space from the
    plate, as the lowering holds apart only an order's neighbours; and the
    tracks from the top down below the bound and above `below`. Gives each
    net's drop.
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
                cuts = p().channel_cuts or None,
            )
            segment(
                "%s.%s.stub%d" % (row.name, signal.name, k),
                foot,
                landing,
                layer = plate,
                direction = "down",
                min_width = p().stub_width or 0,
            )
            points.append(landing)
        drop = via(
            "%s.%s.drop" % (row.name, signal.name),
            bottom = column,
            top = above_plate,
            cuts = p().channel_cuts or None,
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
    """`row`'s top plates joined over them, left to a via down to their column.

    Gives the via, the top plates' column's stop at the row.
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

def _turns(pattern, turn):
    """Each capacitor of `pattern` turned `turn`, none where it is 0."""
    if not turn:
        return {}
    return {part(name): turn for name in pattern.split() if name != "-"}

def layout():
    """The rows, their channels, the columns and the tie's run to vss.

    Returns:
      The authored physical interface.
    """
    upper = capacitor_units(
        "upper",
        p().upper,
        legs = "down",
        turned = _turns(p().upper, p().upper_turn),
    )
    lower = capacitor_units(
        "lower",
        p().lower,
        legs = "down",
        turned = _turns(p().lower, p().lower_turn),
    )
    exclude_fill(
        upper,
        lower,
        why = "the units' own exclusions, merged over the rows and the channel " +
              "between them, which DE.4 holds 20 um apart where they don't merge",
    )
    gaps = []
    if p().channel != None:
        gaps = [exact_gap(upper, lower, p().channel)]
    tie = rail("tie", net("vss"))
    placed = place_rows([upper, lower, tie], gaps = gaps)

    upper_nets = _nets(placed, upper)
    lower_nets = _nets(placed, lower)
    upper_drops = _channel(upper, upper_nets, [bound(lower)])
    lower_drops = _channel(lower, lower_nets, [bound(tie)])

    # The top plates' column, left of the rows.
    top_column = _column("top", [_top(lower), _top(upper)])
    left_to_right(top_column, bound(upper), name = "top.upper")
    left_to_right(top_column, bound(lower), name = "top.lower")

    # The bottom plates' columns right of the rows, in the order of their
    # nets' first feet, the upper row's first, each through its drops from
    # the bottom up, then vss's, which the tie's rail runs on to.
    nets = upper_nets + [signal for signal in lower_nets if signal not in upper_nets]
    net_columns = []
    for signal in nets:
        stops = []
        if signal in lower_drops:
            stops.append(lower_drops[signal])
        if signal in upper_drops:
            stops.append(upper_drops[signal])
        net_columns.append((signal, _column(signal.name, stops)))
    rail_end = route_point("tie.end", source = "tie.rail")
    vss_drop = via("vss.drop", bottom = "m1", top = column)
    segment("vss.rail", rail_end, vss_drop, layer = "m1", direction = "right", continues = True)
    vss_column = _column("vss", [vss_drop])
    columns = [col for _, col in net_columns] + [vss_column]
    left_to_right(name = "columns.upper", *([bound(upper)] + columns))
    left_to_right(bound(lower), columns[0], name = "columns.lower")
    return interface(
        exports = [expose(port("top"), run(top_column))] +
                  [expose(port(signal), run(col)) for signal, col in net_columns] +
                  [expose(port("vss"), run(vss_column))],
    )
