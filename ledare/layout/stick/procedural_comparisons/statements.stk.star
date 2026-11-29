# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The statements that the two formats share, as a diagram states them:
a width whose layers repeat one and stand out of order, as written, a
spacing, the same metal, two relaxations, unrelated conductors allowed, the
cuts' choice, and the layers left open, by two statements. The diagram routes the nets that its width and spacing
ask metal of, which the comparison doesn't read: the script routes none."""

def layout():
    """The rows, and the statements that the diagram states."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])
    width(["outp", "outn"], 400, layers = ["m3", "m2", "m3"])
    spacing(["outp"], ["outn"], times = 2)
    same_metal(["M1", "M2"], coverage = "equal")
    least_spaces(nets = ["outp", "outn"], layers = ["m2"], why = "the outputs' tracks are dense")
    no_end_pads(nets = ["outp", "outn"], layers = ["m3"], why = "the outputs' columns land on dense tracks")
    allow_unrelated_conductors(["M1", "M2"], why = "the pair allows them")
    cut_choices("heuristic")
    leave_open("m4", "m5", why = "a parent routes its supplies over the cell")
    leave_open("m3", why = "a parent's columns too")
