# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors that turns both units a half by a dict, R1 first: the
declaration's `flipped` keeps the order written, R1 then R0."""

def layout():
    place_rows([resistors("divider", "R0 R1", tap = "down", turned = {part("R1"): 180, part("R0"): 180})])
