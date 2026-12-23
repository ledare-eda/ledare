# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors and a row of the capacitor under one `exclude_fill`."""

def layout():
    """Place the passive rows and exclude fill over both."""
    divider = resistors("divider", "R0 R1", tap = "down", turned = [part("R0")])
    cap = capacitors("cap", "C0", contacts = "left")
    exclude_fill(divider, cap, why = "passive rows kept from the fill")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
        divider,
        cap,
    ])
