# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The procedural layout of a block of two rows of cells of unlike widths, the narrow one lined up under the wide one's right end.

//ledare/tests/stick_block_test's lined_up.stk, as a script states it,
drawing the same cell: X1 and X2 side by side, flipped top to bottom, and
X3 below them, which `line_up` moves across so that its pin of mid stands
under X2's. g's pins join on m4 above the upper row and run to the right
edge, its pin; d's and mid's join on m4 below the upper row and above and
below the lower row, each to a column on m3, d's left of the rows and its
pin, mid's right of them; s's rail pins are continued on m2 to a column on
m3 right of the rows, its pin, and a track of s on m2 between the rows runs
from that column to the left edge, a pin there, for which the lowering
widens the gap between the rows on gf180mcuD and places them again. Each
thing is named as the diagram's expansion names it, `~` standing for its
`/`, and made in the order in which the expansion writes it, but for the
cells' rail pins, which enter the graph with what first meets them; so are
the orders that the diagram's columns and tracks state.
"""

def _order(word, label, first, second, layers = None):
    """An order of the diagram's, of its own shapes alone, named as the expansion names it.

    `first` and `second` are each a pair of a thing's name, as the order's
    name writes it, and the thing.
    """
    ordering = left_to_right if word == "left_to_right" else top_to_bottom
    ordering(
        first[1],
        second[1],
        layers = layers or [],
        own = True,
        name = "~".join([label, first[0], second[0]]),
        label = label,
    )

def layout():
    """The rows of cells, their line-up, the routing and its orders.

    Returns:
      The authored physical interface.
    """
    upper = cells("upper", "X1 X2", mirrored = [part("X1"), part("X2")], turned = [part("X1"), part("X2")])
    lower = cell("lower", part("X3"))
    line_up(contact_set(upper, net("mid")), contact_set(lower, net("mid")))
    place_rows([upper, lower])

    # The nodes, track by track from the top down, each wire's joins left
    # to right.
    [x1_g, x2_g] = contacts(upper, net("g"))
    g1 = land("t_ug.g~upper.X1.g.via", x1_g, top = "m4")
    g2 = land("t_ug.g~upper.X2.g.via", x2_g, top = "m4")
    g_edge = boundary("t_ug.g.right", layer = "m4", side = "right")
    [x1_d] = contacts(upper, net("d"))
    d1 = land("t_ub.d~upper.X1.d.via", x1_d, top = "m4")
    d_ub = via("d_col@t_ub", bottom = "m3", top = "m4")
    [x2_d] = contacts(upper, net("mid"))
    mid2 = land("t_ub.mid~upper.X2.d.via", x2_d, top = "m4")
    mid_ub = via("mid_col@t_ub", bottom = "m3", top = "m4")
    s_us = via("s_col@t_us", bottom = "m2", top = "m3")
    x1_s_right = route_point("t_us.s~upper.X1.s.right_end", source = "upper.X1.s", continues = True)
    x2_s_left = route_point("t_us.s~upper.X2.s.left_end", source = "upper.X2.s", continues = True)
    x2_s_right = route_point("t_us.s~upper.X2.s.right_end", source = "upper.X2.s", continues = True)
    s_s = via("s_col@t_s", bottom = "m2", top = "m3")
    s_edge = boundary("t_s.s.left", layer = "m2", side = "left")
    s_ls = via("s_col@t_ls", bottom = "m2", top = "m3")
    x3_s_right = route_point("t_ls.s~lower.X3.s.right_end", source = "lower.X3.s", continues = True)
    [x3_d] = contacts(lower, net("mid"))
    mid3 = land("t_lm.mid~lower.X3.d.via", x3_d, top = "m4")
    mid_lm = via("mid_col@t_lm", bottom = "m3", top = "m4")
    [x3_g] = contacts(lower, net("d"))
    d3 = land("t_lg.d~lower.X3.g.via", x3_g, top = "m4")
    d_lg = via("d_col@t_lg", bottom = "m3", top = "m4")

    # The columns' pieces, then the tracks'.
    d_col = segment("d_col~t_lg-t_ub", d_lg, d_ub, layer = "m3", direction = "up")
    s_col = segment("s_col~t_s-t_us", s_s, s_us, layer = "m3", direction = "up")
    segment("s_col~t_ls-t_s", s_ls, s_s, layer = "m3", direction = "up")
    mid_col = segment("mid_col~t_lm-t_ub", mid_lm, mid_ub, layer = "m3", direction = "up")
    t_ug = segment("t_ug.g~upper.X1.g-upper.X2.g", g1, g2, layer = "m4", direction = "right")
    g_pin = segment("t_ug.g~upper.X2.g-right", g2, g_edge, layer = "m4", direction = "right")
    t_ub_d = segment("t_ub.d~d_col-upper.X1.d", d_ub, d1, layer = "m4", direction = "right")
    t_ub_mid = segment(
        "t_ub.mid~upper.X2.d-mid_col",
        mid2,
        mid_ub,
        layer = "m4",
        direction = "right",
    )
    t_us_x1 = segment(
        "t_us.s~upper.X1.s.right_end-upper.X2.s.left_end",
        x1_s_right,
        x2_s_left,
        layer = "m2",
        direction = "right",
    )
    t_us_x2 = segment(
        "t_us.s~upper.X2.s.right_end-s_col",
        x2_s_right,
        s_us,
        layer = "m2",
        direction = "right",
    )
    t_s = segment("t_s.s~left-s_col", s_edge, s_s, layer = "m2", direction = "right")
    t_ls = segment(
        "t_ls.s~lower.X3.s.right_end-s_col",
        x3_s_right,
        s_ls,
        layer = "m2",
        direction = "right",
    )
    t_lm = segment("t_lm.mid~lower.X3.d-mid_col", mid3, mid_lm, layer = "m4", direction = "right")
    t_lg = segment("t_lg.d~d_col-lower.X3.g", d_lg, d3, layer = "m4", direction = "right")

    # The orders that the diagram's columns and tracks state, each of its
    # own shapes alone: the columns left to right, the tracks from the top
    # down, and each against the rows beyond it.
    d = ("d_col~t_lg-t_ub", d_col)
    s = ("s_col~t_s-t_us", s_col)
    mid = ("mid_col~t_lm-t_ub", mid_col)
    ug = ("t_ug.g~upper.X1.g-upper.X2.g", t_ug)
    ub_d = ("t_ub.d~d_col-upper.X1.d", t_ub_d)
    ub_mid = ("t_ub.mid~upper.X2.d-mid_col", t_ub_mid)
    us_x1 = ("t_us.s~upper.X1.s.right_end-upper.X2.s.left_end", t_us_x1)
    us_x2 = ("t_us.s~upper.X2.s.right_end-s_col", t_us_x2)
    s_mid = ("t_s.s~left-s_col", t_s)
    ls = ("t_ls.s~lower.X3.s.right_end-s_col", t_ls)
    lm = ("t_lm.mid~lower.X3.d-mid_col", t_lm)
    lg = ("t_lg.d~d_col-lower.X3.g", t_lg)
    upper_bound = ("row.upper", bound(upper))
    lower_bound = ("row.lower", bound(lower))
    _order("left_to_right", "left_to_right(d_col, s_col)", d, s, ["m3"])
    _order("left_to_right", "left_to_right(d_col, mid_col)", d, mid, ["m3"])
    _order("left_to_right", "left_to_right(d_col, mid_col)", ("d_col@t_ub", d_ub), ("mid_col@t_ub", mid_ub), ["m4"])
    _order("left_to_right", "left_to_right(s_col, mid_col)", s, mid, ["m3"])
    _order("top_to_bottom", "top_to_bottom(t_ug, t_ub)", ug, ub_d, ["m4"])
    _order("top_to_bottom", "top_to_bottom(t_ug, t_ub)", ug, ub_mid, ["m4"])
    _order("top_to_bottom", "top_to_bottom(t_ug, t_lm)", ug, lm, ["m4"])
    _order("top_to_bottom", "top_to_bottom(t_ug, t_lg)", ug, lg, ["m4"])
    _order("top_to_bottom", "top_to_bottom(t_ub, t_lm)", ub_d, lm, ["m4"])
    _order("top_to_bottom", "top_to_bottom(t_ub, t_lm)", ub_mid, lm, ["m4"])
    _order("top_to_bottom", "top_to_bottom(t_ub, t_lg)", ub_d, lg, ["m4"])
    _order("top_to_bottom", "top_to_bottom(t_ub, t_lg)", ub_mid, lg, ["m4"])
    _order("top_to_bottom", "top_to_bottom(t_us, t_s)", us_x1, s_mid, ["m2"])
    _order("top_to_bottom", "top_to_bottom(t_us, t_s)", us_x2, s_mid, ["m2"])
    _order("top_to_bottom", "top_to_bottom(t_us, t_ls)", us_x1, ls, ["m2"])
    _order("top_to_bottom", "top_to_bottom(t_us, t_ls)", us_x2, ls, ["m2"])
    _order("top_to_bottom", "top_to_bottom(t_s, t_ls)", s_mid, ls, ["m2"])
    _order("top_to_bottom", "top_to_bottom(t_lm, t_lg)", lm, lg, ["m4"])
    _order("left_to_right", "left_to_right(d_col, lower)", d, lower_bound)
    _order("top_to_bottom", "top_to_bottom(t_ug, lower)", ug, lower_bound)
    _order("top_to_bottom", "top_to_bottom(t_ub, lower)", ub_d, lower_bound)
    _order("top_to_bottom", "top_to_bottom(t_ub, lower)", ub_mid, lower_bound)
    _order("top_to_bottom", "top_to_bottom(t_us, lower)", us_x1, lower_bound)
    _order("top_to_bottom", "top_to_bottom(t_us, lower)", us_x2, lower_bound)
    _order("top_to_bottom", "top_to_bottom(upper, t_s)", upper_bound, s_mid)
    _order("top_to_bottom", "top_to_bottom(t_s, lower)", s_mid, lower_bound)
    _order("top_to_bottom", "top_to_bottom(upper, t_ls)", upper_bound, ls)
    _order("top_to_bottom", "top_to_bottom(upper, t_lm)", upper_bound, lm)
    _order("top_to_bottom", "top_to_bottom(upper, t_lg)", upper_bound, lg)
    return interface(
        exports = [
            expose(port("d"), run(d_col)),
            expose(port("g"), g_pin),
            expose(port("s"), pins = {"col": run(s_col), "left": t_s}),
        ],
        requires_from_parent = [
            connect(port("s"), any_of = ["col", "left"]),
        ],
    )
