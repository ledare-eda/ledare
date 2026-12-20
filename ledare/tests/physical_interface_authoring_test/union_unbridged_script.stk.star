# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural parent attempting to union two adjacent child M1 sites without an external join."""

def layout():
    """Place `X1` and export an unbridged union of `X1.vdd:left` and `X1.vdd:right`.

    Returns:
      The authored physical interface whose unbridged union is rejected by external wiring.
    """
    stage = cells("stage", "X1")
    placed = place_rows([stage])
    x1 = placed.instance("X1")
    return interface(
        ports = [
            port("a", x1.port("a").site()),
            port("y", x1.port("y").site()),
            port("vdd", union(x1.port("vdd").site("left"), x1.port("vdd").site("right"))),
            port("vss", x1.port("vss").site()),
        ],
    )
