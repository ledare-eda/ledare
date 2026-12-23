# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Symmetric pairs of MIM capacitors drawn from one or two mirrored rows of
capacitor units (capacitor pairs step 2), with symmetric wiring (`image` and
`correspondence`) and a substrate tie to vss, holding parasitic symmetry on
both PDKs.

- One row (`pair_single`, `pair_double`): `upper` over `tie`. `bn` (left) and
  `bp` (right) route to opposite sides as exact `mirror_x` images, with
  symmetric `top` and `vss` columns on both sides.
- Two rows (`pair_centroid`): `upper` (`legs = "up"`) and `lower`
  (`legs = "down"`) straddle `tie` at equal distances (`alike`), with four
  symmetric columns (`bn` outer-left and inner-right; `bp` inner-left and
  outer-right) joined by symmetric pairs of top and bottom bridges (`mirror_x`
  for the channels and columns, `mirror_y` for the channel heights, and
  `half_turn` for the bridges). Calls `mirrored_fill()` to mirror the fill
  across its drawn box's middle row as well as across `x = 0` (since this cell
  is centred on `x = 0`, the symmetric band spans the whole box, making the
  fill half-turn symmetric too; on sky130A this cuts `C(bn, vss)`/`C(bp, vss)`
  asymmetry 60x, from `0.0646x` to `0.0011x` limit, with 100 squares against
  116 across the axis alone).
"""

plate = "m4" if pdk() == "gf180mcuD" else "m3"
above_plate = "m5" if pdk() == "gf180mcuD" else "m4"
column = "m3"

def _join_top(row):
    """Join `row`'s top plates across the row on `above_plate`."""
    pads = contacts(row, net("top"))
    for k in range(len(pads) - 1):
        segment(
            "%s.top.%d" % (row.name, k),
            pads[k],
            pads[k + 1],
            layer = above_plate,
            direction = "right",
        )
    return pads

def _column_segments(prefix, stops):
    """Vertical segments on `column` from bottom edge through `stops` to top edge."""
    bot = boundary(prefix + ".bottom", layer = column, side = "bottom")
    top = boundary(prefix + ".top", layer = column, side = "top")
    points = [bot] + stops + [top]
    segs = []
    for k in range(len(points) - 1):
        segs.append(
            segment(
                "%s.%d" % (prefix, k),
                points[k],
                points[k + 1],
                layer = column,
                direction = "up",
            ),
        )
    return segs, bot, top

def _route_single(upper, tie):
    """One mirrored row (`upper`, `legs = "down"`) over `tie`."""
    top_pads = _join_top(upper)
    bn_feet = contacts(upper, net("bn"))
    bp_feet = contacts(upper, net("bp"))

    made = []
    attach = {}
    for k, foot in enumerate(bn_feet):
        attach[foot] = bp_feet[len(bp_feet) - 1 - k]

    # Left-side bn channel below `upper` to its left column.
    landings = []
    for k, foot in enumerate(bn_feet):
        landing = via("upper.bn.via%d" % k, bottom = plate, top = above_plate)
        stub = segment("upper.bn.stub%d" % k, foot, landing, layer = plate, direction = "down")
        made.extend([landing, stub])
        landings.append(landing)
    bn_drop = via("upper.bn.drop", bottom = column, top = above_plate)
    made.append(bn_drop)
    track_points = [bn_drop] + landings
    bn_tracks = []
    for k in range(len(track_points) - 1):
        track = segment(
            "upper.bn.track%d" % k,
            track_points[k],
            track_points[k + 1],
            layer = above_plate,
            direction = "right",
        )
        made.append(track)
        bn_tracks.append(track)
    bn_segs, _, _ = _column_segments("bn.col", [bn_drop])
    made.extend(bn_segs)

    # Left-side top drop and column.
    top_drop = via("upper.top.drop", bottom = column, top = above_plate)
    top_run = segment("upper.top.run", top_drop, top_pads[0], layer = above_plate, direction = "right")
    top_segs, _, _ = _column_segments("top.col", [top_drop])
    made.extend([top_drop, top_run] + top_segs)
    attach[top_pads[0]] = top_pads[-1]

    # Left-side vss rail continuation and column.
    vss_left = route_point("tie.left", source = "tie.rail")
    vss_right = route_point("tie.right", source = "tie.rail")
    vss_drop = via("vss.drop", bottom = "m1", top = column)
    vss_rail = segment("vss.rail", vss_left, vss_drop, layer = "m1", direction = "left", continues = True)
    vss_segs, _, _ = _column_segments("vss.col", [vss_drop])
    made.extend([vss_drop, vss_rail] + vss_segs)
    attach[vss_left] = vss_right

    side = image(
        "right",
        made,
        kind = "mirror_x",
        attach = attach,
        about = (top_pads[0], top_pads[-1]),
    )

    for k, track in enumerate(bn_tracks):
        top_to_bottom(bound(upper), track, bound(tie), name = "upper.bn.held%d" % k)
        top_to_bottom(bound(upper), side.counterpart(track), bound(tie), name = "upper.bp.held%d" % k)

    left_to_right(vss_segs[0], top_segs[0], bn_segs[0], bound(upper), name = "left.upper")
    left_to_right(vss_segs[0], top_segs[0], bn_segs[0], bound(tie), name = "left.tie")
    left_to_right(
        bound(upper),
        side.counterpart(bn_segs[0]),
        side.counterpart(top_segs[0]),
        side.counterpart(vss_segs[0]),
        name = "right.upper",
    )
    left_to_right(
        bound(tie),
        side.counterpart(bn_segs[0]),
        side.counterpart(top_segs[0]),
        side.counterpart(vss_segs[0]),
        name = "right.tie",
    )
    return interface(
        exports = [
            expose(port("bn"), run(bn_segs[-1])),
            expose(port("bp"), run(side.counterpart(bn_segs[-1]))),
            expose(port("top"), sites = {"left": run(top_segs[-1]), "right": run(side.counterpart(top_segs[-1]))}),
            expose(port("vss"), sites = {"left": run(vss_segs[-1]), "right": run(side.counterpart(vss_segs[-1]))}),
        ],
        requires_from_parent = [
            connect(port("top"), any_of = ["left", "right"]),
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )

def _foot_branch(name, foot, drop, direction):
    """Stub from `foot` on `plate` to a via, then left to `drop` on `above_plate`."""
    landing = via(name + ".via", bottom = plate, top = above_plate)
    stub = segment(name + ".stub", foot, landing, layer = plate, direction = direction)
    track = segment(name + ".track", drop, landing, layer = above_plate, direction = "right")
    return landing, stub, track

def _route_centroid(upper, tie, lower):
    """Two cross-coupled mirrored rows (`upper` legs up, `tie`, `lower` legs down)."""
    alike(
        [(upper, tie), (tie, lower)],
        why = "the mirrored rows stand at equal distances from the substrate tie",
    )

    upper_top = _join_top(upper)
    lower_top = _join_top(lower)
    u_bn = contacts(upper, net("bn"))
    u_bp = contacts(upper, net("bp"))
    l_bn = contacts(lower, net("bn"))
    l_bp = contacts(lower, net("bp"))

    # Left half of each row:
    # - upper (`C1 C2 | C1 C2`): outer left is u_bn[0] (mirror: u_bp[-1]),
    #   inner left is u_bp[0] (mirror: u_bn[-1]).
    # - lower (`C2 C1 | C2 C1`): outer left is l_bp[0] (mirror: l_bn[-1]),
    #   inner left is l_bn[0] (mirror: l_bp[-1]).
    bn_u_drop = via("upper.bn.drop", bottom = column, top = above_plate)
    bp_u_drop = via("upper.bp.drop", bottom = column, top = above_plate)
    bp_l_drop = via("lower.bp.drop", bottom = column, top = above_plate)
    bn_l_drop = via("lower.bn.drop", bottom = column, top = above_plate)

    u_outer_via, u_outer_stub, u_outer_track = _foot_branch("upper.outer", u_bn[0], bn_u_drop, "up")
    u_inner_via, u_inner_stub, u_inner_track = _foot_branch("upper.inner", u_bp[0], bp_u_drop, "up")
    l_outer_via, l_outer_stub, l_outer_track = _foot_branch("lower.outer", l_bp[0], bp_l_drop, "down")
    l_inner_via, l_inner_stub, l_inner_track = _foot_branch("lower.inner", l_bn[0], bn_l_drop, "down")

    # Middle vertical trunks connecting lower and upper channel drops.
    bn_left_mid = segment("bn.left.mid", bn_l_drop, bn_u_drop, layer = column, direction = "up")
    bp_left_mid = segment("bp.left.mid", bp_l_drop, bp_u_drop, layer = column, direction = "up")

    # Left-side top drops, runs, and column.
    top_u_drop = via("upper.top.drop", bottom = column, top = above_plate)
    top_l_drop = via("lower.top.drop", bottom = column, top = above_plate)
    top_u_run = segment("upper.top.run", top_u_drop, upper_top[0], layer = above_plate, direction = "right")
    top_l_run = segment("lower.top.run", top_l_drop, lower_top[0], layer = above_plate, direction = "right")
    top_segs, _, _ = _column_segments("top.col", [top_l_drop, top_u_drop])

    # Left-side vss rail continuation and column.
    vss_left = route_point("tie.left", source = "tie.rail")
    vss_right = route_point("tie.right", source = "tie.rail")
    vss_drop = via("vss.drop", bottom = "m1", top = column)
    vss_rail = segment("vss.rail", vss_left, vss_drop, layer = "m1", direction = "left", continues = True)
    vss_segs, _, _ = _column_segments("vss.col", [vss_drop])

    made = [
        bn_u_drop,
        bp_u_drop,
        bp_l_drop,
        bn_l_drop,
        u_outer_via,
        u_outer_stub,
        u_outer_track,
        u_inner_via,
        u_inner_stub,
        u_inner_track,
        l_outer_via,
        l_outer_stub,
        l_outer_track,
        l_inner_via,
        l_inner_stub,
        l_inner_track,
        bn_left_mid,
        bp_left_mid,
        top_u_drop,
        top_l_drop,
        top_u_run,
        top_l_run,
        vss_drop,
        vss_rail,
    ] + top_segs + vss_segs

    attach = {
        u_bn[0]: u_bp[-1],
        u_bp[0]: u_bn[-1],
        l_bp[0]: l_bn[-1],
        l_bn[0]: l_bp[-1],
        upper_top[0]: upper_top[-1],
        lower_top[0]: lower_top[-1],
        vss_left: vss_right,
    }

    side = image(
        "right",
        made,
        kind = "mirror_x",
        attach = attach,
        about = (upper_top[0], upper_top[-1]),
    )

    # Right-side counterparts of the four channel drops and two trunks:
    # outer-right is bp_right (image of bn_left), inner-right is bn_right (image of bp_left).
    bp_u_drop_r = side.counterpart(bn_u_drop)
    bn_u_drop_r = side.counterpart(bp_u_drop)
    bn_l_drop_r = side.counterpart(bp_l_drop)
    bp_l_drop_r = side.counterpart(bn_l_drop)
    bp_right_mid = side.counterpart(bn_left_mid)
    bn_right_mid = side.counterpart(bp_left_mid)

    # Top and bottom bridge pairs joining left and right columns of bn and bp.
    # Above upper: bn inner bridge, bp outer bridge.
    # Below lower: bp inner bridge, bn outer bridge (half-turn images of top bridges).
    bn_top_br_l = via("bn.top_bridge.left", bottom = column, top = above_plate)
    bn_top_br_r = via("bn.top_bridge.right", bottom = column, top = above_plate)
    bn_top_br = segment("bn.top_bridge", bn_top_br_l, bn_top_br_r, layer = above_plate, direction = "right")

    bp_top_br_l = via("bp.top_bridge.left", bottom = column, top = above_plate)
    bp_top_br_r = via("bp.top_bridge.right", bottom = column, top = above_plate)
    bp_top_br = segment("bp.top_bridge", bp_top_br_l, bp_top_br_r, layer = above_plate, direction = "right")

    bp_bot_br_l = via("bp.bot_bridge.left", bottom = column, top = above_plate)
    bp_bot_br_r = via("bp.bot_bridge.right", bottom = column, top = above_plate)
    bp_bot_br = segment("bp.bot_bridge", bp_bot_br_l, bp_bot_br_r, layer = above_plate, direction = "right")

    bn_bot_br_l = via("bn.bot_bridge.left", bottom = column, top = above_plate)
    bn_bot_br_r = via("bn.bot_bridge.right", bottom = column, top = above_plate)
    bn_bot_br = segment("bn.bot_bridge", bn_bot_br_l, bn_bot_br_r, layer = above_plate, direction = "right")

    # Outer columns extend to bottom and top cell edges (exported pins).
    bn_bot_edge = boundary("bn.col.bottom", layer = column, side = "bottom")
    bn_top_edge = boundary("bn.col.top", layer = column, side = "top")
    bp_bot_edge = boundary("bp.col.bottom", layer = column, side = "bottom")
    bp_top_edge = boundary("bp.col.top", layer = column, side = "top")

    segment("bn.left.bot0", bn_bot_edge, bn_bot_br_l, layer = column, direction = "up")
    bn_left_bot1 = segment("bn.left.bot1", bn_bot_br_l, bn_l_drop, layer = column, direction = "up")
    bn_left_top0 = segment("bn.left.top0", bn_u_drop, bn_top_br_l, layer = column, direction = "up")
    segment("bn.left.top1", bn_top_br_l, bn_top_edge, layer = column, direction = "up")

    segment("bp.right.bot0", bp_bot_edge, bp_bot_br_r, layer = column, direction = "up")
    bp_right_bot1 = segment("bp.right.bot1", bp_bot_br_r, bp_l_drop_r, layer = column, direction = "up")
    bp_right_top0 = segment("bp.right.top0", bp_u_drop_r, bp_top_br_r, layer = column, direction = "up")
    segment("bp.right.top1", bp_top_br_r, bp_top_edge, layer = column, direction = "up")

    # Inner columns extend to their bridges.
    bp_left_bot = segment("bp.left.bot", bp_bot_br_l, bp_l_drop, layer = column, direction = "up")
    bp_left_top = segment("bp.left.top", bp_u_drop, bp_top_br_l, layer = column, direction = "up")
    bn_right_bot = segment("bn.right.bot", bn_bot_br_r, bn_l_drop_r, layer = column, direction = "up")
    bn_right_top = segment("bn.right.top", bn_u_drop_r, bn_top_br_r, layer = column, direction = "up")

    # Lock upper and lower channel heights as mirror_y images, and the top and
    # bottom bridge pairs (and pin boundaries) as half-turn images.
    correspondence(
        "channels_y",
        [
            (u_outer_via, l_outer_via),
            (u_inner_via, l_inner_via),
        ],
        kind = "mirror_y",
        about = (upper_top[0], lower_top[0]),
    )
    correspondence(
        "bridges_turn",
        [
            (bn_top_br_l, bp_bot_br_r),
            (bn_top_br_r, bp_bot_br_l),
            (bp_top_br_l, bn_bot_br_r),
            (bp_top_br_r, bn_bot_br_l),
            (bn_top_edge, bp_bot_edge),
            (bn_bot_edge, bp_top_edge),
        ],
        kind = "half_turn",
        about = (upper_top[0], lower_top[-1]),
    )

    # Every foot-stub track held directly beyond its row's bound, plus channel order.
    for tag, track in (
        ("u.ol", u_outer_track),
        ("u.il", u_inner_track),
        ("u.or", side.counterpart(u_outer_track)),
        ("u.ir", side.counterpart(u_inner_track)),
    ):
        top_to_bottom(track, bound(upper), name = tag + ".held")
    for tag, track in (
        ("l.ol", l_outer_track),
        ("l.il", l_inner_track),
        ("l.or", side.counterpart(l_outer_track)),
        ("l.ir", side.counterpart(l_inner_track)),
    ):
        top_to_bottom(bound(lower), track, name = tag + ".held")

    top_to_bottom(
        bp_top_br,
        bn_top_br,
        u_inner_track,
        u_outer_track,
        bound(upper),
        name = "upper.left.channel",
    )
    top_to_bottom(
        bp_top_br,
        bn_top_br,
        side.counterpart(u_inner_track),
        side.counterpart(u_outer_track),
        bound(upper),
        name = "upper.right.channel",
    )
    top_to_bottom(
        bound(lower),
        l_outer_track,
        l_inner_track,
        bp_bot_br,
        bn_bot_br,
        name = "lower.left.channel",
    )
    top_to_bottom(
        bound(lower),
        side.counterpart(l_outer_track),
        side.counterpart(l_inner_track),
        bp_bot_br,
        bn_bot_br,
        name = "lower.right.channel",
    )

    # Horizontal column ordering on both sides of the rows.
    for row in (upper, tie, lower):
        left_to_right(
            vss_segs[0],
            top_segs[0],
            bn_left_mid,
            bp_left_mid,
            bound(row),
            name = "left." + row.name,
        )
        left_to_right(
            bound(row),
            bn_right_mid,
            bp_right_mid,
            side.counterpart(top_segs[0]),
            side.counterpart(vss_segs[0]),
            name = "right." + row.name,
        )
    left_to_right(bn_left_top0, bp_left_top, name = "left.top.cols")
    left_to_right(bn_left_bot1, bp_left_bot, name = "left.bot.cols")
    left_to_right(bn_right_top, bp_right_top0, name = "right.top.cols")
    left_to_right(bn_right_bot, bp_right_bot1, name = "right.bot.cols")
    return interface(
        exports = [
            expose(port("bn"), run(bn_left_mid)),
            expose(port("bp"), run(bp_right_mid)),
            expose(port("top"), sites = {"left": run(top_segs[-1]), "right": run(side.counterpart(top_segs[-1]))}),
            expose(port("vss"), sites = {"left": run(vss_segs[-1]), "right": run(side.counterpart(vss_segs[-1]))}),
        ],
        requires_from_parent = [
            connect(port("top"), any_of = ["left", "right"]),
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )

def layout():
    """One or two mirrored rows of capacitor units, their tie, and symmetric routes.

    Returns:
      The authored physical interface.
    """
    upper_legs = p().upper_legs or "down"
    lower_legs = p().lower_legs or "down"
    upper = capacitor_units("upper", p().upper, legs = upper_legs)
    has_lower = bool(p().lower)
    if has_lower:
        lower = capacitor_units("lower", p().lower, legs = lower_legs)
        exclude_fill(
            upper,
            lower,
            why = "the paired rows' units' fill exclusions, merged over both rows (DE.4)",
        )
        rows = [upper, rail("tie", net("vss")), lower]
    else:
        exclude_fill(
            upper,
            why = "the mirrored row's units' fill exclusions, merged across the row (DE.4)",
        )
        rows = [upper, rail("tie", net("vss"))]

    place_rows(rows)

    if has_lower:
        # Ask for fill mirrored across the drawn box's middle row as well as
        # across x = 0 (since -x0 == x1 here, the symmetric band covers the
        # whole box, making the fill half-turn symmetric too; on sky130A this
        # cuts C(bn, vss)/C(bp, vss) asymmetry 60x, from 0.0646x to 0.0011x
        # limit, with 100 squares against 116 across the axis alone).
        mirrored_fill()
        return _route_centroid(*rows)
    else:
        return _route_single(*rows)
