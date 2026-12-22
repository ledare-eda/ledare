# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row named by a name of Unicode's, as a stick diagram may label one:
the row's word takes it, and the rows' placement refuses it at
`place_rows`, as it refuses a diagram's, its rows' names letters, digits or
`_` of ASCII."""

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("rés", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
