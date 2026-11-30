# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A cell's rail pin and its continuation exported as one pin, which no pin of the block's can cover."""

def layout():
    """The refused statement."""
    place_rows([cells("comparator", "XC")])
    end = terminal("vss_right_end", source = "comparator.XC.vss")
    right = segment(
        "vss_right",
        end,
        boundary("vss_right_edge", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    export("vss", right, parts = [end])
