# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The default rows, asking for fill mirrored across the middle row, as a
diagram's one frame does by `mirror_y` without `within`."""

def layout():
    """The rows, and the drawing's image."""
    place_rows([rail("top", net("vdd")), row("loads", "M3 M4", sd = "down"), row("pair", "M1 M2", sd = "up"), row("tail", "M0", sd = "up"), rail("ground", net("vss"))])
    top_to_bottom()
