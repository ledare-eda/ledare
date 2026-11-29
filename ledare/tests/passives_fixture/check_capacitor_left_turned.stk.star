# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single MIM capacitor C with contacts on the left turned 180 degrees."""

def layout():
    """Place C with contacts on the left turned 180 degrees and export ports."""
    place_rows([capacitors("c", "C", contacts = "left", turned = {"C": 180})])
    export("top", contacts("c", "top")[0])
    export("bottom", contacts("c", "bottom")[0])
