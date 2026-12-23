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

def _route(x, upper, tie, lower):
    """Routes frame `x`'s rows under `mirror_y`.

    The rows are `upper` (legs up) over `tie` over `lower` (legs down), the
    lower half the upper's image, `lower_side_<x>`: its `bn` and `top` to the
    top edge, its `bp` to the bottom edge.

    Args:
      x: the frame's letter, which names its nets and things.
      upper: its upper row.
      tie: its tie, a rail.
      lower: its lower row.

    Returns:
      The image of the frame's lower half.
    """
    [u_top] = contacts(upper, net("top_" + x))
    [l_top] = contacts(lower, net("top_" + x))
    [u_foot] = contacts(upper, net("bn_" + x))
    [l_foot] = contacts(lower, net("bp_" + x))

    # Upper half: bn right and up to the top edge, top left and up to the top edge.
    u_via = via(upper.name + ".bn.via", bottom = plate, top = above_plate)
    u_stub = segment(upper.name + ".bn.stub", u_foot, u_via, layer = plate, direction = "up")
    bn_drop = via("bn_%s.drop" % x, bottom = column, top = above_plate)
    bn_track = segment("bn_%s.track" % x, u_via, bn_drop, layer = above_plate, direction = "right")
    bn_col = segment(
        "bn_%s.col" % x,
        bn_drop,
        boundary("bn_%s.top" % x, layer = column, side = "top"),
        layer = column,
        direction = "up",
    )

    top_u_drop = via(upper.name + ".top.drop", bottom = column, top = above_plate)
    top_u_run = segment(upper.name + ".top.run", top_u_drop, u_top, layer = above_plate, direction = "right")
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

    top_to_bottom(bn_track, bound(upper), name = upper.name + ".bn.held")
    top_to_bottom(bound(lower), lower_side.counterpart(bn_track), name = lower.name + ".bp.held")
    left_to_right(top_mid, bound(upper), bn_col, name = upper.name + ".cols")
    left_to_right(top_mid, bound(lower), lower_side.counterpart(bn_col), name = lower.name + ".cols")
    left_to_right(top_mid, bound(tie), bn_col, name = "tie_%s.cols" % x)
    return lower_side, [
        expose(port("bn_" + x), bn_col),
        expose(port("bp_" + x), lower_side.counterpart(bn_col)),
        expose(port("top_" + x), run(top_mid)),
    ]

def _rows(x, upper, lower):
    """Frame `x`'s rows: `upper` over its tie over `lower`."""
    return [
        capacitor_units("upper_" + x, upper, legs = "up"),
        rail("tie_" + x, net("vss")),
        capacitor_units("lower_" + x, lower, legs = "down"),
    ]

def _frame(x, rows, axis):
    """Frame `x`: `rows`, as `_rows` gives them, mirrored top to bottom about `axis`."""
    return frame(
        "caps_" + x,
        rows,
        images = [(rows[0], rows[2])],
        mirrored_fill = True,
        axis = axis,
    )

def layout():
    """The two frames, the left naming its tie and the right the edge's.

    Returns:
      The authored physical interface.
    """
    a_rows = _rows("a", "C1", "C2")
    left = _frame("a", a_rows, a_rows[1])
    b_rows = _rows("b", "C3", "C4")
    right = _frame("b", b_rows, "edge_axis")
    if pdk() == "gf180mcuD":
        for upper, _, lower in (a_rows, b_rows):
            exclude_fill(
                upper,
                lower,
                why = "the paired rows' units' fill exclusions, merged over both rows (DE.4)",
            )
    place_rows([left, right], align = (a_rows[1], b_rows[1]))
    ports = []
    for x, (upper, tie_row, lower) in (("a", a_rows), ("b", b_rows)):
        alike(
            [(upper, tie_row), (tie_row, lower)],
            why = "the image rows stand at equal distances from the substrate tie",
        )
        _, frame_ports = _route(x, upper, tie_row, lower)
        ports.extend(frame_ports)

    # The ties joined on m1 and the right one run to the right edge.
    segment(
        "vss.link",
        route_point("tie_a.right", source = "tie_a.rail"),
        route_point("tie_b.left", source = "tie_b.rail"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    tie = route_point("tie_b.right", source = "tie_b.rail")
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
    ports.append(expose(port("vss"), vss_rail))
    return interface(exports = ports)
