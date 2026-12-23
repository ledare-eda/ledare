# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A capacitor turned 45 degrees, which is no turn: a turn is 90, 180 or 270."""

def layout():
    capacitors("cap", "C0", contacts = "left", turned = {part("C0"): 45})
