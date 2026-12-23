# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A correspondence of things that the script made one by one, as Stick's
expansion writes a diagram's symmetry statement of the nodes that its
joins made: each output's reach, its column's via and its end at the top
edge, made by a function for each, paired about the outputs' contacts;
and a via at the ground rail, its own image, which the lowering holds on
the centre."""

def _output(pair, signal):
    """`signal`'s contact on `pair`, reached on m2, and its column to the top.

    Args:
      pair: the pair's row.
      signal: the output's net.

    Returns:
      The contact, the reach's via, the column's via and its end.
    """
    [drain] = contacts(pair, net(signal))
    reach = access(signal + "_reach", drain, layer = "m2", side = "up")
    lift = via(signal + "_lift", bottom = "m2", top = "m3", on = (reach.landing, reach.landing))
    top = boundary(signal + "_top", layer = "m3", side = "top")
    col = segment(signal + "_column", lift, top, layer = "m3", direction = "up")
    return drain, reach.landing, lift, top, expose(port(signal), col)

def layout():
    """The rows, the outputs' columns and the ground's via, and their correspondence."""
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    outn, outn_reach, outn_lift, outn_top, outn_port = _output(pair, "outn")
    outp, outp_reach, outp_lift, outp_top, outp_port = _output(pair, "outp")
    ground = via(
        "ground_via",
        bottom = "m1",
        top = "m2",
        at = route_point("ground_pin", source = "ground.rail"),
    )
    correspondence(
        "outputs",
        [
            (outn_reach, outp_reach),
            (outn_lift, outp_lift),
            (outn_top, outp_top),
            (ground, ground),
        ],
        kind = "mirror_x",
        about = (outn, outp),
    )
    return interface(exports = [outn_port, outp_port])
