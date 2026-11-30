# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A relaxation of a net, and its image's after it, which the checks after
the run take together."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    least_spaces(nets = ["outp"], layers = ["m2"], why = "the outputs' tracks are dense")
    least_spaces(nets = ["outn"], layers = ["m2"], why = "the outputs' tracks are dense")
