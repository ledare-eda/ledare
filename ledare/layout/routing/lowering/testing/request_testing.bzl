# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the lowering's crates' tests that build requests read
(request_testing.rs): the data, the hand-written drawing request, rows,
rows of cells and room's request, and the PDKs' descriptors, by their
places in the runfiles, and the crates that the helpers name, which each
directory's tests that compile request_testing.rs in take."""

visibility(["//ledare/layout/routing/lowering/..."])

REQUEST_TESTING_DATA = [
    "//ledare/layout/routing/lowering:cells_binpb",
    "//ledare/layout/routing/lowering:drawing_binpb",
    "//ledare/layout/routing/lowering:mim_cells_binpb",
    "//ledare/layout/routing/lowering:room_request_binpb",
    "//ledare/layout/routing/lowering:rows_binpb",
    "//pdks/gf180mcuD:gf180mcuD_descriptor_binpb",
    "//pdks/sky130A:sky130A_descriptor_binpb",
]

REQUEST_TESTING_ENV = {
    "CELLS": "$(rlocationpath //ledare/layout/routing/lowering:cells_binpb)",
    "DRAWING": "$(rlocationpath //ledare/layout/routing/lowering:drawing_binpb)",
    "GF180MCUD": "$(rlocationpath //pdks/gf180mcuD:gf180mcuD_descriptor_binpb)",
    "MIM_CELLS": "$(rlocationpath //ledare/layout/routing/lowering:mim_cells_binpb)",
    "ROOM_REQUEST": "$(rlocationpath //ledare/layout/routing/lowering:room_request_binpb)",
    "ROWS": "$(rlocationpath //ledare/layout/routing/lowering:rows_binpb)",
    "SKY130A": "$(rlocationpath //pdks/sky130A:sky130A_descriptor_binpb)",
}

REQUEST_TESTING_DEPS = [
    "//ledare/layout/routing/lowering:lowering_rust_proto",
    "//ledare/layout/routing/lowering/values:messages_rust",
    "//ledare/circuit:circuit_rust_proto",
    "//ledare/layout:cell_rust_proto",
    "//ledare/layout:statements_rust_proto",
    "//ledare/layout/routing:graph_rust_proto",
    "//ledare/layout/rows:placed_rust_proto",
    "//ledare/pdk:pdk_rust_proto",
    "@crates//:buffa",
    "@rules_rust//rust/runfiles",
]
