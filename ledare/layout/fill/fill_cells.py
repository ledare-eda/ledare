# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a block's own fill is called in its GDS (fill.rs), by which
extraction tells it from the cells as drawn, without the fill's tools."""

# The cell that holds a cell's fill and marks is named after it, with this;
# so is a placement's pruned fill cell, `<cell>_pruned_<digits>_fill`
# (pruned.rs).
SUFFIX = "_fill"
