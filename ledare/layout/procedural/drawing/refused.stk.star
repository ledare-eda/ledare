# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""transistor.stk.star's drain, its column made by a function of the script's
with a width below 0, which the host refuses at the word's call and shows
with the call of the function that made it."""

def _column(name, start, width):
    """A column on m3 from `start` up to the cell's top edge."""
    return segment(
        name,
        start,
        boundary(name + "_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
        min_width = width,
    )

def layout():
    place_rows([
        rail("ground", "s"),
        row("m1", "M1", sd = "up"),
    ])

    [d] = contacts("m1", "d")
    drain = access("d_reach", d, layer = "m3", side = "up")
    _column("d_column", drain.landing, -1)
