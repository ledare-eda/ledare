"""Rows that mirror M1 to M0, where the schematic pairs M1 with M2: the
pairs' check, at `place_rows`, after the row's line."""

place_rows([
    row("pair", "M1 | M0", sd = "up"),
    rail("ground", "vss"),
])
