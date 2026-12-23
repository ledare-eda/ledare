# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each keyword that may be left out written None, as if left out."""

def layout():
    place_rows([rail("top", net("vdd"), width = None), row("loads", "M3 M4", sd = "down", dummies = None, butted = None), row("pair", "M1 M2", sd = "up"), row("tail", "M0", sd = "up"), rail("ground", net("vss"), contact_rows = None), resistors("divider", "R0 R1", tap = "down", turned = None)])
