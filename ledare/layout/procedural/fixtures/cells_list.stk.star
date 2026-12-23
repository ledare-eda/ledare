# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""cells_dac.stk.star, its arrays' row of cells given as a list of its cells, `"|"` its axis.

It writes what cells_dac writes, but its sources' lines.

The comparator, XC, is a row of cells above the arrays' mirrored row,
XP mirrored left of the axis and XN right of it, the two rows abutting,
each array's top plate's pin meeting the comparator's input of its net.
The arrays' fill exclusions merge over the gap between them. The
arrays' ground rails each rise to m2 at a via on the rail, XN's the
image of XP's, and fall to the cell's bottom edge, the ground's pins;
the comparator's supply rail and XP's top plate pin are passed through
as the block's pins.
"""

def layout():
    """The rows of cells, their meets, the arrays' grounds and the pins passed through."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", [part("XP"), "|", part("XN")], mirrored = [part("XP")])
    meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn")))
    exclude_fill(arrays, why = "the arrays' areas, merged over the gap between them")
    place_rows(
        [comparator, arrays],
        gaps = [exact_gap(comparator, arrays, 0)],
    )

    # XP's ground rail, risen to m2 and fallen to the bottom edge, and XN's,
    # its image about the axis between the two rails.
    [xp_vss, xn_vss] = contacts(arrays, net("vss"))
    rise = land("vss_rise", xp_vss, top = "m2")
    fall = segment(
        "vss_fall",
        rise,
        boundary("vss_bottom", layer = "m2", side = "bottom"),
        layer = "m2",
        direction = "down",
    )
    side = image(
        "vss_side",
        [rise, fall],
        kind = "mirror_x",
        attach = {xp_vss: xn_vss},
        about = (xp_vss, xn_vss),
    )
    # The comparator's supply rail and XP's top plate, passed through.
    [vdd] = contacts(comparator, net("vdd"))
    topp = route_point("topp_pin", source = "arrays.XP.top")
    return interface(
        exports = [
            expose(port("vss"), sites = {"left": fall, "right": side.counterpart(fall)}),
            expose(port("vdd"), vdd),
            expose(port("topp"), topp),
        ],
        requires_from_parent = [
            connect(port("vss"), all_sites = True),
        ],
    )
