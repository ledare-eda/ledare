# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A word called through the script's own functions: each name's
provenance holds the call of its word and, the innermost first, the calls
of the functions that made it."""

def _lift(name, terminal):
    """An access of `terminal` up to m2, named `name`."""
    return access(name, terminal, layer = "m2", side = "down")

def _lifts(terminals):
    """The accesses of `terminals`, each named by its index."""
    return [_lift("lift%d" % i, t) for i, t in enumerate(terminals)]

def layout():
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        tail,
        rail("ground", net("vss")),
    ])

    _lifts(contacts(tail, net("vss")))
