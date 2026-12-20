# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural parent illegally leaving `X1.yl` (`can_leave_open = False`) open via `no_connect()`."""

def layout():
    """Place `X1` and forward its connected ports while leaving `X1.yl` open.

    Returns:
      The authored physical interface whose `no_connect()` on `X1.yl` is rejected.
    """
    stage = cells("stage", "X1")
    placed = place_rows([stage])
    x1 = placed.instance("X1")
    return interface(
        ports = [
            port("al", x1.port("al").site()),
            port("yr", sites = {"left": x1.port("yr").site("left"), "right": x1.port("yr").site("right")}),
            port("vdd", x1.port("vdd").site()),
            port("vss", x1.port("vss").site()),
        ],
        requires_from_parent = [
            connect("yr", all_of = ["left", "right"]),
        ],
    )
