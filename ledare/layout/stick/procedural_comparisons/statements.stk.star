# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The statements that the two formats share, as a diagram states them:
a width whose layers repeat one and stand out of order, as written, a
spacing, the same metal, two relaxations and unrelated conductors allowed.
The diagram routes the nets that its width and spacing
ask metal of, which the comparison doesn't read: the script routes none."""

def layout():
    """The rows, and the statements that the diagram states."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    min_width([net("outp"), net("outn")], 400, layers = ["m3", "m2", "m3"])
    spacing([net("outp")], [net("outn")], times = 2)
    same_metal([part("M1"), part("M2")], coverage = "equal")
    allow_min_space(nets = [net("outp"), net("outn")], layers = ["m2"], why = "the outputs' tracks are dense")
    no_widening(nets = [net("outp"), net("outn")], layers = ["m2"], why = "the outputs' capacitance")
    no_end_pads(nets = [net("outp"), net("outn")], layers = ["m3"], why = "the outputs' columns land on dense tracks")
    allow_unrelated_conductors([part("M1"), part("M2")], why = "the pair allows them")
