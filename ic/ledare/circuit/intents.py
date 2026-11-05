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
    G.SAME_WELL: "same well",
}
ELECTRICAL = {
    G.WIRING_DROP_MATCH: "same drops",
    G.EQUAL_COUPLING_PER_UNIT: "same coupling",
}
# Minimal's are the first three and the same well, MP.13's one connected
# n-well, which was added after precise's (decisions/verification.md,
# "Every matched group asks for the same well, ...").
MINIMAL = (*tuple(GEOMETRY)[:3], G.SAME_WELL)
# Moderate's are minimal's, the five after its first three, no MIM above,
# G.MIM's, and the non-minimum size, MP.9's, which were added after
# precise's (proposals/done/signoff.md, steps 8b-1 and 8b-4).
MODERATE = (*MINIMAL, *tuple(GEOMETRY)[3:8], G.NO_MIM_ABOVE, G.NON_MINIMUM_SIZE)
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


def speed_critical(module: circuit_pb2.Module) -> frozenset[str]:
    """The nets that `module` states speed-critical (`SpeedCritical` in
    ic/ledare/schematic/intents.py), which no port's role implies."""
    return frozenset(
        c.speed_critical.net
        for c in module.netlist.intents
        if c.HasField("speed_critical")
    )


def complements(module: circuit_pb2.Module) -> dict[str, str]:
    """Each clock port of `module` that states its complement
    (`Port.complement`), with that complement. Both ports of a pair state
    it, each naming the other, which validation holds
    (circuit/validate.py), so that clk's is clkb and clkb's clk."""
    return {port.name: port.complement for port in module.ports if port.complement}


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
