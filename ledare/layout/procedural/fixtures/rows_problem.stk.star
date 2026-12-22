# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a device that the circuit lacks: the rows' problem, at
`place_rows`, after the row's line."""

def layout():
    place_rows([
        row("pair", "M1 M9", sd = "up"),
        rail("ground", net("vss")),
    ])
