# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single MIM capacitor C with contacts on the right, both terminals exported."""

def layout():
    """Place C with contacts on the right and export top and bottom."""
    c = capacitors("c", "C", contacts = "right")
    place_rows([c])
    return interface(
        exports = [
            expose(port("top"), contacts(c, net("top"))[0]),
            expose(port("bottom"), contacts(c, net("bottom"))[0]),
        ],
    )
