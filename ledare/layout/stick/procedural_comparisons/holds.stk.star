# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The holds that a diagram writes of its columns' places, as a script
states them: a strap's landing held flush with its rail's right end, on m1;
a column written between the bands' ends held within each band whose
height it reaches, by its points; and the column ordered left of a row's
contacts, against each one's support, of their own shapes. Each in the
order in which Stick's expansion writes them, the strap's at the strap and
the column's after. The comparison holds the withins and those orders to
the diagram's, each name of the script's taken as the diagram's name of
the same thing."""

def layout():
    """The rows, the ground's strap, the output's column and the holds."""
    top_rail = rail("top", net("vdd"))
    loads = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    ground = rail("ground", net("vss"))
    rows = place_rows([
        top_rail,
        loads,
        pair,
        row("tail", "M0", sd = "up"),
        ground,
    ])

    # The ground rail's right end strapped on m2 to a column beyond it,
    # its landing flush with that end on the rail's metal.
    contact = route_point("vss_strap.pin", source = "ground.rail")
    landing = via("vss_strap_ground", bottom = "m1", top = "m2", at = contact)
    within(landing, rail_bound(ground), end = "right", layers = ["m1"])
    foot = via("vss_foot", bottom = "m2", top = "m3")
    segment("vss_strap", landing, foot, layer = "m2", direction = "right")
    bottom = boundary("vss_bottom", layer = "m3", side = "bottom")
    segment("vss_column", foot, bottom, layer = "m3", direction = "down")

    # outn's contact on the pair, its wire on m2 and its column up to the
    # top, within the rows that it reaches, as the diagram writes it
    # between the rows' ends.
    [outn] = contacts(pair, net("outn"))
    reach = access("outn_reach", outn, layer = "m2", side = "up")
    joint = via("outn_end", bottom = "m2", top = "m3")
    segment("outn_wire", reach.landing, joint, layer = "m2", direction = "right")
    top = boundary("outn_top", layer = "m3", side = "top")
    column = segment("outn_column", joint, top, layer = "m3", direction = "up")
    for held in [top_rail, loads]:
        within(column, bound(held), points = True)

    # The column left of each of the pair's outp contacts, which no wire
    # takes, against its support.
    for name, placed in rows.contacts.items():
        if name.startswith("pair.") and ".sd." in name and placed.net == net("outp"):
            left_to_right(column, support(name), own = True)
