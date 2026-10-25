"""The PDKs that Ledare supports, by the names that blocks key their
parameters and requirements by (ledare_block checks the keys against them).

Each has its targets in this package: `:<pdk>`, its descriptor
`<pdk>.textproto` and its conformance test. A new PDK is added here with
them.
"""

PDKS = [
    "gf180mcuD",
    "sky130A",
]
