# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors of two sizes, R1 and R2: the placement's refusal of
a passive row, at `place_rows`, after the row's line."""

def layout():
    place_rows([resistors("divider", "R1 R2", tap = "down")])
