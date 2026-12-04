# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""PDK table for the example blocks under `//blocks/`."""

PDKS = {
    "gf180mcuD": "//pdks/gf180mcuD",
    "sky130A": "//pdks/sky130A",
}

PDK_RUNFILES_MANIFESTS = {
    "gf180mcuD": "//pdks/gf180mcuD:runfiles_manifest",
    "sky130A": "//pdks/sky130A:runfiles_manifest",
}
