# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors, one turned over, and a row of the capacitor."""

def layout():
    place_rows([rail("top", net("vdd")), row("loads", "M3 M4", sd = "down"), row("pair", "M1 M2", sd = "up"), row("tail", "M0", sd = "up"), rail("ground", net("vss")), resistors("divider", "R0 R1", tap = "down", turned = [part("R0")]), capacitors("cap", "C0", contacts = "left")])
