# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A frame that no `place_rows` takes, beside the rows that one does."""

def layout():
    frame("spare", [row("tail", "M0", sd = "up"), rail("ground", net("vss"))])
    place_rows([rail("top", net("vdd")), row("loads", "M3 M4", sd = "down")])
