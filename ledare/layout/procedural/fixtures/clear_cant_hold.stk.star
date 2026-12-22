# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rows kept clear that the statement can't hold: a rail alone."""

def layout():
    ground = rail("ground", net("vss"))
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        ground,
    ])

    keep_clear(ground)
