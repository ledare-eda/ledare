# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The PDKs that Ledare supports, by the names that blocks key their
parameters and requirements by (ledare_block checks the keys against them).

Each has its targets in this package: `:<pdk>`, its descriptor
`<pdk>.txtpb` and its sign-off file `<pdk>_signoff.txtpb`, each
compiled to the binary proto that programs load, its conformance test,
the copies of its models that simulations include, `<pdk>_models` and
`<pdk>_mismatch_models`, whose families and names the list of
`pdk_models` gives, and the bins of its MOSFET cells' models,
`<pdk>_model_bins`, which `pdk_model_bins` extracts from `<pdk>_models`.
A new PDK is added here with them.
"""

load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)
PDKS = [
    "gf180mcuD",
    "sky130A",
]

# The repository of each PDK's files (third_party/pdk/ciel.bzl), whose `<pdk>`
# filegroup is its tree but KLayout's technology files: for the tests that
# hold that a program carries none of them.
REPOSITORIES = {
    "gf180mcuD": "gf180mcu",
    "sky130A": "sky130",
}
