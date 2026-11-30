# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Metadata for source bundles containing the DRC package's upstream excerpts."""

APACHE = ["//LICENSES:apache_2_0"]

MAGIC = APACHE + ["//third_party/drc:magic_2020"]

GF_LEDGER = APACHE + [
    "//third_party/drc:gf_2022",
    "//third_party/drc:gf_2023",
]

GF_DECK = GF_LEDGER + [
    "//third_party/drc:gf_2025",
    "//third_party/drc:gf_2026",
]

SKY130_BASE = APACHE + [
    "//third_party/drc:laurentc2_gpl",
    "//third_party/drc:skywater_2020",
]

SKY130_LEDGER = SKY130_BASE + [
    "//third_party/drc:magic_2020",
    "//third_party/drc:mpw_precheck_gpl",
]

SKY130_DECK = SKY130_BASE + [
    "//third_party/drc:efabless_corporation_2022",
    "//third_party/drc:mpw_precheck_gpl",
]

UPSTREAM_BUGS = SKY130_LEDGER + GF_LEDGER[1:] + ["//third_party/drc:efabless_inc_2022"]
