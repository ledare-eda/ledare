# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The procedural layout of a block that places the block drawn from its script twice, one above the other.

X1 stands above X2, flipped top to bottom, the two rows abutting: its gates'
pins and its ground's, which reach its bottom edge flipped, meet X2's, which
reach its top edge, each at its own place across, as each child stands on
the frame's axis. The drains' pins of `q` join on m4: X2's, at the bottom
edge, collected on a track within them, and X1's, at the top edge, each
accessed down within it and dropped to X2's below it. Every pin of the
cells' is passed through as the block's, except for `q`, whose pins are
exported only from `upper` at the top edge (X1's).
"""

def layout():
    """The two rows of cells, meeting, the drains joined, and the pins forwarded.

    Returns:
      The authored physical interface.
    """
    upper = cell("upper", part("X1"), mirrored = True, turned = 180)
    lower = cell("lower", part("X2"))
    for signal in ["g1", "g2", "vss"]:
        meet(contact_set(upper, net(signal)), contact_set(lower, net(signal)))
    placed = place_rows([upper, lower], gaps = [exact_gap(upper, lower, 0)])

    # X2's drains collected on m4 within its pins; each of X1's accessed down
    # on m4 within its pin and dropped to the via of X2's below it.
    below = contacts(lower, net("q"))
    track = collect("q_track", below, layer = "m4", side = "up")
    above_pins = contacts(upper, net("q"))
    for i, contact in enumerate(above_pins):
        reach = access("q_reach%d" % i, contact, layer = "m4", side = "down")
        segment("q_drop%d" % i, reach.landing, track.taps[i], layer = "m4", direction = "down")

    # Every pin of the cells', forwarded; of `q`, only `upper`'s pins,
    # which reach the top edge.
    x1 = placed.cell(part("X1"))
    outn_site = x1.port("outn").sites[0]
    outp_site = x1.port("outp").sites[0]
    q_left_key = outn_site.site_key or "p0"
    q_right_key = outp_site.site_key or "p1"
    if q_right_key == q_left_key:
        q_right_key = q_right_key + "_0"

    ports = []
    reqs = []
    for signal in ["g1", "g2", "q", "vss"]:
        if signal == "q":
            ports.append(expose(port("q"), sites = {q_left_key: outn_site, q_right_key: outp_site}))
            reqs.append(connect(port("q"), any_of = [q_left_key, q_right_key]))
            continue
        pins = []
        for row in [upper, lower]:
            pins.extend(contacts(row, net(signal)))
        if len(pins) == 1:
            ports.append(expose(port(signal), pins[0]))
        else:
            keys = ["p%d" % i for i in range(len(pins))]
            ports.append(expose(port(signal), sites = {keys[i]: pins[i] for i in range(len(pins))}))
            reqs.append(connect(port(signal), any_of = keys))
    return interface(exports = ports, requires_from_parent = reqs)
