# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single MIM capacitor C with contacts on the left turned 180 degrees."""

def layout():
    """Place C with contacts on the left turned 180 degrees and export ports."""
    c = capacitors("c", "C", contacts = "left", turned = {"C": 180})
    place_rows([c])
    return interface(
        ports = [
            port("top", contacts(c, "top")[0]),
            port("bottom", contacts(c, "bottom")[0]),
        ],
    )
