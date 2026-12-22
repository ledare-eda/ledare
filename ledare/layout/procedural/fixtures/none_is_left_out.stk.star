# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each keyword that may be left out given None, written or computed, as
if left out, its default holding, as a stick diagram reads it: the
outputs are those of `defaults.stk.star` and the bias divider's and the
capacitor's rows with every keyword left out."""

nothing = None if p().units > 0 else 1

def layout():
    place_rows([
        rail("top", net("vdd"), width = p().wire_width, ring = None),
        row("loads", "M3 M4", sd = "down", dummies = None, butted = nothing),
        row("pair", "M1 M2", sd = "up", dummies = nothing),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss"), contact_rows = None),
        resistors("divider", "R0 R1", tap = "down", turned = None),
        capacitors("cap", "C0", contacts = "left"),
    ], gaps = None)
