# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a diode turns nothing: it takes its name and its pattern
alone."""

def layout():
    diodes("guard", "D0", turned = ["D0"])
