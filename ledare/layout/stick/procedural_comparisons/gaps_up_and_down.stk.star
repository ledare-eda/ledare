# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`max_centre_distance` of two columns across x and of two joins up and down, as a
diagram states them: the columns, and the vias where the columns join
their wires, two wires of one track, which each take their own height,
held along y; with `no_end_pads` at the vias, and each column held within
the rows whose heights it reaches, as the diagram writes it between their
ends. The comparison holds the distances, the withins and the statement to
the diagram's, each name of the script's taken as the diagram's name of
the same thing."""

def _output(net, bend = None):
    """`net`'s contact on the pair, its wire on m2 and its column.

    The wire reaches its column through `bend`, a junction, where it is
    given, and the column goes up to the top.

    Args:
      net: the output's net.
      bend: the junction's name, or None.

    Returns:
      The junction, or None, the via where the column joins the wire, and
      the column.
    """
    [contact] = contacts("pair", net)
    reach = access(net + "_reach", contact, layer = "m2", side = "up")
    joint = via(net + "_end", bottom = "m2", top = "m3")
    turn = None
    start = reach.landing
    if bend:
        turn = junction(bend, layer = "m2")
        segment(net + "_in", start, turn, layer = "m2", direction = "right")
        start = turn
    segment(net + "_wire", start, joint, layer = "m2", direction = "right")
    top = boundary(net + "_top", layer = "m3", side = "top")
    column = segment(net + "_column", joint, top, layer = "m3", direction = "up")

    # Within each row whose height it reaches, as the diagram writes it
    # between the rows' ends.
    for row in ["top", "loads"]:
        within(column, bound(row), points = True)
    return turn, joint, column

def layout():
    """The rows, the outputs' wires and columns, and the statements."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])
    _, outn_end, outn_column = _output("outn")
    _, outp_end, outp_column = _output("outp", bend = "bend")
    max_centre_distance(outn_column, outp_column, 2400)
    max_centre_distance(outn_end, outp_end, 300, along = "y")
    no_end_pads(
        layers = ["m2"],
        at = [outp_end, outn_end],
        why = "the outputs' wires end at their columns",
    )
