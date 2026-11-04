"""Matching properties, report names and effective local net classifications."""

from collections.abc import Collection
from typing import Literal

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
    G.NO_MIM_ABOVE: "no MIM above",
    G.NON_MINIMUM_SIZE: "non-minimum size",
}
ELECTRICAL = {
    G.WIRING_DROP_MATCH: "same drops",
    G.EQUAL_COUPLING_PER_UNIT: "same coupling",
}
MINIMAL = tuple(GEOMETRY)[:3]
# Moderate's are the eight after minimal's, no MIM above, G.MIM's, and the
# non-minimum size, MP.9's, which were added after precise's
# (proposals/done/signoff.md, steps 8b-1 and 8b-4).
MODERATE = (*tuple(GEOMETRY)[:8], G.NO_MIM_ABOVE, G.NON_MINIMUM_SIZE)
PRECISE = tuple(GEOMETRY)


def classified_nets(
    module: circuit_pb2.Module, kind: Literal["sensitive", "aggressor"]
) -> frozenset[str]:
    """Explicit net classifications plus defaults read from port roles.

    Defaults are not serialized, so existing modules keep their identities.
    """
    role = circuit_pb2.Port.BIAS if kind == "sensitive" else circuit_pb2.Port.CLOCK
    return frozenset(
        {getattr(c, kind).net for c in module.netlist.intents if c.HasField(kind)}
        | {p.name for p in module.ports if p.role == role}
    )


def complements(module: circuit_pb2.Module) -> dict[str, str]:
    """Each clock port of `module` whose complement its ports state, either
    port or both (`Port.complement`), with that complement: both ways, so
    that clk's is clkb where clkb names clk. Validation refuses ports that
    state more (circuit/validate.py)."""
    found: dict[str, str] = {}
    for port in module.ports:
        if port.complement:
            found[port.name] = port.complement
            found.setdefault(port.complement, port.name)
    return found


def ratio(value: circuit_pb2.DummySwitch) -> str:
    """A dummy switch's ratio as text: "1/2", or "2" for a whole one."""
    if value.denominator == 1:
        return str(value.numerator)
    return f"{value.numerator}/{value.denominator}"


def matched_members(module: circuit_pb2.Module) -> frozenset[str]:
    """The members of `module`'s matched groups, devices or instances, by
    name: of every group, whatever its level or intents. The rows and the
    resistors draw the cuts of the matched transistors and resistors among
    them, and the sign-off check holds them, by the PDK's figure for a
    matched device's cuts (`Pdk.signoff.matched_cuts` in
    ic/ledare/pdk/pdk.proto)."""
    return frozenset(
        member
        for intent in module.netlist.intents
        if intent.WhichOneof("kind") == "match"
        for member in intent.match.members
    )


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
