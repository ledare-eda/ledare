# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The parameters' single cuts of a net without its image's, refused before
the script runs, naming their field."""

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
