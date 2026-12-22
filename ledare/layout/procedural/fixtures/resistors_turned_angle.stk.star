# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors that turns a unit by an angle that is no turn."""

def layout():
    resistors("divider", "R0 R1", tap = "down", turned = {part("R0"): 45})
