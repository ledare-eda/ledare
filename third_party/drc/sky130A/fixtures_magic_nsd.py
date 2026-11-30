# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""N+ diffusion and tap split cases of the drawn implant rule."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def n_active(active: str, implanted: bool) -> gdstk.Cell:
    """Use the well context that makes diff or tap N+ active."""
    return f.implant_margin(active, active == "tap", 0.125 if implanted else None)
