# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The holds beside the orders, as Stick's expansion writes them of a
diagram: a column held within the rows that it crosses by its points, a
strap's landing flush with its rail's right end on m1, the column ordered
of its own shapes against a contact's support, which no wire takes;
mirrored-across-middle fill (`mirrored_fill()`); and the gaps of the rows
about the pair held alike."""

def layout():
    """The rows, a strap on the ground rail, a column and the holds."""
    top = rail("top", net("vdd"))
    loads = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    ground = rail("ground", net("vss"))
    rows = place_rows([
        top,
        loads,
        pair,
        tail,
        ground,
    ])
    contact = route_point("strap.pin", source = "ground.rail")
    landing = via("strap_ground", bottom = "m1", top = "m2", at = contact)
    within(landing, rail_bound(ground), end = "right", layers = ["m1"])
    foot = via("foot", bottom = "m2", top = "m3")
    segment("strap", landing, foot, layer = "m2", direction = "right")
    edge = boundary("edge", layer = "m3", side = "top")
    column = segment("column", foot, edge, layer = "m3", direction = "up")
    for held in [tail, pair, loads, top]:
        within(column, bound(held), points = True)
    [outp] = [name for name in rows.contacts if name.startswith("pair.outp.sd.")]
    left_to_right(support(outp), column, own = True)
    mirrored_fill()
    alike([(loads, pair), (pair, tail)], why = "the pair's gaps, alike above and below")
