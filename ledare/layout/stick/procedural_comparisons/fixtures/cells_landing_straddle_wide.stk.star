# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's cells_landing_straddle_wide.stk, as a script states it.

A wire of vss on m2 that continues X4's rail pin rightward from its right
end, through a via on X1's pin, over X6's pin, to a via on X2's pin; and a
column landed on the wire between the two vias (`via(..., on = ...)`),
down to the bottom edge, held within the stages' row by its points, the
wire 400 nm wide. Each thing is named as the diagram's expansion names
it, `~` standing for its `/`, and made in the order in which the
expansion writes it, but for the cells' pins, which enter the graph with
what first meets them.
"""

def layout():
    """The rows of cells, the wire, the column's landing and the width."""
    stages = cells("stages", "X1 X6 X2")
    place_rows([cells("top", "X4 X5"), stages])
    bottom = boundary("lift.bottom", layer = "m3", side = "bottom")
    [x1, x6, x2] = contacts(stages, net("vss"))
    x1_via = land("t_vss.vss~stages.X1.vss.via", x1, top = "m2")
    x2_via = land("t_vss.vss~stages.X2.vss.via", x2, top = "m2")
    lift = via("lift@t_vss", bottom = "m2", top = "m3", on = (x1_via, x2_via))
    end = route_point("t_vss.vss~top.X4.vss.right_end", source = "top.X4.vss")
    column = segment("lift~bottom-t_vss", bottom, lift, layer = "m3", direction = "up")
    segment(
        "t_vss.vss~top.X4.vss.right_end-stages.X1.vss",
        end,
        x1_via,
        layer = "m2",
        direction = "right",
        continues = True,
    )
    segment(
        "t_vss.vss~stages.X1.vss-stages.X6.vss",
        x1_via,
        x6,
        layer = "m2",
        direction = "right",
        continues = True,
    )
    segment(
        "t_vss.vss~stages.X6.vss-stages.X2.vss",
        x6,
        x2_via,
        layer = "m2",
        direction = "right",
    )
    min_width([net("vss")], 400, layers = ["m2"])
    within(
        column,
        bound(stages),
        points = True,
        name = "left_end(stages), lift, right_end(stages)~lift~bottom-t_vss",
        label = "left_end(stages), lift, right_end(stages)",
    )
