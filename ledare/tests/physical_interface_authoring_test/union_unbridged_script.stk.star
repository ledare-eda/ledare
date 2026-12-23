# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural parent attempting to union two adjacent child M1 sites without an external join."""

def layout():
    """Place `X1` and export an unbridged union of `X1.vdd:left` and `X1.vdd:right`.

    Returns:
      The authored physical interface whose unbridged union is rejected by external wiring.
    """
    stage = cell("stage", part("X1"))
    placed = place_rows([stage])
    x1 = placed.cell(part("X1"))
    return interface(
        exports = [
            expose(port("a"), x1.port("a").site()),
            expose(port("y"), x1.port("y").site()),
            expose(port("vdd"), union(x1.port("vdd").site("left"), x1.port("vdd").site("right"))),
            expose(port("vss"), x1.port("vss").site()),
        ],
    )
