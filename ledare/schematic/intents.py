# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Schematic intents: what must hold, net classifications and matching presets.

Helpers emit immutable intent values. The compiler combines them additively;
an electrical override replaces only that helper's contribution.
Provenance is inspection metadata and does not affect circuit identity.
"""

from __future__ import annotations

from collections.abc import Iterable, Sequence
from dataclasses import KW_ONLY, dataclass, field, replace
from fractions import Fraction
from typing import ClassVar

from ledare.circuit import circuit_pb2
from ledare.circuit import intents as circuit_intents
from ledare.literals import spelled


@dataclass(frozen=True)
class Intent:
    """What must hold, or a net classification, independent of technique."""

    source: str = field(default="", kw_only=True, compare=False, repr=False)

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        raise NotImplementedError


@dataclass(frozen=True)
class Sensitive(Intent):
    """Select a net as a victim of the wiring's coupling, which a spec reads
    after layout (`layout().coupling`) and holds to any limit."""

    net: str

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        return (circuit_pb2.Intent(sensitive=circuit_pb2.Sensitive(net=self.net)),)


@dataclass(frozen=True)
class Aggressor(Intent):
    """A net that swings and can capacitively disturb a sensitive signal."""

    net: str

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        return (circuit_pb2.Intent(aggressor=circuit_pb2.Aggressor(net=self.net)),)


@dataclass(frozen=True)
class SpeedCritical(Intent):
    """A net whose edges the block needs to be fast, as a comparator's
    clock. The speed-critical fanout check counts driven devices in the block
    and its children and applies the PDK's limit (GF180MCU §14.1.4.1 c)."""

    net: str

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        return (
            circuit_pb2.Intent(speed_critical=circuit_pb2.SpeedCritical(net=self.net)),
        )


@dataclass(frozen=True)
class ResistanceCritical(Intent):
    """A net whose cut resistances need to vary little, as at a sense
    resistor, reference or degeneration. The drawing and matching check use
    the PDK's matched-device enclosures for connected transistor sources and
    drains and PDK resistor terminals. See GF180MCU CO.6iii, Vn.3iii and
    Vn.4iii for contacts and first Via1s, and SKY130 TCONOVLP for mcon.
    Use this on signal nets. A child block declares its own critical nets."""

    net: str

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        return (
            circuit_pb2.Intent(
                resistance_critical=circuit_pb2.ResistanceCritical(net=self.net)
            ),
        )


@dataclass(frozen=True)
class ForwardBiased(Intent):
    """A MOSFET's junction with its body, at its drain ("d") or its source
    ("s"), that the circuit may forward-bias, with why, as the block's
    sources say: a node that the circuit drives beyond its supplies, as a
    pad's or a charge pump's. The layout marks the junction's diffusion by
    the PDK's layer for it (GF180MCU's Latchup_MK) and requires a guard ring
    around its row (`ring`), under GF180MCU §14.3. The voltage check holds the
    statement to the simulations: a junction past its forward-bias figure
    that isn't stated falls short, and so does a stated one that none puts
    past it (ledare/layout/latchup.py, ledare/signoff/
    voltages/voltages.py)."""

    device: str
    terminal: str
    why: str

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        return (
            circuit_pb2.Intent(
                forward_biased=circuit_pb2.ForwardBiased(
                    device=self.device, terminal=self.terminal, why=self.why
                )
            ),
        )


@dataclass(frozen=True)
class AgingCritical(Intent):
    """A MOSFET whose linear-region drive current or transconductance must
    stay stable for the block's use. The hot carrier check applies the high
    V_DS limits when the device uses its class's minimum channel length.
    See GF180MCU §14.1.4.1 b."""

    device: str

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        return (
            circuit_pb2.Intent(
                aging_critical=circuit_pb2.AgingCritical(device=self.device)
            ),
        )


@dataclass(frozen=True)
class Symmetric(Intent):
    """Two parts related by a symmetry of the circuit; no implied RC equality."""

    pair: tuple[str, str]

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        a, b = self.pair
        return (circuit_pb2.Intent(symmetry=circuit_pb2.SymmetryPair(a=a, b=b)),)


@dataclass(frozen=True)
class Mirrored(Intent):
    """Two alike parts the layout must mirror in a circuit without that symmetry."""

    pair: tuple[str, str]

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        a, b = self.pair
        return (circuit_pb2.Intent(mirrored=circuit_pb2.MirroredPair(a=a, b=b)),)


@dataclass(frozen=True)
class DifferentialPair(Intent):
    """Two source-coupled MOSFETs that form a differential pair, without
    requiring identical sizes or mirror symmetry."""

    pair: tuple[str, str]

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        a, b = self.pair
        return (
            circuit_pb2.Intent(
                differential_pair=circuit_pb2.DifferentialPair(a=a, b=b)
            ),
        )


@dataclass(frozen=True)
class DummySwitch(Intent):
    """A dummy switch, for charge-injection and clock-feedthrough
    cancellation: `dummy`, a MOSFET of the schematic whose drain and source
    are both on `node`, one of the clocked switch `switch`'s, with its gate
    on the complement of the switch's clock (`clock(..., complement=...)`),
    `ratio` as wide as the switch at its length, beside it, sharing the
    diffusion on `node`. As the switch turns off, it pushes the charge of
    its channel, and of its gate's overlap, into `node`; as the dummy turns
    on, at the same edge, it takes about as much back. Half as wide cancels
    a switch whose charge splits evenly between its two nodes; a block
    states another ratio where the split differs, or where the dummy also
    takes other devices' charge. A schematic's word `dummy_switch_size`
    gives the dummy's size from the switch's (ledare/schematic/words/
    dummy_switch_size.rs).

    Validation holds the nets, the clocks and the width
    (circuit/validate.py), and `finish` the dummy beside its switch, from
    the drawn cell (`stray_dummy_switches` in
    layout/finish/dummy_switches.rs). It is no row's dummy (`row(..., dummies=n)`),
    whose gate is on the bulk."""

    dummy: str
    _: KW_ONLY
    switch: str
    node: str
    ratio: Fraction

    def __post_init__(self) -> None:
        ratio: object = self.ratio
        if isinstance(ratio, bool) or not isinstance(ratio, (Fraction, int)):
            raise ValueError(
                f"{self.dummy}'s ratio is {spelled(ratio)}: a dummy switch's ratio is an "
                "exact Fraction, such as Fraction(1, 2)"
            )
        if ratio <= 0:
            raise ValueError(f"{self.dummy}'s ratio is {ratio}, not positive")

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        ratio = Fraction(self.ratio)
        return (
            circuit_pb2.Intent(
                dummy_switch=circuit_pb2.DummySwitch(
                    dummy=self.dummy,
                    switch=self.switch,
                    node=self.node,
                    numerator=ratio.numerator,
                    denominator=ratio.denominator,
                )
            ),
        )


@dataclass(frozen=True)
class ParasiticSymmetry(Intent):
    """Require wiring capacitances and resistances to match under the mirror mapping.

    `Symmetric` and `Mirrored` establish the structural correspondence.
    By default checks both C and R across the entire flattened module. `nets`
    limits comparisons to those touching the named local nets on either side.
    `exclude_capacitances` removes the named unordered net pairs' comparisons
    from this declaration only; either mirror side identifies a comparison.
    Separate declarations add intents; none subtract from another.
    """

    nets: tuple[str, ...] = ()
    capacitance: bool = True
    resistance: bool = True
    exclude_capacitances: tuple[tuple[str, str], ...] = ()

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        return (
            circuit_pb2.Intent(
                mirror_parasitics=circuit_pb2.MirrorParasitics(
                    nets=self.nets,
                    capacitance=self.capacitance,
                    resistance=self.resistance,
                    exclude_capacitances=[
                        circuit_pb2.NetPair(a=a, b=b)
                        for a, b in self.exclude_capacitances
                    ],
                )
            ),
        )


@dataclass(frozen=True)
class GroupIntent(Intent):
    """One property of a matched group. Members must be specified before use."""

    members: tuple[str, ...] = ()
    geometry: ClassVar[circuit_pb2.MatchGroup.Geometry] = (
        circuit_pb2.MatchGroup.GEOMETRY_UNSPECIFIED
    )
    electrical: ClassVar[circuit_pb2.MatchGroup.Electrical] = (
        circuit_pb2.MatchGroup.ELECTRICAL_UNSPECIFIED
    )

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        group = circuit_pb2.MatchGroup(members=self.members)
        if self.geometry:
            group.geometry.append(self.geometry)
        if self.electrical:
            group.electrical.append(self.electrical)
        return (circuit_pb2.Intent(match=group),)


@dataclass(frozen=True)
class UnitDevices(GroupIntent):
    """Require unit devices in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.UNIT_DEVICES


@dataclass(frozen=True)
class GateDirection(GroupIntent):
    """Require gate direction in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.GATE_DIRECTION


@dataclass(frozen=True)
class Proximity(GroupIntent):
    """Require distance in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.PROXIMITY


@dataclass(frozen=True)
class CurrentDirection(GroupIntent):
    """Require current direction in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.CURRENT_DIRECTION


@dataclass(frozen=True)
class Interdigitation(GroupIntent):
    """Require interdigitation in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.INTERDIGITATION


@dataclass(frozen=True)
class EndDummies(GroupIntent):
    """Require dummies in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.END_DUMMIES


@dataclass(frozen=True)
class EqualDiffusionLengths(GroupIntent):
    """Require same diffusion lengths in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.EQUAL_DIFFUSION_LENGTHS


@dataclass(frozen=True)
class EqualMetalCoverage(GroupIntent):
    """Require same metal in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.EQUAL_METAL_COVERAGE


@dataclass(frozen=True)
class CommonCentroid(GroupIntent):
    """Require common centroid in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.COMMON_CENTROID


@dataclass(frozen=True)
class EqualSecondMoments(GroupIntent):
    """Require dispersion in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.EQUAL_SECOND_MOMENTS


@dataclass(frozen=True)
class CompactPlacement(GroupIntent):
    """Require compactness in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.COMPACT_PLACEMENT


@dataclass(frozen=True)
class EqualWellEdges(GroupIntent):
    """Require same well edges in the drawn layout (see proposals/done/matching.md)."""

    geometry = circuit_pb2.MatchGroup.EQUAL_WELL_EDGES


@dataclass(frozen=True)
class NoUnrelatedConductors(GroupIntent):
    """Limit overlap by other nets' conductors above or below the members'
    gates, strips and plates to 1 % of their area. Ledare applies the check
    on both PDKs in the precise preset. See GF180MCU MP.10."""

    geometry = circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS


@dataclass(frozen=True)
class NoMimAbove(GroupIntent):
    """Keep MIM top plates clear of the members' gates. The moderate and
    precise presets apply this check. See GF180MCU G.MIM and G.MIMTM and
    proposals/done/signoff.md, step 8b-1."""

    geometry = circuit_pb2.MatchGroup.NO_MIM_ABOVE


@dataclass(frozen=True)
class NonMinimumSize(GroupIntent):
    """In the moderate and precise presets, each finger must meet the
    PDK's multiplier of its class's minimum width and length. Ledare
    uses 2 for GF180MCU MP.9 and leaves the check unverified when no
    multiplier is given. See proposals/done/signoff.md, step 8b-4."""

    geometry = circuit_pb2.MatchGroup.NON_MINIMUM_SIZE


@dataclass(frozen=True)
class SameWell(GroupIntent):
    """Keep the finger channels and resistor bodies of the group in one
    connected n-well or entirely outside n-wells. No channel or body may
    straddle a well edge. Every preset applies this check on both PDKs
    (GF180MCU MP.13). Capacitor plates are outside its scope."""

    geometry = circuit_pb2.MatchGroup.SAME_WELL


@dataclass(frozen=True)
class EqualWiring(GroupIntent):
    """Compare each member's resistance per unit to each shared net
    through its drawn metal, cuts and poly. The spread must be within
    10 % of the largest member value. Both PDKs apply Ledare's tolerance
    in the moderate and precise presets (GF180MCU MP.6)."""

    geometry = circuit_pb2.MatchGroup.EQUAL_WIRING


@dataclass(frozen=True)
class SameContactPositions(GroupIntent):
    """Every preset compares the source and drain contact distributions
    of the members per unit. It checks the counts, offsets from the
    gate-width midpoint, widest uncovered stretch and nearest and
    farthest distances to the gate. GF180MCU DFM.10 explains why
    corner contacts matter for resistance matching. The check applies
    on both PDKs to transistor contacts."""

    geometry = circuit_pb2.MatchGroup.SAME_CONTACT_POSITIONS


@dataclass(frozen=True)
class WiringDropMatch(GroupIntent):
    """Match wiring drops on shared nets at the Spec's operating point."""

    electrical = circuit_pb2.MatchGroup.WIRING_DROP_MATCH


@dataclass(frozen=True)
class EqualCouplingPerUnit(GroupIntent):
    """Match drain wiring capacitance per unit to the members' shared nets."""

    electrical = circuit_pb2.MatchGroup.EQUAL_COUPLING_PER_UNIT


# The geometric declarations, each preset's the first of them: minimal's
# five, moderate's thirteen, precise's eighteen. A schematic script's
# preset names those that it leaves out by their classes' names in snake
# case, "end_dummies", which the vocabulary of a schematic holds in this
# order, and the finish reads from it (`GROUP_WORDS`,
# ledare/schematic/words/groups.rs).
GEOMETRIC: tuple[type[GroupIntent], ...] = (
    UnitDevices,
    GateDirection,
    Proximity,
    SameWell,
    SameContactPositions,
    CurrentDirection,
    Interdigitation,
    EndDummies,
    EqualDiffusionLengths,
    EqualMetalCoverage,
    NoMimAbove,
    NonMinimumSize,
    EqualWiring,
    CommonCentroid,
    EqualSecondMoments,
    CompactPlacement,
    EqualWellEdges,
    NoUnrelatedConductors,
)


def _match(
    members: Iterable[str],
    count: int,
    electrical: Sequence[WiringDropMatch | EqualCouplingPerUnit],
    source: str,
    without: tuple[type[GroupIntent], ...] = (),
) -> tuple[Intent, ...]:
    """The preset's first `count` geometric intents, but those of
    `without`, and `electrical`, on `members`. Raises ValueError for a
    `without` that isn't a tuple, an entry of it that isn't one of the
    preset's geometric intents, by its class, and one that leaves out all
    of them."""
    if isinstance(members, str):
        raise ValueError("matching members must be a sequence of part names")
    names = tuple(members)
    preset = GEOMETRIC[:count]
    if not isinstance(without, tuple):
        raise ValueError(
            f"{source}: without= takes a tuple of intents' classes, not {spelled(without)}"
        )
    for kind in without:
        if kind not in preset:
            what = getattr(kind, "__name__", spelled(kind))
            raise ValueError(
                f"{source}: without= names {what}, which isn't one of its "
                f"geometric intents ({', '.join(k.__name__ for k in preset)})"
            )
    kept = [kind for kind in preset if kind not in without]
    if not kept:
        raise ValueError(
            f"{source}: without= leaves out every geometric intent; a group "
            "of electrical intents alone states them directly"
        )
    result: list[Intent] = [kind(names, source=source) for kind in kept]
    for item in electrical:
        if not isinstance(item, (WiringDropMatch, EqualCouplingPerUnit)):
            raise ValueError(f"{source}: electrical= needs electrical matching intents")
        if item.members and set(item.members) != set(names):
            raise ValueError(f"{source}: electrical override names a different group")
        result.append(replace(item, members=names, source=source))
    return tuple(result)


def minimal_match(
    members: Iterable[str],
    *,
    electrical: Sequence[WiringDropMatch | EqualCouplingPerUnit] = (),
    without: tuple[type[GroupIntent], ...] = (),
) -> tuple[Intent, ...]:
    """Unit devices, gate direction, proximity, the same well and the same
    contact positions, but those of `without`; no electrical checks by
    default."""
    return _match(members, 5, electrical, "minimal_match", without)


def moderate_match(
    members: Iterable[str],
    *,
    electrical: Sequence[WiringDropMatch | EqualCouplingPerUnit] = (WiringDropMatch(),),
    without: tuple[type[GroupIntent], ...] = (),
) -> tuple[Intent, ...]:
    """Moderate geometric matching, but the intents of `without`, and
    wiring drops, or the electrical override."""
    return _match(members, 13, electrical, "moderate_match", without)


def precise_match(
    members: Iterable[str],
    *,
    electrical: Sequence[WiringDropMatch | EqualCouplingPerUnit] = (
        WiringDropMatch(),
        EqualCouplingPerUnit(),
    ),
    without: tuple[type[GroupIntent], ...] = (),
) -> tuple[Intent, ...]:
    """Precise geometry, but the intents of `without`, wiring drops and
    per-unit coupling, unless overridden."""
    return _match(members, 18, electrical, "precise_match", without)


@dataclass(frozen=True)
class EffectiveIntent:
    """An expanded intent, with every declaration that contributed it."""

    category: str
    subject: tuple[str, ...]
    property: str
    sources: tuple[str, ...] = ()
    exclude_capacitances: tuple[tuple[str, str], ...] = ()


def describe(intent: circuit_pb2.Intent) -> tuple[EffectiveIntent, ...]:
    """Inspect canonical intents, without interpreting matching grades."""
    kind = intent.WhichOneof("kind")
    if kind in ("sensitive", "aggressor"):
        return (EffectiveIntent("coupling", (getattr(intent, kind).net,), kind),)
    if kind == "speed_critical":
        return (
            EffectiveIntent("speed", (intent.speed_critical.net,), "speed-critical"),
        )
    if kind == "resistance_critical":
        return (
            EffectiveIntent(
                "resistance",
                (intent.resistance_critical.net,),
                "resistance-critical",
            ),
        )
    if kind == "forward_biased":
        value = intent.forward_biased
        return (
            EffectiveIntent(
                "latch-up", (value.device,), f"forward-biased at {value.terminal}"
            ),
        )
    if kind == "aging_critical":
        return (
            EffectiveIntent("aging", (intent.aging_critical.device,), "aging-critical"),
        )
    if kind in ("symmetry", "mirrored"):
        pair = getattr(intent, kind)
        return (EffectiveIntent("structural", (pair.a, pair.b), kind),)
    if kind == "differential_pair":
        pair = intent.differential_pair
        return (EffectiveIntent("structural", (pair.a, pair.b), "differential pair"),)
    if kind == "dummy_switch":
        # Structural, as it says how two parts relate, as a pair does.
        value = intent.dummy_switch
        return (
            EffectiveIntent(
                "structural",
                (value.dummy, value.switch),
                f"dummy switch on {value.node}, {circuit_intents.ratio(value)} as wide",
            ),
        )
    if kind == "match":
        group = intent.match
        members = tuple(group.members)
        return tuple(
            [
                EffectiveIntent("geometric", members, circuit_intents.GEOMETRY[p])
                for p in group.geometry
            ]
            + [
                EffectiveIntent("electrical", members, circuit_intents.ELECTRICAL[p])
                for p in group.electrical
            ]
        )
    if kind == "mirror_parasitics":
        value = intent.mirror_parasitics
        return tuple(
            EffectiveIntent(
                "electrical",
                tuple(value.nets),
                "mirror-equivalent " + name,
                exclude_capacitances=tuple(
                    (pair.a, pair.b) for pair in value.exclude_capacitances
                )
                if name == "capacitance"
                else (),
            )
            for name, enabled in (
                ("capacitance", value.capacitance),
                ("resistance", value.resistance),
            )
            if enabled
        )
    return ()
