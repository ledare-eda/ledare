# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A spine's contact that the list doesn't hold."""

def layout():
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        tail,
        rail("ground", net("vss")),
    ])

    [bias] = gate(tail, net("bias"))
    collect(
        "track",
        contacts(tail, net("vss")),
        layer = "m2",
        side = "down",
        spine = bias,
        spine_layer = "m3",
    )
