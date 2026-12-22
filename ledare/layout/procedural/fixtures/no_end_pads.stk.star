# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's `no_end_pads`, the request's relaxation: of the outputs on m2,
and of the tail's vias that `at` names on m2 too, a landing and a tap, the
tap named twice and written once, the vias sorted, of the tail's net, which
the host finds, so that the two cover lines of different nets."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    no_end_pads(nets = [net("outn"), net("outp")], layers = ["m2"], why = "the outputs' tracks are dense")
    tail = collect("tail", contacts(pair, net("tail")), layer = "m2", side = "up")
    landing = land("tail_column", tail, top = "m3")
    no_end_pads(
        layers = ["m2"],
        at = [tail.taps[1], landing, tail.taps[1]],
        why = "the tail's column lands among its taps",
    )
    segment(
        "tail_down",
        landing,
        boundary("tail_bottom", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
