# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Frames side by side without their alignment."""

def layout():
    left = frame("left", [row("pair", "M1 M2", sd = "up"), rail("ground", net("vss"))])
    right = frame("right", [rail("top", net("vdd")), row("loads", "M3 M4", sd = "down")])
    place_rows([left, right])
