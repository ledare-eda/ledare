# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rows that mirror M1 to M0, where the schematic pairs M1 with M2: the
pairs' check, at `place_rows`, after the row's line."""

def layout():
    place_rows([
        row("pair", "M1 | M0", sd = "up"),
        rail("ground", net("vss")),
    ])
