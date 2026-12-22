# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the symmetry check holds, and the Python that its planner and its
readings ask of a block.

The check's comparisons are its crate's, `signoff_symmetry`'s: of the pairs
(compare.rs) and of the matched groups (groups.rs), which its program runs
(symmetry_report.rs), and which the calibration's planner runs in process
to find what they use (ledare/signoff/measure/symmetry_plan.rs). This
module keeps what the check's Python asks of a block: whether its top module has pairs (`symmetric`); whether
its groups need an operating point or their units' spread
(`needs_operating_point`, `needs_units`); a passive's unit (`unit_of`);
the operating point and units that the program's calibration is answered
by (`OperatingPoint`, `PassiveUnit`); why a group's drops aren't checked
(`NO_SPEC`, `UNMEASURED`, `refused`); and the class that the program raises
its networks' refusals as (`MirrorError`). What the check holds:

Structural intents declare which parts are each other's mirror image
(`Symmetric`), which maps each net to its mirror image (see
ledare/circuit/symmetry.py). A symmetric circuit only behaves
symmetrically if its layout is symmetric too: in the StrongARM, 1.7 fF more
on one internal node than on the other gave a 19 mV offset. A circuit that
isn't symmetric may declare mirrored pairs instead (`Mirrored`), which
its layout mirrors to match them, as a five-transistor OTA's input pair and
load; they map the nets that have a mirror image when they are pairs
(`symmetry.partial`): the OTA's inputs, but not its load's drains.
`ParasiticSymmetry` separately requests C and/or R equality, optionally scoped
to named nets. The pairs' comparison, the check's crate's (compare.rs), checks
only those explicit electrical intents through the structural map:

* each net's capacitance to every other net (and to the substrate) must be
  that of its mirror image to the other's mirror image;
* the resistances in each net's network, between the terminals of its
  devices and its pin, must be those between the mirror images of the
  terminals in its mirror image's network. A terminal is a schematic device's
  (`M1.d`), of MOSFETs in parallel the one whose finger holds its card's
  point, so that two halves in parallel are compared with each other, and
  without that evidence the report is refused; the copies of a device with
  multipliers have one each, so their
  resistances are compared as sorted lists. A part's two ends (a MOSFET's
  source and drain) are compared as one, as the mirror image of one may be
  the other: a switch between the two sides is its own mirror image.

A pin is compared only on nets whose mirror image is another net: a pin of a
net on the axis, such as the clock, is on one side, where a parent block
connects it. The bulk terminals of MOSFETs and the bodies of resistors are
left out of resistances: no current flows through them but what charges
their capacitances to the substrate, which count in their nets' capacitances
to the substrate's net, compared where a net's image is another net. Nets that the mirrored pairs give no mirror image
are listed, and left out, both their resistances and their capacitances;
but where a module has symmetric pairs too, those pairs are a symmetry by
themselves, with the mirrored parts their own mirror images, and such nets
are compared through it: the tail of a symmetric differential pair, fed by
a current mirror that the layout mirrors to match it, whose diode is on one
side.

Magic's extraction of a symmetric layout is not exactly symmetric, so values
may differ by the tolerances in compare.rs. In the StrongARM's first
layout,
capacitances differed by at most 0.6 % (GF180MCU) and 1.1 % (SKY130), and
resistances by 2 % (0.65 ohms on the tail, GF180MCU) and 1.3 % (19 of 1500
ohms on vdd, SKY130).
The capacitance tolerance still finds the 0.3 fF (2.5 %) by which a shared
tie ring made the StrongARM's outputs differ.

Matched groups of MOSFETs (matching presets in `intents=`) are compared too, member with
member, by the explicit electrical intents, also in a module without
pairs (groups.rs), on the nets that the members share: every
member's gate, and one of every member's source and drain.

* The same drops (moderate and precise): each member's mean, over its
  copies in the extracted netlist (a finger each), of the potential of its
  terminal on the net, with each device's current at the block's
  operating point flowing into the net at its terminals and out at the
  net's pin, which stands in for where a parent connects it (on a net
  without a pin, the currents add up to zero, and any node will do). Two
  members of n_a and n_b unit fingers may differ by a tenth of the random
  spread of their gate voltages' difference, sigma * sqrt((1 / n_a + 1 /
  n_b) / 2) / 10, where sigma is that of two units at the members' current
  per finger, from a Monte Carlo (the calibration,
  ledare/signoff/measure/symmetry_plan.rs): an offset a
  tenth of the random one widens the spread by half a percent. A limit in
  ohms, as the pairs', would fail a mirror at microamperes a finger for
  microvolts, and pass one at a milliampere for millivolts. Every two
  members are compared, also two that are each other's mirror image: the
  net that they share is then its own image, whose pin the pairs leave
  out, so they never compare the members' drops to it (an OTA load's
  sources' to the supply's pin). Of members in parallel on the same nets,
  each card is the device's whose finger in the layout's cells holds the
  card's point, or a dummy's, which is no member's, and takes its own
  device's current per finger, as does every MOSFET in parallel on the
  net, a member or not: where that evidence is missing (a card without a
  point, cells not given), the drops are unchecked, with why, and where it
  contradicts itself, or such a MOSFET has no card, the report is refused.
* The same coupling (precise): the drain's capacitance to the net of each
  electrical element, the members whose drains are on one net, per unit
  finger of all of them ("{M1+M2}" in the report), within the
  capacitances' tolerance: members in parallel are compared as one, and
  never with each other. A MOSFET outside the group in parallel with a
  member of an element leaves the coupling unchecked, with why, as the
  capacitance is its too, and a group of one element has nothing to
  compare. A member whose
  drain is on a net that the members share is left out: a diode's is on
  the gates' net, whose capacitance is every member's gate's. Two members
  that are each other's mirror image are left to the pairs, which compare
  the capacitance between their drains' nets and the net with the same
  tolerance, unless the mirrored pairs give one of those nets no mirror
  image (an OTA load's gates' net).

Groups of resistors and of capacitors are compared by the same rules, each
member by its own ends, as a passive's value is set by the voltage across
it, and each to a tenth of the random spread of two units' relative
difference, from a Monte Carlo of two units of the members' cell and size
(the calibration's), with Ledare's estimates of a mismatch that the
models don't draw:

* The same drops: the share of each member's voltage that its wiring
  takes at the operating point, (p_a - p_b) / (V_a - V_b), where V is its
  ends' nets' voltage and p its ends' mean potential over its units in
  the extracted netlist, from the net's pin; on a net without one, from
  the mean of what else connects to it, as a pin stands in for what a
  parent connects (a gate that a divider's junction biases), and only on
  a net of nothing but the group's ends from the mean of those, as the
  wire between two units in series is then both's. Two members of n_a
  and n_b units may differ by sigma * sqrt((1 / n_a + 1 / n_b) / 2) / 10:
  a divider's legs are then off by a tenth of their random error, a
  resistor whose wiring carries other devices' currents too, as a load on
  a supply's strap, by as much. A member whose ends are less than 1 mV
  apart is off: the share is of nothing. A member's units are its own
  cards: of members in parallel on the same nets, of one size and, of
  capacitors, plates the same way round, each card the member whose
  strip or plate in the layout's cells holds the card's point, while each
  card's current is an equal share of its pool's. Where that evidence is
  missing (a card without a point, cells not given, a cell drawn before
  the record), the drops alone are unchecked, with why; where it
  contradicts itself, the report is refused.
* The same coupling: the capacitance per unit of each electrical element's
  end that isn't on a net that the members share to the net, which is in
  parallel with a capacitor: an element is the members on the same two
  nets, whatever their way round or body, as the capacitance between the
  nets is of all their units at once, its units their multipliers summed
  ("{C7_0+C7_2}" in the report, a label, never a listing's key), so that a
  bit split into two members compares as the bit unsplit; a member alone
  is its own element. Two capacitors' elements may differ by a tenth of
  the random spread of two units, in farads (the unit's capacitance times
  it), so that a DAC's bits' weights are off by a tenth of their random
  error; two resistors' by the capacitances' tolerance, as a resistor's
  mismatch is of its resistance. Two elements whose members are each
  other's mirror images, one each, are left to the pairs only where the
  pairs' tolerance, of their whole capacitances, holds them as close per
  unit: a capacitor's limit may be stricter; and two elements of several
  members only where the pairs compare the two capacitances, which a card
  of either in the extracted netlist and no exclusion ask for. A group
  whose members share no net, as capacitors in series, or that is one
  element, has nothing to compare, and asks for no units' spread. A device
  of the same kind as the members on a compared pair of nets, outside the
  group, of any cell, size or way round, or a placed block's, leaves the
  coupling unchecked, with why, as the capacitance is of its units too,
  before the units' spread is asked for.

Groups of instances aren't compared yet: the report says why
(`GroupParasitics.not_checked`), and the symmetry test fails each such group
unless the target's exceptions file lists the group alone under `symmetry`,
its members joined by "+" in any order, with why.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from typing import Literal, assert_never

from ledare.circuit import circuit_pb2, symmetry
from ledare.circuit import devices as circuit_devices

# The parasitic rules of matched groups, which the symmetry test's verdict
# shares (mirror_rules.py).
from ledare.signoff.symmetry.mirror_rules import DROPS, RULES


class MirrorError(ValueError):
    """An extracted netlist can't be compared with its mirror image: the
    class that the check's program raises its networks' refusals as
    (networks.rs's `MIRROR_ERROR`), which a sweep and the tests raise
    again (programs.py)."""


# Why a group's drops aren't checked without an operating point: the block
# has no spec, its spec refuses DC states (`refused`), or it declares them
# and none was measured, which the symmetry test and the sweep never do
# (see `operating_point.unchecked_drops`, which chooses among them).
NO_SPEC = "the block has no spec, which would declare its DC states"
UNMEASURED = "the block's spec declares DC states, but none was measured"


def refused(reason: str) -> str:
    """Why a group's drops aren't checked when the block's spec refuses DC
    states, `no_operating_point=reason`."""
    return f"the block's spec refuses DC states: {reason}"


@dataclass(frozen=True)
class OperatingPoint:
    """What the drops of matched groups are computed with: each device's
    current at the block's operating point, and the random spread of two
    units' gate voltages (the calibration's,
    ledare/signoff/measure/symmetry_plan.rs)."""

    # The current into each terminal of each device, in amperes, by the
    # device's name in the flat netlist (see `names.inside`) and terminal:
    # "d", "g", "s" and "b" of a MOSFET, "a", "b" and "body" of a resistor.
    currents: Mapping[str, Mapping[str, float]]
    # The standard deviation, in volts, of the difference of the gate
    # voltages of two units, each a finger of the given MOSFET's cell,
    # finger width and length, diode-connected and carrying the given
    # amperes: the lower 95 % bound of its Monte Carlo samples' estimate
    # (`spec.sigma`), 0.90 times it of 100 samples, so that a high draw
    # doesn't loosen the drops' limit.
    unit_sigma: Callable[[circuit_pb2.Mosfet, float], float]
    # The voltage of each terminal of each device, in volts, as `currents`
    # gives their currents, which the drops of resistors and capacitors are
    # a share of; empty where no group of them asks for the drops.
    voltages: Mapping[str, Mapping[str, float]] = field(default_factory=dict)


@dataclass(frozen=True)
class PassiveUnit:
    """What a group of resistors or capacitors is compared with: the random
    spread of two of its units (the calibration's,
    ledare/signoff/measure/symmetry_plan.rs)."""

    # The standard deviation of the relative difference of two units'
    # values, each of the members' cell and size, of multiplier 1, over 100
    # Monte Carlo samples of mismatch at the nominal condition: the lower
    # 95 % bound of its estimate, as `OperatingPoint.unit_sigma`'s.
    spread: float
    # A unit's value, the samples' mean: ohms or farads.
    value: float
    # Where the spread rests on a mismatch of Ledare's choosing, in its
    # words, "with Ledare's estimated resistor mismatch"; empty where it
    # rests on the PDK's models alone.
    resting: str = ""


def groups(package: circuit_pb2.Package) -> list[circuit_pb2.MatchGroup]:
    """The matched groups of `package`'s top module."""
    return [
        intent.match
        for intent in _top(package).netlist.intents
        if intent.WhichOneof("kind") == "match"
    ]


# The kinds of device whose groups the symmetry test compares.
_Compared = Literal["mosfet", "pdk_resistor", "pdk_capacitor"]


def _members(
    group: circuit_pb2.MatchGroup, devices: Mapping[str, circuit_pb2.Device]
) -> tuple[_Compared, list[circuit_pb2.Device]] | None:
    """The kind of `group`'s members and the members, if they are devices
    of a kind that the symmetry test compares: MOSFETs, resistors or
    capacitors (validation gives a group members of one kind)."""
    members = [devices.get(member) for member in group.members]
    found = [m for m in members if m is not None]
    if len(found) != len(members) or not found:
        return None
    kind = circuit_devices.which(found[0])
    match kind:
        case "mosfet" | "pdk_resistor" | "pdk_capacitor":
            if all(circuit_devices.which(m) == kind for m in found):
                return kind, found
            return None
        case (
            "pdk_diode"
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
            return None
        case _:
            assert_never(kind)


def needs_operating_point(package: circuit_pb2.Package) -> bool:
    """Whether a matched group of `package`'s top module asks for the same
    drops, which are computed at the block's operating point: a group of
    MOSFETs, resistors or capacitors with an explicit WiringDropMatch
    intent."""
    devices = {d.name: d for d in _top(package).netlist.devices}
    return any(
        RULES[DROPS] in group.electrical and _members(group, devices) is not None
        for group in groups(package)
    )


def needs_units(package: circuit_pb2.Package) -> bool:
    """Whether a matched group of `package`'s top module may need the
    spread of two of its units (`PassiveUnit`): a group of resistors or
    capacitors that asks for the same drops, or of capacitors for the same
    coupling. Which units it needs, the comparison finds
    (symmetry_plan.rs, of report.rs's `plan_calibrations`)."""
    devices = {d.name: d for d in _top(package).netlist.devices}
    for group in groups(package):
        found = _members(group, devices)
        if found is None:
            continue
        kind, _ = found
        match kind:
            case "pdk_resistor":
                if RULES[DROPS] in group.electrical:
                    return True
            case "pdk_capacitor":
                if group.electrical:
                    return True
            case (
                "mosfet"
                | "pdk_diode"
                | "ideal_resistor"
                | "ideal_capacitor"
                | "ideal_inductor"
                | "voltage_source"
                | "current_source"
                | "vcvs"
                | "vccs"
                | "switch"
            ):
                pass
            case _:
                assert_never(kind)
    return False


def unit_of(member: circuit_pb2.Device) -> circuit_pb2.Device:
    """A unit of `member`, a resistor or a capacitor: the same cell and
    size, of multiplier 1, by the name "unit"."""
    unit = circuit_pb2.Device()
    unit.CopyFrom(member)
    unit.name = "unit"
    passive = getattr(unit, circuit_devices.kind(unit))
    passive.multiplier = 1
    for terminal in circuit_devices.KINDS[circuit_devices.kind(unit)].terminals:
        setattr(passive, terminal, "")
    return unit


def _top(package: circuit_pb2.Package) -> circuit_pb2.Module:
    return next(m for m in package.modules if m.name == package.top)


def symmetric(package: circuit_pb2.Package) -> bool:
    """Whether `package`'s top module has symmetric or mirrored pairs, whose
    mirror images to compare. (A block inside it with pairs of its own is
    checked by its own test: a module without pairs needn't use it
    symmetrically.)"""
    top = _top(package)
    return bool(symmetry.pairs(top) or symmetry.mirrored(top))
