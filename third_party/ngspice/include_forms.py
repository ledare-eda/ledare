# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Nine forms of an include in a library's section, which ngspice reads where
the include's line stands, before it joins continuations or drops comments:
the card reader's tests (cards_test.py) and the test that holds them to what
ngspice simulates (cards_ngspice_test.py)."""

from __future__ import annotations

from collections.abc import Sequence

# Each form's lines, of an include of SCALED.
INCLUDES = {
    "where it stands": ['.inc "scaled.spice"'],
    "spelled otherwise": ['  .INCLUDE "scaled.spice"'],
    "after a dropped card": [";c", '.inc "scaled.spice"'],
    "in a dropped card": [";c \\\\", '.inc "scaled.spice"'],
    "after a card that two backslashes end": [
        ".param marker=1 \\\\",
        '.inc "scaled.spice"',
    ],
    "continued by two backslashes": ['.inc "scaled.spice" \\\\', "* c"],
    "continued": ['.inc "scaled.spice"', "+ x=1"],
    "as .inchs": ['.inchs "scaled.spice"'],
    "as .incpslt": ['.incpslt "scaled.spice"'],
}

# The included file, scaled.spice, which scales every size by 2.
SCALED = ".option scale=2\n;c\n"


def library(lines: Sequence[str]) -> str:
    """The text of a library whose section `sec` holds `lines`, an include's
    form, between two parameters, and a subcircuit of a transistor of the
    section's own model."""
    return "\n".join(
        [".lib sec", ".param marker=1", *lines, ".param marker2=2"]
        + [".subckt nf d g s b w=1e-6 l=1e-6", "m0 d g s b nf_model w=w l=l"]
        + [".model nf_model nmos level=54 version=4.5", ".ends nf", ".endl sec", ""]
    )
