# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's gates_facing_mirrored.stk, as a script states it.

Under the diagram's `mirror_x`, the two mirrored rows' one gate strap each,
across the axis, share a via, which the column lands on, on the track of
that via alone (`via(..., on = ...)`); the correspondence pairs the
column's via and the shared via each with itself, which the lowering holds
on the axis, about the upper strap twice, as the expansion writes it. Each
thing is named as the diagram's expansion names it, `~` standing for its
`/`, the correspondence by the statement's text, and made in the order in
which the expansion writes it.
"""

# The shared via's access, as Stick's expansion names it.
_UPPER = "t_bias.bias~upper.bias.gate.0"

def layout():
    """The rows, the facing straps on one via, the column and the correspondence.

    Returns:
      The checked physical interface.
    """
    upper_row = row("upper", "MA | MB", sd = "up")
    lower_row = row("lower", "MC | MD", sd = "down")
    place_rows([
        upper_row,
        lower_row,
        rail("ground", net("vss")),
    ])
    top = boundary("bias_col.top", layer = "m3", side = "top")
    [upper] = gate(upper_row, net("bias"))
    shared = via(_UPPER + ".via", bottom = "m1", top = "m2")
    [lower] = gate(lower_row, net("bias"))
    station = via("bias_col@t_bias", bottom = "m2", top = "m3", on = (shared, shared))
    column = segment("bias_col~t_bias-top", station, top, layer = "m3", direction = "up")
    access(_UPPER, upper, side = "down", landing = shared)
    access("t_bias.bias~lower.bias.gate.0", lower, side = "up", landing = shared)
    top_to_bottom(
        bound(upper_row),
        shared,
        own = True,
        name = "top_to_bottom(upper, t_bias)~row.upper~" + _UPPER + ".via",
        label = "top_to_bottom(upper, t_bias)",
    )
    top_to_bottom(
        shared,
        bound(lower_row),
        own = True,
        name = "top_to_bottom(t_bias, lower)~" + _UPPER + ".via~row.lower",
        label = "top_to_bottom(t_bias, lower)",
    )
    correspondence(
        "mirror_x(nets = {net(\"outp\"): net(\"outn\")}, columns = {bias_col: bias_col})",
        [(station, station), (shared, shared)],
        kind = "mirror_x",
        about = (upper, upper),
    )
    within(
        column,
        bound(upper_row),
        points = True,
        name = "left_end(upper), bias_col, right_end(upper)~bias_col~t_bias-top",
        label = "left_end(upper), bias_col, right_end(upper)",
    )
    return interface(exports = [expose(port("bias"), column)])
