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

from ledare import parameters_pb2, units
from ledare.circuit import circuit_pb2
from ledare.circuit import intents as circuit_intents


@dataclass(frozen=True)
class Intent:
    """What must hold, or a net classification, independent of technique."""

    source: str = field(default="", kw_only=True, compare=False, repr=False)

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        raise NotImplementedError


@dataclass(frozen=True)
class Sensitive(Intent):
    """Select a net as a victim for Spec.coupling; its Spec supplies any limit."""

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
    """A net whose edges the block's use needs fast, as a comparator's
    clock, which the block's README, spec or requirements say: the
    speed-critical fanout check holds the devices whose gates it drives,
    its own and its placed blocks', to the PDK's figure (GF180MCU's 14.1.4.1
    c, "In the event of high fanout (>10), speed-critical circuits should
    preferably be partitioned"; ledare/signoff/
    speed_critical_fanout/speed_critical_fanout.py)."""

    net: str

    def expand(self) -> tuple[circuit_pb2.Intent, ...]:
        return (
            circuit_pb2.Intent(speed_critical=circuit_pb2.SpeedCritical(net=self.net)),
        )


@dataclass(frozen=True)
class ResistanceCritical(Intent):
    """A net whose cuts' resistance the block's use needs to vary little,
    as a sense resistor's, a reference's or a degeneration's, which the
    block's README, spec or requirements say: every transistor whose
    source or drain, and every PDK resistor one of whose ends, is on it,
    has its cuts drawn and held as a matched device's, by the PDK's figure
    for them (GF180MCU's CO.6iii, "Minimum Metal1 overlap of contact on
    all sides for minimum contact resistance variation", and Vn.3iii and
    Vn.4iii of the first Via1s; SKY130's TCONOVLP). Not a supply or ground,
    whose every device would be; a placed block's devices are its own
    statement's."""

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
    around its row (`ring`), as GF180MCU's 14.3 asks of a diffusion
    "expected to be forward biased", and the voltage check holds the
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
    """A MOSFET of the module whose linear-region drive current or
    transconductance the block's use needs stable, which the block's
    README, spec or parameters say: the hot carrier check holds it, where
    it is at its class's least length, to the figures of a high V_DS
    (GF180MCU's 14.1.4.1 b, longer channels "For applications where
    stability of linear region drive current or Tran conductance of an
    NMOSFET is critical and the very same NMOSFET is subjected to high
    drain-to-source voltage"; ledare/signoff/hot_carriers/hot_carriers.py)."""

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
    takes other devices' charge. `dummy_switch_size` gives the dummy's
    size from the switch's.

    Validation holds the nets, the clocks and the width
    (circuit/validate.py), and `Layout.finish` the dummy beside its
    switch, from the drawn cell (`stray_dummy_switches` in
    layout/techniques.py). It is no row's dummy (`row(..., dummies=n)`),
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
                f"{self.dummy}'s ratio is {ratio!r}: a dummy switch's ratio is an "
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


def dummy_switch_size(
    switch: parameters_pb2.MosfetSize, ratio: Fraction
) -> parameters_pb2.MosfetSize:
    """The size of a dummy switch `ratio` as wide as a switch of size
    `switch` (`DummySwitch`), at its length and multiplier: `ratio` times
    its fingers, as wide as the switch's, where that is a whole number, so
    that the two share their diffusion at one width; else as many fingers
    as the switch's, each `ratio` as wide. The PDK holds the size to its
    grid and its least width, as any other (`DeviceClass.nmos_of`).

    Raises ValueError for a ratio that isn't positive, a switch whose
    fingers aren't, or fingers that would be no whole number of nanometres
    wide.

    A schematic's word in Rust computes it too, `dummy_switch_size` of the
    crate `schematic_words` (ledare/schematic/words/), which a test holds
    to this, its results and its refusals' words: a change here is made
    there too."""
    if isinstance(ratio, bool) or not isinstance(ratio, (Fraction, int)):
        raise ValueError(f"a dummy switch's ratio is a Fraction, not {ratio!r}")
    if ratio <= 0:
        raise ValueError(f"a dummy switch's ratio is positive, not {ratio}")
    if switch.fingers <= 0:
        raise ValueError(f"the switch's fingers are positive, not {switch.fingers}")
    width = units.length_nm(switch.w)
    finger = Fraction(width, switch.fingers)
    fingers = switch.fingers * Fraction(ratio)
    if fingers.denominator != 1:
        fingers = Fraction(switch.fingers)
        finger *= ratio
    if finger.denominator != 1:
        raise ValueError(
            f"a dummy switch {ratio} as wide as {switch.fingers} fingers {width} nm "
            f"wide in all would have fingers {float(finger):g} nm wide, no whole "
            "number of nanometres"
        )
    size = parameters_pb2.MosfetSize()
    size.CopyFrom(switch)
    size.w.CopyFrom(units.nm(int(finger * fingers)))
    size.fingers = int(fingers)
    return size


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
    """Require no other net's conductor, metal, poly or diffusion, over or
    under the members' gates, strips and plates in the drawn layout, but 1 %
    of their area: GF180MCU's MP.10, "There shall not be any unrelated ...
    conductors (metal, poly or salicided diffusion), over or under the
    matched pair devices", held on every PDK. Precise matching asks for
    it."""

    geometry = circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS


@dataclass(frozen=True)
class NoMimAbove(GroupIntent):
    """Require no MIM capacitor's top plate over the members' gates in the drawn
    layout: GF180MCU's G.MIM and G.MIMTM, "There cannot be any sensitive
    matching analog circuitry underneath MIM" (proposals/done/signoff.md, step
    8b-1). Moderate and precise matching ask for it."""

    geometry = circuit_pb2.MatchGroup.NO_MIM_ABOVE


@dataclass(frozen=True)
class NonMinimumSize(GroupIntent):
    """Require every finger of every member at least a multiple of its device
    class's least width and length, which the PDK's sign-off file states:
    GF180MCU's MP.9, "Do not use smallest design rule lines and widths.
    Minimum device dimensions (L and W) used for matched pair shall be 2 or
    3X to the minimum design rules in that technology for those devices",
    twice; a PDK that states none, as SKY130, has it unchecked
    (proposals/done/signoff.md, step 8b-4). Moderate and precise matching ask
    for it."""

    geometry = circuit_pb2.MatchGroup.NON_MINIMUM_SIZE


@dataclass(frozen=True)
class SameWell(GroupIntent):
    """Require every finger's channel and every resistor strip's body of
    every member in one connected n-well, or every one in none, none
    across a well's edge, in the drawn layout: GF180MCU's MP.13, "Matched
    pair devices shall have same well (either both Nwell or both Pwell)
    underneath", read as one well of whichever kind, held on every PDK.
    It doesn't apply to a capacitor's plates. Every preset asks for it."""

    geometry = circuit_pb2.MatchGroup.SAME_WELL


@dataclass(frozen=True)
class EqualWiring(GroupIntent):
    """Require each member's wiring, per unit, to each net that the
    members share to be alike in the drawn layout: its metal's, cuts' and
    poly's resistance to the net's node, from their widths and lengths,
    within 10 % of the largest member's, a tolerance of Ledare's own:
    GF180MCU's MP.6, "Metal connection width and lengths to each identical
    node of the matched pair shall be similar", held on every PDK. Moderate
    and precise matching ask for it."""

    geometry = circuit_pb2.MatchGroup.EQUAL_WIRING


@dataclass(frozen=True)
class SameContactPositions(GroupIntent):
    """Require every member's contacts to stand alike in its sources, and
    in its drains, in the drawn layout: their number, their offsets from
    the middle of each gate's width, the widest stretches along it without
    one and the nearest and farthest ones' distances from the gate,
    compared per unit. GF180MCU's DFM.10 says of
    identical devices that one with a contact at its diffusion's corner
    "will have higher drain resistance", so that it matches the others
    worse; held on every PDK. It doesn't apply to a resistor's strips or
    a capacitor's plates. Every preset asks for it."""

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
            f"{source}: without= takes a tuple of intents' classes, not {without!r}"
        )
    for kind in without:
        if kind not in preset:
            what = getattr(kind, "__name__", repr(kind))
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
