# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's gates_facing.stk, as a script states it.

The upper row's gate strap and the lower row's, which face each other on
one track, escape to one via, the upper one's, which both accesses land on
(`landing`); the track's wire runs from it to the column's via, and the
column up to the top edge, the bias's pin, held within the upper row by
its points, and the track ordered between the rows. Each thing is named
as the diagram's expansion names it, `~` standing for its `/`, which a
script's names don't hold, and made in the order in which the expansion
writes it; the orders and the within are labelled by its statements'
text.
"""

# The track's wire and each strap's access, as Stick's expansion names them.
_WIRE = "t_bias.bias~upper.bias.gate.0"

def layout():
    """The rows, the facing straps on one via, the wire and the column."""
    place_rows([row("upper", "MA", sd = "up"), row("lower", "M0", sd = "down"), rail("ground", "vss")])
    top = boundary("bias_col.top", layer = "m3", side = "top")
    [upper] = gate("upper", "bias")
    shared = via(_WIRE + ".via", bottom = "m1", top = "m2")
    [lower] = gate("lower", "bias")
    station = via("bias_col@t_bias", bottom = "m2", top = "m3")
    column = segment("bias_col~t_bias-top", station, top, layer = "m3", direction = "up")
    access(_WIRE, upper, side = "down", landing = shared)
    access("t_bias.bias~lower.bias.gate.0", lower, side = "up", landing = shared)
    wire = segment(_WIRE + "-bias_col", shared, station, layer = "m2", direction = "right")
    export("bias", column)
    above(
        bound("upper"),
        wire,
        own = True,
        name = "above(upper, t_bias)~row.upper~" + _WIRE + "-bias_col",
        label = "above(upper, t_bias)",
    )
    above(
        wire,
        bound("lower"),
        own = True,
        name = "above(t_bias, lower)~" + _WIRE + "-bias_col~row.lower",
        label = "above(t_bias, lower)",
    )
    within(
        column,
        bound("upper"),
        points = True,
        name = "left_end(upper), bias_col, right_end(upper)~bias_col~t_bias-top",
        label = "left_end(upper), bias_col, right_end(upper)",
    )
