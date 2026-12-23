# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""What the example blocks under `//blocks/` share: their PDKs, and how much of
their extracted wiring their checks simulate."""

PDKS = {
    "gf180mcuD": "//pdks/gf180mcuD",
    "sky130A": "//pdks/sky130A",
}

# The example blocks' `pex` (docs/writing_a_block.md, "How much of the wiring a
# simulation has"). They are examples and Ledare's own tests, which nobody
# tapes out, so their checks save the time that all of the wiring would take.
# A block for a chip states no `pex`, and has all of it, as the inverter and the
# buffer do: don't copy these.
EXAMPLE_PEX = "capacitance_only"

# Of a block that is about its wires' resistance or about how alike two of its
# outputs are: a reduction that keeps the contacts that matching depends on.
EXAMPLE_PEX_REDUCED = "reduced"

# Of another block whose spec fails without its wires' resistance, as the
# resistor preamplifier's, whose supply current it lowers, or holds a small
# drop along them.
EXAMPLE_PEX_WITH_RESISTANCE = "aggressively_reduced"

PDK_RUNFILES_MANIFESTS = {
    "gf180mcuD": "//pdks/gf180mcuD:runfiles_manifest",
    "sky130A": "//pdks/sky130A:runfiles_manifest",
}
