# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A program that another function makes and returns, which the host refuses
at the binding: the program is the module's own `def layout():`."""

def _make():
    def layout():
        place_rows([row("pair", "M1 M2", sd = "up")])

    return layout

layout = _make()
