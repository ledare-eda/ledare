# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two units of capacitor C with legs down over a vss substrate tie."""

plate = "m4" if pdk() == "gf180mcuD" else "m3"
above_plate = "m5" if pdk() == "gf180mcuD" else "m4"

def layout():
    """Place C's two units over a vss tie, route top and bottom, and export ports.

    Returns:
      The authored physical interface.
    """
    units = capacitor_units("units", "C C", legs = "down")
    exclude_fill(units, why = "an array, whose units' exclusions merge")
    tie = rail("tie", net("vss"))
    place_rows([units, tie], gaps = [least_gap(units, tie, 8000)])

    pads = contacts(units, net("top"))
    top_run = segment("top_join", pads[0], pads[1], layer = above_plate, direction = "right")

    feet = contacts(units, net("bottom"))
    v0 = via("b_via0", bottom = plate, top = above_plate)
    v1 = via("b_via1", bottom = plate, top = above_plate)
    segment("b_stub0", feet[0], v0, layer = plate, direction = "down")
    segment("b_stub1", feet[1], v1, layer = plate, direction = "down")
    track = segment("b_track", v0, v1, layer = above_plate, direction = "right")
    top_to_bottom(bound(units), track, bound(tie), name = "channel")
    return interface(
        exports = [
            expose(port("top"), top_run),
            expose(port("bottom"), track),
            expose(port("vss"), route_point("tie_rail", source = "tie.rail")),
        ],
    )
