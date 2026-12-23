# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`turned_rc`'s procedural layout: the capacitor's row turned `c_turn`, its
bottom plate's cuts, on the left of its top plates as drawn, below them
turned 90 and above them turned 270, above the resistors' mirrored pair, R1
turned 90, its end on in at the row's left, and R2 turned 270, its end on out
at the row's right, their ends on mid facing each other at the axis, joined
on m1. in's pin is an m3 strap left of the rows; out's an m3 strap right of
them, which R2's end and the capacitor's terminal a reach; vss's a strap on
the capacitor's top metal right of that, which its terminal b and the
resistors' tap's rail reach."""

top = "m5" if pdk() == "gf180mcuD" else "m4"

def _strap(signal, layer, stops):
    """`signal`'s pin, a strap on `layer` from the cell's bottom edge to its top.

    It passes through `stops`, from the bottom up; gives its top piece.
    """
    points = [boundary(signal + "_pin.bottom", layer = layer, side = "bottom")] + stops
    points.append(boundary(signal + "_pin.top", layer = layer, side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s_pin.%d" % (signal, k),
            points[k],
            points[k + 1],
            layer = layer,
            direction = "up",
        )
    return piece

def layout():
    """The turned rows, and each pin's strap with the routes that reach it.

    Returns:
      The authored physical interface.
    """
    cap = capacitors("cap", "C1", contacts = "left", turned = {part("C1"): p().c_turn})
    loads = resistors("loads", "R1 | R2", tap = "down", turned = {part("R1"): 90, part("R2"): 270})
    place_rows([
        cap,
        loads,
    ])

    [r1_in] = contacts(loads, net("in"))
    [r2_out] = contacts(loads, net("out"))
    r1_mid, r2_mid = contacts(loads, net("mid"))
    [c1_out] = contacts(cap, net("out"))
    [c1_vss] = contacts(cap, net("vss"))
    rail_vss = route_point("body", source = "loads.rail")

    # in: R1's end on in, up to m3, then left to its strap.
    in_landing = via("in_pin.landing", bottom = "m1", top = "m3", at = r1_in)
    in_joint = junction("in_pin.joint", layer = "m3")
    segment("in_pin.run", in_joint, in_landing, layer = "m3", direction = "right")
    in_pin = _strap("in", "m3", [in_joint])

    # mid: R1's and R2's ends on mid, joined across the axis.
    segment("mid", r1_mid, r2_mid, layer = "m1", direction = "right")

    # out: R2's end on out, up to m3, and the capacitor's terminal a, down from
    # its top metal to m3, each right to its strap.
    out_landing = via("out_pin.landing", bottom = "m1", top = "m3", at = r2_out)
    out_joint = junction("out_pin.joint", layer = "m3")
    segment("out_pin.run", out_landing, out_joint, layer = "m3", direction = "right")
    out_drop = via("out_pin.drop", bottom = "m3", top = top)
    segment("out_pin.cap", c1_out, out_drop, layer = top, direction = "right")
    out_pin = _strap("out", "m3", [out_joint, out_drop])

    # vss: the resistors' tap's rail, up from m1 to the top metal, and the
    # capacitor's terminal b, each right to its strap on the top metal.
    vss_rise = via("vss_pin.rise", bottom = "m1", top = top)
    segment("vss_pin.rail", rail_vss, vss_rise, layer = "m1", direction = "right")
    vss_joint = junction("vss_pin.joint", layer = top)
    segment("vss_pin.cap", c1_vss, vss_joint, layer = top, direction = "right")
    vss_pin = _strap("vss", top, [vss_rise, vss_joint])

    # The straps beside the rows: in's left of them, out's right of them, vss's
    # right of out's.
    left_to_right(in_pin, bound(loads), name = "in_pin.side")
    left_to_right(bound(loads), out_pin, name = "out_pin.side")
    left_to_right(bound(cap), out_pin, name = "out_pin.cap_side")
    left_to_right(out_pin, vss_pin, name = "pins")

    return interface(
        exports = [
            expose(port("in"), run(in_pin)),
            expose(port("out"), run(out_pin)),
            expose(port("vss"), run(vss_pin)),
        ],
    )
