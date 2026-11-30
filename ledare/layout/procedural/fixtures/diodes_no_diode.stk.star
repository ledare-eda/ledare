# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a diode of a resistor: the placement's refusal, at
`place_rows`, after the row's line."""

def layout():
    place_rows([diodes("guard", "R0")])
