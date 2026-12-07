# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A correspondence that pairs the pair's two heads, of which the
parameters' `single_cuts` name the one on inp alone: refused, as mirror
images keep their cuts alike."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    [inp] = gate("pair", "inp")
    [inn] = gate("pair", "inn")
    correspondence("inputs", [(inp, inn)], kind = "mirror_x", about = (inp, inn))
