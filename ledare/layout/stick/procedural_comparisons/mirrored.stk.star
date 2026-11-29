# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The default rows, the drawing stated its own image top to bottom, as a
diagram's one frame states it by `mirror_y` without `within`, so that the
block's fill is mirrored across its middle row too."""

def layout():
    """The rows, and the drawing's image."""
    place_rows([rail("top", "vdd"), row("loads", "M3 M4", sd = "down"), row("pair", "M1 M2", sd = "up"), row("tail", "M0", sd = "up"), rail("ground", "vss")])
    top_to_bottom()
