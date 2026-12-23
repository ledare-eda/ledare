# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural parent leaving a child output with `can_leave_open = True` open via `no_connect()`."""

def layout():
    """Place `X1` and forward its connected ports while leaving `X1.y` open.

    Returns:
      The authored physical interface for the open-output wrapper.
    """
    stage = cell("stage", part("X1"))
    placed = place_rows([stage])
    x1 = placed.cell(part("X1"))
    return interface(
        exports = [
            expose(port("a"), x1.port("a").site()),
            expose(port("vdd"), x1.port("vdd").site()),
            expose(port("vss"), x1.port("vss").site()),
        ],
    )
