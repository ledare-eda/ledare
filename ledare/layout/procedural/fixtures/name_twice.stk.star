# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A name stated twice: an access's via named as a junction was."""

def layout():
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        tail,
        rail("ground", net("vss")),
    ])

    junction("reach.via", layer = "m2")
    [bias] = gate(tail, net("bias"))
    access("reach", bias, layer = "m2", side = "down")
