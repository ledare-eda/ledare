"""Explicit matching requirements and their names in verification reports."""

from collections.abc import Collection

from ic.ledare.circuit import circuit_pb2

G = circuit_pb2.MatchGroup
GEOMETRY = {
    G.UNIT_DEVICES: "unit devices",
    G.GATE_DIRECTION: "gate direction",
    G.PROXIMITY: "distance",
    G.CURRENT_DIRECTION: "current direction",
    G.INTERDIGITATION: "interdigitation",
    G.END_DUMMIES: "dummies",
    G.EQUAL_DIFFUSION_LENGTHS: "same diffusion lengths",
    G.EQUAL_METAL_COVERAGE: "same metal",
    G.COMMON_CENTROID: "common centroid",
    G.EQUAL_SECOND_MOMENTS: "dispersion",
    G.COMPACT_PLACEMENT: "compactness",
    G.EQUAL_WELL_EDGES: "same well edges",
    G.NO_UNRELATED_METAL: "no unrelated metal",
}
ELECTRICAL = {
    G.WIRING_DROP_MATCH: "same drops",
    G.EQUAL_COUPLING_PER_UNIT: "same coupling",
}
MINIMAL = tuple(GEOMETRY)[:3]
MODERATE = tuple(GEOMETRY)[:8]
PRECISE = tuple(GEOMETRY)


def geometric_grade(properties: Collection[int]) -> str:
    """A display label only; custom sets remain custom, including supersets."""
    for label, preset in (
        ("minimal", MINIMAL),
        ("moderate", MODERATE),
        ("precise", PRECISE),
    ):
        if set(properties) == set(preset):
            return label
    return "custom"
