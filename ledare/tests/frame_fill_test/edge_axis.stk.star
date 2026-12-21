# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""axis.stk.star's two frames, the right one naming as its `axis` a free
`mirror_y` correspondence of one pair: the vss rail's end at the cell's
right edge with itself, about the tie's own pin. A boundary at the right
edge sits at the edge across, but the lowering holds its height about the
correspondence's free centre as any node's, so it establishes the frame's
axis height, the tie's centre; the drawing reads it of the lowering's
points rather than setting it aside as it sets aside a boundary at the top
or bottom edge, whose height is the edge's. On gf180mcuD each pair's rows
state one `exclude_fill`, which merges their exclusions (DE.4); on sky130A
the fill stands beside them, mirrored."""

plate = "m4" if pdk() == "gf180mcuD" else "m3"
above_plate = "m5" if pdk() == "gf180mcuD" else "m4"
column = "m3"

def _route(x):
    """Routes frame `x`'s rows under `mirror_y`.

    The rows are `upper_<x>` (legs up) over `tie_<x>` over `lower_<x>` (legs
    down), the lower half the upper's image, `lower_side_<x>`: its `bn` and
    `top` to the top edge, its `bp` to the bottom edge.

    Args:
      x: the frame's letter, which names its rows, nets and things.

    Returns:
      The image of the frame's lower half.
    """
    upper = "upper_" + x
    lower = "lower_" + x
    [u_top] = contacts(upper, "top_" + x)
    [l_top] = contacts(lower, "top_" + x)
    [u_foot] = contacts(upper, "bn_" + x)
    [l_foot] = contacts(lower, "bp_" + x)

    # Upper half: bn right and up to the top edge, top left and up to the top edge.
    u_via = via(upper + ".bn.via", bottom = plate, top = above_plate)
    u_stub = segment(upper + ".bn.stub", u_foot, u_via, layer = plate, direction = "up")
    bn_drop = via("bn_%s.drop" % x, bottom = column, top = above_plate)
    bn_track = segment("bn_%s.track" % x, u_via, bn_drop, layer = above_plate, direction = "right")
    bn_col = segment(
        "bn_%s.col" % x,
        bn_drop,
        boundary("bn_%s.top" % x, layer = column, side = "top"),
        layer = column,
        direction = "up",
    )

    top_u_drop = via(upper + ".top.drop", bottom = column, top = above_plate)
    top_u_run = segment(upper + ".top.run", top_u_drop, u_top, layer = above_plate, direction = "right")
    top_u_col = segment(
        "top_%s.col.upper" % x,
        top_u_drop,
        boundary("top_%s.top" % x, layer = column, side = "top"),
        layer = column,
        direction = "up",
    )

    lower_side = image(
        "lower_side_" + x,
        [u_via, u_stub, bn_drop, bn_track, bn_col, top_u_drop, top_u_run, top_u_col],
        kind = "mirror_y",
        attach = {u_foot: l_foot, u_top: l_top},
        about = (u_top, l_top),
    )

    top_l_drop = lower_side.counterpart(top_u_drop)
    top_mid = segment("top_%s.col.mid" % x, top_l_drop, top_u_drop, layer = column, direction = "up")

    above(bn_track, bound(upper), name = upper + ".bn.held")
    above(bound(lower), lower_side.counterpart(bn_track), name = lower + ".bp.held")
    left_of(top_mid, bound(upper), bn_col, name = upper + ".cols")
    left_of(top_mid, bound(lower), lower_side.counterpart(bn_col), name = lower + ".cols")
    left_of(top_mid, bound("tie_" + x), bn_col, name = "tie_%s.cols" % x)
    return lower_side, [
        port("bn_" + x, bn_col),
        port("bp_" + x, lower_side.counterpart(bn_col)),
        port("top_" + x, run(top_mid)),
    ]

def _frame(x, upper, lower, axis):
    """Frame `x`: `upper` over its tie over `lower`, mirrored top to bottom about `axis`."""
    return frame(
        "caps_" + x,
        [
            capacitor_units("upper_" + x, upper, legs = "up"),
            rail("tie_" + x, "vss"),
            capacitor_units("lower_" + x, lower, legs = "down"),
        ],
        images = [("upper_" + x, "lower_" + x)],
        top_to_bottom = True,
        axis = axis,
    )

def layout():
    """The two frames, the left naming its tie and the right the edge's.

    Returns:
      The authored physical interface.
    """
    left = _frame("a", "C1", "C2", "tie_a")
    right = _frame("b", "C3", "C4", "edge_axis")
    if pdk() == "gf180mcuD":
        for x in ("a", "b"):
            exclude_fill(
                "upper_" + x,
                "lower_" + x,
                why = "the paired rows' units' fill exclusions, merged over both rows (DE.4)",
            )
    place_rows([left, right], align = ("tie_a", "tie_b"))
    ports = []
    for x in ("a", "b"):
        alike(
            [("upper_" + x, "tie_" + x), ("tie_" + x, "lower_" + x)],
            why = "the image rows stand at equal distances from the substrate tie",
        )
        _, frame_ports = _route(x)
        ports.extend(frame_ports)

    # The ties joined on m1 and the right one run to the right edge.
    segment(
        "vss.link",
        terminal("tie_a.right", source = "tie_a.rail"),
        terminal("tie_b.left", source = "tie_b.rail"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    tie = terminal("tie_b.right", source = "tie_b.rail")
    edge = boundary("vss.right", layer = "m1", side = "right")
    vss_rail = segment(
        "vss.rail",
        tie,
        edge,
        layer = "m1",
        direction = "right",
        continues = True,
    )

    # The right edge's end of the rail, its own image about the tie's height.
    correspondence("edge_axis", [(edge, edge)], kind = "mirror_y", about = (tie, tie), free = ["y"])
    ports.append(port("vss", vss_rail))
    return interface(ports = ports)
