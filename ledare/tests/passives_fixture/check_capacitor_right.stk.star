# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single MIM capacitor C with contacts on the right, both terminals exported."""

def layout():
    """Place C with contacts on the right and export top and bottom."""
    c = capacitors("c", "C", contacts = "right")
    place_rows([c])
    return interface(
        ports = [
            port("top", contacts(c, "top")[0]),
            port("bottom", contacts(c, "bottom")[0]),
        ],
    )
