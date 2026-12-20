# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Matching properties, their words and labels, and effective local net
classifications."""

from collections.abc import Collection
from typing import Literal, assert_never

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices

G = circuit_pb2.MatchGroup
# Each property's word, its name in circuit.proto in lower case, by which a
# schematic states it and the checks and a target's exceptions file name
# its rule, as ledare/circuit/match_properties.rs names them.
GEOMETRY = {
    G.UNIT_DEVICES: "unit_devices",
    G.GATE_DIRECTION: "gate_direction",
    G.PROXIMITY: "proximity",
    G.CURRENT_DIRECTION: "current_direction",
    G.INTERDIGITATION: "interdigitation",
    G.END_DUMMIES: "end_dummies",
    G.EQUAL_DIFFUSION_LENGTHS: "equal_diffusion_lengths",
    G.EQUAL_METAL_COVERAGE: "equal_metal_coverage",
    G.COMMON_CENTROID: "common_centroid",
    G.EQUAL_SECOND_MOMENTS: "equal_second_moments",
    G.COMPACT_PLACEMENT: "compact_placement",
    G.EQUAL_WELL_EDGES: "equal_well_edges",
    G.NO_UNRELATED_CONDUCTORS: "no_unrelated_conductors",
    G.NO_MIM_ABOVE: "no_mim_above",
    G.NON_MINIMUM_SIZE: "non_minimum_size",
    G.SAME_WELL: "same_well",
    G.EQUAL_WIRING: "equal_wiring",
    G.SAME_CONTACT_POSITIONS: "same_contact_positions",
}
ELECTRICAL = {
    G.WIRING_DROP_MATCH: "wiring_drop_match",
    G.EQUAL_COUPLING_PER_UNIT: "equal_coupling_per_unit",
}
# The words that read otherwise in prose than with spaces for their
# underscores (`label`).
_READABLE = {"no_mim_above": "no MIM above", "non_minimum_size": "non-minimum size"}


def label(word: str) -> str:
    """A property's word in prose, as a level's label names it: "same well"
    of `same_well`, but "no MIM above" and "non-minimum size"
    (ledare/circuit/match_properties.rs's labels)."""
    return _READABLE.get(word, word.replace("_", " "))


# Minimal's are the first three, the same well, MP.13's one connected
# n-well, and the same contact positions, DFM.10's, which were added after
# precise's (decisions/signoff.md, "Every matched group asks for the
# same well, ..." and "Every matched group asks for the same contact
# positions, ...").
MINIMAL = (*tuple(GEOMETRY)[:3], G.SAME_WELL, G.SAME_CONTACT_POSITIONS)
# Moderate's are minimal's, the five after its first three, no MIM above,
# G.MIM's, the non-minimum size, MP.9's, and the same wiring, MP.6's, which
# were added after precise's (proposals/done/signoff.md, steps 8b-1 and
# 8b-4; decisions/signoff.md, "A matched group from moderate up asks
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
    ledare/schematic/intents.py), which no port's role implies."""
    return frozenset(
        c.speed_critical.net
        for c in module.netlist.intents
        if c.HasField("speed_critical")
    )


def resistance_critical(module: circuit_pb2.Module) -> frozenset[str]:
    """The nets that `module` states resistance-critical
    (`ResistanceCritical` in ledare/schematic/intents.py)."""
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
            | "switch"
            | None
        ):
            return False
        case _:
            assert_never(kind)


def enclosed_as_matched(module: circuit_pb2.Module) -> frozenset[str]:
    """The devices of `module` whose cuts the rows and the resistors
    enclose, and the sign-off check holds, by the PDK's figure for a
    matched device's (`Pdk.signoff.matched_cuts` in
    ledare/pdk/pdk.proto): the members of its matched groups
    (`matched_members`), and every device that carries a current of a net
    that it states resistance-critical (`resistance_critical`,
    `carrying`)."""
    nets = resistance_critical(module)
    return matched_members(module) | frozenset(
        d.name for d in module.netlist.devices if nets and carrying(d, nets)
    )


def forward_biased(module: circuit_pb2.Module) -> dict[tuple[str, str], str]:
    """The junctions that `module` states its circuit may forward-bias
    (`ForwardBiased` in ledare/schematic/intents.py), each a MOSFET and
    its terminal, "d" or "s", with why."""
    return {
        (c.forward_biased.device, c.forward_biased.terminal): c.forward_biased.why
        for c in module.netlist.intents
        if c.HasField("forward_biased")
    }


def aging_critical(module: circuit_pb2.Module) -> frozenset[str]:
    """The MOSFETs that `module` states aging-critical (`AgingCritical` in
    ledare/schematic/intents.py)."""
    return frozenset(
        c.aging_critical.device
        for c in module.netlist.intents
        if c.HasField("aging_critical")
    )


def differential_pairs(module: circuit_pb2.Module) -> frozenset[tuple[str, str]]:
    """The MOSFET pairs that `module` states as differential pairs
    (`DifferentialPair` in ledare/schematic/intents.py)."""
    return frozenset(
        (c.differential_pair.a, c.differential_pair.b)
        for c in module.netlist.intents
        if c.HasField("differential_pair")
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
    ledare/pdk/pdk.proto)."""
    return frozenset(
        member
        for intent in module.netlist.intents
        if intent.WhichOneof("kind") == "match"
        for member in intent.match.members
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
    ("minimal without same well", their labels in the intents' order),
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
    name, preset = nearest
    if not found <= set(preset):
        return "custom"
    left = [label(GEOMETRY[p]) for p in sorted(set(preset) - found)]
    if not left:
        return name
    words = left[0] if len(left) == 1 else ", ".join(left[:-1]) + " and " + left[-1]
    return f"{name}{WITHOUT}{words}"
