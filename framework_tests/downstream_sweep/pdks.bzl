# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""PDK table for the downstream module's blocks.

Maps `gf180mcuD` to this module's own `ledare_pdk` target (`//pdk:gf180mcuD`),
which declares its own check list over Ledare's gf180mcuD files and tools and
leaves out `poly_currents`.
"""

PDKS = {
    "gf180mcuD": "//pdk:gf180mcuD",
    "sky130A": "@ledare//pdks/sky130A",
}
