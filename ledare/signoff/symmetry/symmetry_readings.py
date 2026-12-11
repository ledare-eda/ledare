# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the symmetry check reads of the block's spec, of its extracted
netlist and of its pool, the calibration, its readings (symmetry_readings.proto's
`SymmetryReadings`), which it reads in place of them
(proposals/layout_in_rust.md, step 16c): from the file that the pool's
readings action writes (`SymmetryReadings.read`; read.rs), or as a sweep or
a test builds them in process (`in_process`), the operating point and the
units then of their callables. What the spec says of its typical DC state
(`typical_state`, `no_operating_point`) and why the drops go unchecked
without one (`without`); the extracted netlist, as the extraction's typed
result records Magic's (`netlist_of`); and what the calibration was reduced
to (`calibrated`), as the
operating point and the units that the check's program asks for
(`operating`, `units`). How each part is written from the Python values is
here too (`netlist_of`, `calibration_part`), so that a file and an
in-process reading are one encoding. It holds no bench, which the
report's program then needn't load."""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.signoff.symmetry import mirror
from ledare.signoff.symmetry.symmetry_readings_pb2 import SymmetryReadings as Message
from ledare.spec.spec import Spec, no_operating_point_reason, typical_state

# The spread of two of a passive group's units, by device, as the check's
# program asks for it.
Units = Callable[[circuit_pb2.Device], mirror.PassiveUnit]


def drops_unchecked(spec: bool, no_operating_point: str | None) -> str:
    """Why the drops of a block's matched groups go unchecked where no
    operating point was measured, as the check's program reads it of the
    readings: the block has no spec (`spec` false), its spec refuses DC states, for
    `no_operating_point`, or it declares them and none was measured
    (calibration.rs's `drops_unchecked`, in Rust)."""
    if not spec:
        return mirror.NO_SPEC
    if no_operating_point is None:
        return mirror.UNMEASURED
    return mirror.refused(no_operating_point)


@dataclass(frozen=True)
class Calibration:
    """What the calibration's measurement is reduced to, as its readings
    record it: whether the typical DC state was measured
    (`has_operating_point`), each device's current into each terminal and
    each terminal's voltage there, each MOSFET unit's spread, by its
    serialization and its current, and each passive unit's, by its
    device's serialization."""

    has_operating_point: bool
    currents: Mapping[str, Mapping[str, float]]
    voltages: Mapping[str, Mapping[str, float]]
    sigmas: Mapping[tuple[bytes, float], float]
    units: Mapping[bytes, mirror.PassiveUnit]


def operating_of(found: Calibration) -> mirror.OperatingPoint | None:
    """`found`'s operating point, of the typical DC state, its MOSFET units'
    spreads looked up by unit and current; None where it wasn't
    measured."""
    if not found.has_operating_point:
        return None

    def lower(unit: circuit_pb2.Mosfet, amperes: float) -> float:
        return found.sigmas[unit.SerializeToString(deterministic=True), amperes]

    return mirror.OperatingPoint(
        {device: dict(terminals) for device, terminals in found.currents.items()},
        lower,
        {device: dict(terminals) for device, terminals in found.voltages.items()},
    )


def units_of(found: Calibration) -> Units:
    """`found`'s passive units' spreads, looked up by device. Raises
    ValueError for a device whose units it didn't calibrate."""

    def unit_spread(unit: circuit_pb2.Device) -> mirror.PassiveUnit:
        key = unit.SerializeToString(deterministic=True)
        if key not in found.units:
            raise ValueError(f"the calibration has no units of {unit.name}")
        return found.units[key]

    return unit_spread


def netlist_of(extraction: extraction_pb2.Extraction) -> Message.Netlist:
    """The netlist of `extraction`, an extraction's typed result, as the
    readings record it, Magic's as the extraction's card writer gives it
    (ledare/circuit/extraction_cards.rs's `spice`, which the readings' action
    records, signoff/measure/symmetry_plan.rs's `netlist_part`): the marks of
    its fields and Magic's comment lines before its `.subckt` card, its
    pins and the lines of that card, each card with its words, the number of
    its line in the text and its end comment, and the comment lines between
    them, and its `.ends` card and the lines after it."""
    marks = [f"* ledare: extracted from the GDS with sha256 {extraction.gds_sha256}"]
    marks += [
        f"* ledare: not named as the schematic: {line}"
        for line in extraction.naming_problem.splitlines()
    ]
    marks += [
        f"* ledare: device {point.device} at {point.x_nm} {point.y_nm}"
        for point in extraction.points
    ]
    if extraction.HasField("estimated_squares"):
        squares = extraction.estimated_squares
        marks.append(
            f"* ledare: estimated squares {squares.estimated} of "
            f"{squares.transistors}, at most {squares.ohms:.6g} ohms a terminal"
        )
    own = extraction.own_fill
    marks.append(
        f"* ledare: own fill {own.squares} squares, {own.stated_exclusions} "
        "stated exclusions"
    )
    text = extraction.text
    found = Message.Netlist(
        head=[*marks, *text.head],
        subckt=extraction.subcircuit,
        pins=text.pins,
        widths=text.widths,
        ends=text.ends,
        tail=text.tail,
    )
    first = len(found.head) + len(text.widths) + 1
    for index, card in enumerate(extraction.cards):
        element = card.WhichOneof("element")
        if element == "comment":
            found.body.add(comment=card.comment)
            continue
        if element == "device":
            words = [
                card.name,
                *card.device.nets,
                card.device.cell,
                *(f"{p.name}={p.value}" for p in card.device.parameters),
            ]
        else:
            parasitic = getattr(card, element)
            words = [card.name, *parasitic.nets, parasitic.value]
        found.body.add(
            card=Message.Card(words=words, line=first + index, comment=card.end_comment)
        )
    return found


def _terminals(
    values: Mapping[str, Mapping[str, float]],
) -> list[Message.Terminals]:
    """`values` as the readings record them, by device and then terminal,
    each sorted by name: the calibration reads them of a plan's maps
    (`CalibrationPlan.currents`), whose order is protobuf's in each process,
    and the readings must be the same bytes of the same calibration in
    every process. A reader looks each value up by name, so that the order
    is the readings' alone."""
    return [
        Message.Terminals(
            device=device,
            terminals=sorted(values[device]),
            values=[values[device][name] for name in sorted(values[device])],
        )
        for device in sorted(values)
    ]


def _mapping(found: Any) -> dict[str, dict[str, float]]:
    return {
        item.device: dict(zip(item.terminals, item.values, strict=True))
        for item in found
    }


def calibration_part(found: Calibration, into: Message) -> None:
    """Records `found` in `into`, as the readings record it."""
    into.calibrated = True
    into.has_operating_point = found.has_operating_point
    into.currents.extend(_terminals(found.currents))
    into.voltages.extend(_terminals(found.voltages))
    for (unit, amperes), sigma in found.sigmas.items():
        into.sigmas.add(unit=unit, amperes=amperes, sigma=sigma)
    for device, passive in found.units.items():
        into.units.add(
            device=device,
            spread=passive.spread,
            value=passive.value,
            resting=passive.resting,
        )


def declared_part(spec_class: type[Spec] | None, into: Message) -> None:
    """Records in `into` what `spec_class`, the block's spec's class (None
    for a block without one), says of its typical DC state."""
    into.spec = spec_class is not None
    if spec_class is None:
        return
    state = typical_state(spec_class)
    if state is not None:
        into.typical_state = state.name
    reason = no_operating_point_reason(spec_class)
    if reason is not None:
        into.no_operating_point = reason


class SymmetryReadings:
    """The symmetry check's readings, `message`, as the readings action
    wrote them, or, given `operating` and `units`, as a sweep or a test
    builds them in process, whose operating point and units are those,
    simulated where the check's program asks for them."""

    def __init__(
        self,
        message: Message,
        operating: mirror.OperatingPoint | None = None,
        units: Units | None = None,
        in_process: bool = False,
    ) -> None:
        self.message = message
        self._in_process = in_process
        self._operating = operating
        self._units = units

    @staticmethod
    def read(path: Path) -> SymmetryReadings:
        """The readings in the file at `path`, as the action wrote them."""
        return SymmetryReadings(Message.FromString(path.read_bytes()))

    @property
    def given(self) -> bool:
        """Whether the block has a spec."""
        return self.message.spec

    @property
    def typical_state(self) -> str | None:
        """The typical DC state that the spec declares, by its method's
        name; None where it declares none."""
        found = self.message
        return found.typical_state if found.HasField("typical_state") else None

    @property
    def no_operating_point(self) -> str | None:
        """Why the spec declares no DC state (`no_operating_point_reason`)."""
        found = self.message
        return (
            found.no_operating_point if found.HasField("no_operating_point") else None
        )

    @property
    def without(self) -> str:
        """Why the drops go unchecked where no operating point was measured
        (`drops_unchecked`)."""
        return drops_unchecked(self.given, self.no_operating_point)

    @property
    def netlist(self) -> Message.Netlist:
        """The extracted netlist, as the readings record it (`netlist_of`)."""
        return self.message.netlist

    def _calibration(self) -> Calibration | None:
        """The calibration that the readings record; None where none was
        measured. Raises RuntimeError where its simulation failed
        (`failed`), as signoff/symmetry/calibration.rs's `calibrated`
        does."""
        found = self.message
        if found.failed:
            raise RuntimeError(
                f"the symmetry check's calibration failed: {found.failed}"
            )
        if not found.calibrated:
            return None
        return Calibration(
            found.has_operating_point,
            _mapping(found.currents),
            _mapping(found.voltages),
            {(item.unit, item.amperes): item.sigma for item in found.sigmas},
            {
                item.device: mirror.PassiveUnit(item.spread, item.value, item.resting)
                for item in found.units
            },
        )

    @property
    def operating(self) -> mirror.OperatingPoint | None:
        """The operating point at which the drops are compared: of the
        calibration, or, in process, the one given; None where none was
        measured."""
        if self._in_process:
            return self._operating
        calibration = self._calibration()
        return operating_of(calibration) if calibration is not None else None

    @property
    def units(self) -> Units | None:
        """The passive units' spreads: of the calibration, or, in process,
        those given; None where none were calibrated."""
        if self._in_process:
            return self._units
        calibration = self._calibration()
        return units_of(calibration) if calibration is not None else None


def in_process(
    extraction: extraction_pb2.Extraction,
    spec_class: type[Spec] | None,
    operating: mirror.OperatingPoint | None,
    units: Units | None,
) -> SymmetryReadings:
    """The symmetry check's readings as a sweep or a test builds them, of
    `extraction`, the extraction's typed result, and `spec_class`, the
    block's spec's class, by the functions that the readings action writes
    them by, their operating point and units `operating` and `units`."""
    found = Message(netlist=netlist_of(extraction))
    declared_part(spec_class, found)
    return SymmetryReadings(found, operating, units, in_process=True)
