"""The bounds of the mesh of a piece of a net's metal on a layer, which the
crate `em_network` meshes (mesh.rs; network.py): the union of its shapes as
cells on the grid of the lines through every shape's edge and every edge
of the cuts that join it to another layer, refined within bounds of size
and aspect (`MESH_SIZE`, `MESH_ASPECT`); and the axis of a grid line."""

from __future__ import annotations

from typing import Literal

# The axis of a grid line of a layer's mesh: "x" for a line x = const,
# which the current along x crosses; "y" for a line y = const.
Axis = Literal["x", "y"]


# The bounds of a mesh's cells: none longer, either way, than its layer's
# least width times MESH_SIZE (or its narrowest shape's, on a layer whose
# descriptor gives none), nor more than MESH_ASPECT times as long as it is
# wide. Halved, they move each of today's blocks' worst figures by at most
# 0.015 of its limit, and those at 0.1 of it or more by up to 2.7 %
# (decisions/verification.md, "Each net's current is split over a mesh of
# its drawn metal ...").
MESH_SIZE = 1.0
MESH_ASPECT = 3.0
