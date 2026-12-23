# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural parent attempting to union two adjacent child M1 pins without an external join."""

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
            expose(port("a"), x1.port("a").pin()),
            expose(port("y"), x1.port("y").pin()),
            expose(port("vdd"), union(x1.port("vdd").pin("left"), x1.port("vdd").pin("right"))),
            expose(port("vss"), x1.port("vss").pin()),
        ],
    )
