# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of the capacitor, its bottom plate's cuts left of its top
plates."""

def layout():
    place_rows([capacitors("cap", "C0", contacts = "left")])
