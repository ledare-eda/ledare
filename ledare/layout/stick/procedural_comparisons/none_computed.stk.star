# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each keyword that may be left out given a computed None, as if left
out: a field that no parameter sets, and a choice of None."""

no_count = None if p().units > 0 else 1

no_flag = None if p().units > 0 else True

def layout():
    place_rows([rail("top", net("vdd"), width = p().wire_width), row("loads", "M3 M4", sd = "down", dummies = no_count, butted = no_flag), row("pair", "M1 M2", sd = "up"), row("tail", "M0", sd = "up"), rail("ground", net("vss"), contact_rows = no_count)])
