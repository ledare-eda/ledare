# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two mirrored rows whose gate straps face each other, as Stick's
gates_facing_mirrored.stk draws them: the upper strap escaping down to a
via and the lower one escaping up to the same via (`landing`); a wire on
m2 to it from a via held left of the rows, and a column landed on the
wire between the two (`via(..., on = ...)`), up to the top edge, the
bias's pin. The shared via and the column's are each its own image under
a mirror across x (`correspondence`), which the lowering holds on the
rows' axis, where the column's would stand left of it. Each row's sources
are collected on m2 beyond its row, and the tap's rail is the ground's
pin."""

def layout():
    """The rows, the facing straps on one via, the wire, the column and its image.

    Returns:
      The checked physical interface.
    """
    upper_row = row("upper", "MA | MB", sd = "up")
    lower_row = row("lower", "MC | MD", sd = "down")
    place_rows([
        upper_row,
        lower_row,
        rail("ground", net("vss")),
    ])
    [upper] = gate(upper_row, net("bias"))
    [lower] = gate(lower_row, net("bias"))
    shared = access("shared", upper, layer = "m2", side = "down")
    access("lower_reach", lower, side = "up", landing = shared.landing)
    end = via("end", bottom = "m2", top = "m3")
    segment("wire", end, shared.landing, layer = "m2", direction = "right")
    left_to_right(end, bound(upper_row), own = True, name = "end_beyond")
    lift = via("lift", bottom = "m2", top = "m3", on = (end, shared.landing))
    column = segment(
        "column",
        lift,
        boundary("column_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    ground_pin = route_point("ground_pin", source = "ground.rail")
    collect("upper_sources", contacts(upper_row, net("up_s")), layer = "m2", side = "up")
    collect("lower_sources", contacts(lower_row, net("low_s")), layer = "m2", side = "down")
    correspondence(
        "axis",
        [(shared.landing, shared.landing), (lift, lift)],
        kind = "mirror_x",
        about = (upper, upper),
    )
    return interface(
        exports = [
            expose(port("bias"), column),
            expose(port("vss"), ground_pin),
        ],
    )
