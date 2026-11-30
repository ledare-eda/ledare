# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""P+ diffusion and tap split cases of the drawn implant rule."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def p_active(active: str, implanted: bool) -> gdstk.Cell:
    """Use the well context that makes diff or tap P+ active."""
    return f.implant_margin(active, active == "diff", 0.125 if implanted else None)
