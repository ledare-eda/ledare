# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Symmetric pairs of MIM capacitors drawn from one or two mirrored rows of
capacitor units (capacitor pairs step 2), over a substrate tie to vss.
Modeled on units.stk.star, with each row's channel on its `legs` side (above
when `"up"`, below when `"down"`) and one `exclude_fill` merging the units'
fill exclusions (gf180mcuD's DE.4)."""

plate = "m4" if pdk() == "gf180mcuD" else "m3"
above_plate = "m5" if pdk() == "gf180mcuD" else "m4"
column = "m3"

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
    export(net, piece, run = True)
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

def _channel(row, nets, legs, below):
    """The channel on `row`'s `legs` side, from each foot to its drop via."""
    direction = "down" if legs == "down" else "up"
    drops = {}
    tracks = []
    for net in nets:
        points = []
        for k, foot in enumerate(contacts(row, net)):
            landing = via(
                "%s.%s.via%d" % (row, net, k),
                bottom = plate,
                top = above_plate,
            )
            segment(
                "%s.%s.stub%d" % (row, net, k),
                foot,
                landing,
                layer = plate,
                direction = direction,
            )
            points.append(landing)
        drop = via(
            "%s.%s.drop" % (row, net),
            bottom = column,
            top = above_plate,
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
            if legs == "down":
                above(bound(row), track, name = "%s.%s.held%d" % (row, net, k))
            else:
                above(track, bound(row), name = "%s.%s.held%d" % (row, net, k))
        drops[net] = drop
    if legs == "down":
        above(name = row + ".channel", *([bound(row)] + tracks + below))
    else:
        above(name = row + ".channel", *(tracks + [bound(row)]))
    return drops

def _top(row):
    """`row`'s top plates joined over them, left to a via down to their column."""
    pads = contacts(row, "top")
    drop = via(row + ".top.drop", bottom = column, top = above_plate)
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
    """One or two rows of capacitor units, their channels, columns and tie."""
    upper_legs = p().upper_legs or "down"
    lower_legs = p().lower_legs or "down"
    upper = capacitor_units("upper", p().upper, legs = upper_legs)
    has_lower = bool(p().lower)
    if has_lower:
        lower = capacitor_units("lower", p().lower, legs = lower_legs)
        exclude_fill(
            "upper",
            "lower",
            why = "the paired rows' units' fill exclusions, merged over both rows (DE.4)",
        )
        rows = [upper, lower, rail("tie", "vss")]
    else:
        exclude_fill(
            "upper",
            why = "the mirrored row's units' fill exclusions, merged across the row (DE.4)",
        )
        rows = [upper, rail("tie", "vss")]

    placed = place_rows(rows)

    upper_nets = _nets(placed, "upper")
    upper_below = [bound("lower")] if has_lower else [bound("tie")]
    upper_drops = _channel("upper", upper_nets, upper_legs, upper_below)
    lower_nets = _nets(placed, "lower") if has_lower else []
    lower_drops = _channel("lower", lower_nets, lower_legs, [bound("tie")]) if has_lower else {}

    top_stops = ([_top("lower")] if has_lower else []) + [_top("upper")]
    top_column = _column("top", top_stops)
    left_of(top_column, bound("upper"), name = "top.upper")
    if has_lower:
        left_of(top_column, bound("lower"), name = "top.lower")

    nets = upper_nets + [net for net in lower_nets if net not in upper_nets]
    columns = []
    for net in nets:
        stops = []
        if net in lower_drops:
            stops.append(lower_drops[net])
        if net in upper_drops:
            stops.append(upper_drops[net])
        columns.append(_column(net, stops))
    rail_end = terminal("tie.end", source = "tie.rail")
    vss_drop = via("vss.drop", bottom = "m1", top = column)
    segment("vss.rail", rail_end, vss_drop, layer = "m1", direction = "right", continues = True)
    columns.append(_column("vss", [vss_drop]))
    left_of(name = "columns.upper", *([bound("upper")] + columns))
    if has_lower:
        left_of(bound("lower"), columns[0], name = "columns.lower")
