# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A via's two cuts where the parameters state its single cut."""

def layout():
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        tail,
        rail("ground", "vss"),
    ])

    [bias] = gate(tail, "bias")
    access("reach", bias, layer = "m2", side = "down", cuts = "two_x")
