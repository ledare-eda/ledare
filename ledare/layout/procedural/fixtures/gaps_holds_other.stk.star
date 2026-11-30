# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A list of gaps that holds a row."""

def layout():
    place_rows([row("pair", "M1 M2", sd = "up")], gaps = [row("tail", "M0", sd = "up")])
