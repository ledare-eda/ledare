# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A segment that continues from what is neither a rail's terminal nor the
end of a segment that continues one."""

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
    segment(
        "s",
        bias,
        junction("b", layer = "m1"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
