# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""CA's four units, one in each of four drawings (parallel passives, step
3a): `t`, which `s` places below its own unit; `s`; the block's own layout,
below `s`; and `u`, below that.

Every drawing draws its unit alike, centred on its axis, its pad's run left
to a column of top and its foot's track right, in a channel below it, to a
column of ba, so that each drawing's columns stand where the others' do: `t`
and `u` each draw their columns from their bottom edge to their top edge,
their pins; `s` drops its own unit's pad and foot onto `t`'s columns and
passes them through, its pins; and the block's own layout joins `s`'s pins
straight down to `u`'s through its own unit's drops, over a tie of the
substrate's."""

plate = "m4"
above_plate = "m5"
column = "m3"

# The leaves' pin columns' width: wider than m3's least, so that a placer's
# join, which stands on a pin within its width, meets two cells' pins that
# their rows of cells centre a few nm apart.
PIN_WIDTH = 600

def _drops(row, below):
    """The drops of `row`'s unit: its pad's and its foot's.

    Its pad's run left on m5 to a via down to m3, and its foot's stub down
    on m4 to a via up to m5, then a track right to a via down to m3, in the
    channel below the row, above `below`.
    """
    [pad] = contacts(row, net("top"))
    top = via(row.name + ".top.drop", bottom = column, top = above_plate, cuts = "two_y")
    segment(row.name + ".top.run", top, pad, layer = above_plate, direction = "right")
    [foot] = contacts(row, net("ba"))
    landing = via(row.name + ".ba.via", bottom = plate, top = above_plate, cuts = "two_y")
    segment(row.name + ".ba.stub", foot, landing, layer = plate, direction = "down")
    ba = via(row.name + ".ba.drop", bottom = column, top = above_plate, cuts = "two_y")
    track = segment(row.name + ".ba.track", landing, ba, layer = above_plate, direction = "right")
    top_to_bottom(name = row.name + ".channel", *([bound(row), track] + below))
    return top, ba

def _column(signal, stops):
    """`signal`'s pin, a column on m3, `PIN_WIDTH` wide.

    It runs from the cell's bottom edge through `stops` to its top edge.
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

def _leaf(name):
    """One unit of CA in the row named `name`, its columns its pins."""
    row = capacitor_units(name, "CA", legs = "down")
    place_rows([row])
    top, ba = _drops(row, [])
    top_column = _column("top", [top])
    ba_column = _column("ba", [ba])
    left_to_right(top_column, bound(row), name = "top." + row.name)
    left_to_right(bound(row), ba_column, name = "ba." + row.name)
    return interface(
        exports = [
            expose(net("top"), run(top_column)),
            expose(net("ba"), run(ba_column)),
        ],
    )

def t():
    """One unit of CA, which `s` places."""
    return _leaf("t")

def u():
    """One unit of CA, beside `s`."""
    return _leaf("u")

def s():
    """One unit of CA over `t`, dropped onto `t`'s columns, its pins.

    Returns:
      The authored physical interface.
    """
    s_row = capacitor_units("s", "CA", legs = "down")
    ts = cell("ts", subcell(t))
    place_rows(
        [s_row, ts],
        gaps = [exact_gap(s_row, ts, 25000)],
    )
    top, ba = _drops(s_row, [bound(ts)])
    ports = []
    for signal, drop in (("top", top), ("ba", ba)):
        [contact] = contacts(ts, net(signal))
        segment(signal + ".down", drop, contact, layer = column, direction = "down")
        ports.append(expose(net(signal), contact))
    return interface(exports = ports)

def layout():
    """`s`, the block's own unit of CA and `u`, in a column, over a tie.

    Each net's pins are joined straight down through the block's own unit's
    drops.

    Returns:
      The authored physical interface.
    """
    ss = cell("ss", subcell(s))
    own = capacitor_units("own", "CA", legs = "down")
    us = cell("us", subcell(u))
    tie = rail("tie", net("vss"))
    place_rows(
        [
            ss,
            own,
            us,
            tie,
        ],
        gaps = [
            exact_gap(ss, own, 25000),
            exact_gap(own, us, 25000),
            exact_gap(us, tie, 10000),
        ],
    )
    top, ba = _drops(own, [bound(us)])
    ports = []
    for signal, drop in (("top", top), ("ba", ba)):
        [upper] = contacts(ss, net(signal))
        [lower] = contacts(us, net(signal))
        segment(signal + ".upper", upper, drop, layer = column, direction = "down")
        segment(signal + ".lower", drop, lower, layer = column, direction = "down")
        ports.append(expose(port(signal), upper))
    ports.append(expose(port("vss"), route_point("tie.pin", source = "tie.rail")))
    return interface(exports = ports)
