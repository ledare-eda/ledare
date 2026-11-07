"""Matching properties, report names and effective local net classifications."""

from collections.abc import Collection
from typing import Literal, assert_never

from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import devices as circuit_devices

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
    G.NO_UNRELATED_CONDUCTORS: "no unrelated conductors",
    G.NO_MIM_ABOVE: "no MIM above",
    G.NON_MINIMUM_SIZE: "non-minimum size",
    G.SAME_WELL: "same well",
    G.EQUAL_WIRING: "same wiring",
    G.SAME_CONTACT_POSITIONS: "same contact positions",
}
ELECTRICAL = {
    G.WIRING_DROP_MATCH: "same drops",
    G.EQUAL_COUPLING_PER_UNIT: "same coupling",
}
# Minimal's are the first three, the same well, MP.13's one connected
# n-well, and the same contact positions, DFM.10's, which were added after
# precise's (decisions/verification.md, "Every matched group asks for the
# same well, ..." and "Every matched group asks for the same contact
# positions, ...").
MINIMAL = (*tuple(GEOMETRY)[:3], G.SAME_WELL, G.SAME_CONTACT_POSITIONS)
# Moderate's are minimal's, the five after its first three, no MIM above,
# G.MIM's, the non-minimum size, MP.9's, and the same wiring, MP.6's, which
# were added after precise's (proposals/done/signoff.md, steps 8b-1 and
# 8b-4; decisions/verification.md, "A matched group from moderate up asks
# for the same wiring, ...").
MODERATE = (
    *MINIMAL,
    *tuple(GEOMETRY)[3:8],
    G.NO_MIM_ABOVE,
    G.NON_MINIMUM_SIZE,
    G.EQUAL_WIRING,
)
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


def resistance_critical(module: circuit_pb2.Module) -> frozenset[str]:
    """The nets that `module` states resistance-critical
    (`ResistanceCritical` in ic/ledare/schematic/intents.py)."""
    return frozenset(
        c.resistance_critical.net
        for c in module.netlist.intents
        if c.HasField("resistance_critical")
    )


def carrying(device: circuit_pb2.Device, nets: Collection[str]) -> bool:
    """Whether `device` carries a current of one of `nets` through its
    cuts: a transistor with its source or drain on one, or a PDK resistor
    with one of its ends; a transistor's gate carries none, and no other
    kind's cuts are drawn as a matched device's."""
    kind = circuit_devices.which(device)
    match kind:
        case "mosfet" | "pdk_resistor":
            ends = circuit_devices.KINDS[kind].ends
            message = getattr(device, kind)
            return ends is not None and any(getattr(message, e) in nets for e in ends)
        case (
            "pdk_capacitor"
            | "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return False
        case _:
            assert_never(kind)


def enclosed_as_matched(module: circuit_pb2.Module) -> frozenset[str]:
    """The devices of `module` whose cuts the rows and the resistors
    enclose, and the sign-off check holds, by the PDK's figure for a
    matched device's (`Pdk.signoff.matched_cuts` in
    ic/ledare/pdk/pdk.proto): the members of its matched groups
    (`matched_members`), and every device that carries a current of a net
    that it states resistance-critical (`resistance_critical`,
    `carrying`)."""
    nets = resistance_critical(module)
    return matched_members(module) | frozenset(
        d.name for d in module.netlist.devices if nets and carrying(d, nets)
    )


def forward_biased(module: circuit_pb2.Module) -> dict[tuple[str, str], str]:
    """The junctions that `module` states its circuit may forward-bias
    (`ForwardBiased` in ic/ledare/schematic/intents.py), each a MOSFET and
    its terminal, "d" or "s", with why."""
    return {
        (c.forward_biased.device, c.forward_biased.terminal): c.forward_biased.why
        for c in module.netlist.intents
        if c.HasField("forward_biased")
    }


def aging_critical(module: circuit_pb2.Module) -> frozenset[str]:
    """The MOSFETs that `module` states aging-critical (`AgingCritical` in
    ic/ledare/schematic/intents.py)."""
    return frozenset(
        c.aging_critical.device
        for c in module.netlist.intents
        if c.HasField("aging_critical")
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


def asking(module: circuit_pb2.Module, geometry: int) -> tuple[frozenset[str], ...]:
    """The members of each of `module`'s matched groups that ask for the
    geometric property `geometry` (`circuit_pb2.MatchGroup.Geometry`), in
    the order of its intents."""
    return tuple(
        frozenset(intent.match.members)
        for intent in module.netlist.intents
        if intent.WhichOneof("kind") == "match" and geometry in intent.match.geometry
    )


# The presets by name, smallest first, each holding the one before it.
PRESETS = (("minimal", MINIMAL), ("moderate", MODERATE), ("precise", PRECISE))

# How a label names the intents that a preset is without
# (`geometric_grade`).
WITHOUT = " without "


def geometric_grade(properties: Collection[int]) -> str:
    """A display label of a group's geometric intents, from the set alone,
    however a block declared them, as the set alone enters the module: the
    preset that it is ("minimal"), or that preset less some of its intents
    ("minimal without same well", the rules' names in the intents' order),
    where the preset nearest the set, by the intents that it leaves out and
    adds together, holds the set; "custom" where the nearest adds to it, as
    a preset with an intent of a higher one does. Ties go to the smaller
    preset; of the presets that hold a set, which nest, the smallest leaves
    out the fewest. A group of no geometric intent, which asks for
    electrical ones alone, is "custom". Display only: the checks read the
    intents."""
    found = set(properties)
    if not found:
        return "custom"
    nearest = min(PRESETS, key=lambda named: len(found.symmetric_difference(named[1])))
    label, preset = nearest
    if not found <= set(preset):
        return "custom"
    left = [GEOMETRY[p] for p in sorted(set(preset) - found)]
    if not left:
        return label
    words = left[0] if len(left) == 1 else ", ".join(left[:-1]) + " and " + left[-1]
    return f"{label}{WITHOUT}{words}"
