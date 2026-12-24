# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parts: the things that can be placed in a schematic.

A part has named terminals or ports and turns into a device or an instance of another module
once they are connected to nets. PDK devices come from a PDK's device
classes (see ledare/pdk); ideal elements, for testbenches, come from the
functions at the end of this module.
"""

from __future__ import annotations

from abc import ABC, abstractmethod
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ledare.circuit import circuit_pb2


class Part(ABC):
    """Something that can be placed in a schematic."""

    @property
    @abstractmethod
    def connections(self) -> tuple[str, ...]:
        """The names of its terminals or ports, in order."""

    @property
    def ideal(self) -> bool:
        """Whether the part may only be used in testbenches."""
        return False


class DevicePart(Part):
    """A part that becomes a single device."""

    @abstractmethod
    def device(self, name: str, nets: Mapping[str, str]) -> circuit_pb2.Device:
        """The device, connected to `nets` (its terminals' or ports' names to nets)."""


@dataclass(frozen=True)
class Mosfet(DevicePart):
    cell: str
    device_class: str
    polarity: circuit_pb2.Polarity
    finger_width_nm: int
    length_nm: int
    fingers: int = 1
    multiplier: int = 1

    @property
    def connections(self) -> tuple[str, ...]:
        return ("d", "g", "s", "b")

    def device(self, name: str, nets: Mapping[str, str]) -> circuit_pb2.Device:
        return circuit_pb2.Device(
            name=name,
            mosfet=circuit_pb2.Mosfet(
                d=nets["d"],
                g=nets["g"],
                s=nets["s"],
                b=nets["b"],
                cell=self.cell,
                device_class=self.device_class,
                polarity=self.polarity,
                finger_width_nm=self.finger_width_nm,
                length_nm=self.length_nm,
                fingers=self.fingers,
                multiplier=self.multiplier,
            ),
        )


@dataclass(frozen=True)
class PdkResistor(DevicePart):
    cell: str
    resistor_class: str
    width_nm: int
    length_nm: int
    multiplier: int = 1

    @property
    def connections(self) -> tuple[str, ...]:
        return ("a", "b", "body")

    def device(self, name: str, nets: Mapping[str, str]) -> circuit_pb2.Device:
        return circuit_pb2.Device(
            name=name,
            pdk_resistor=circuit_pb2.PdkResistor(
                a=nets["a"],
                b=nets["b"],
                body=nets["body"],
                cell=self.cell,
                device_class=self.resistor_class,
                width_nm=self.width_nm,
                length_nm=self.length_nm,
                multiplier=self.multiplier,
            ),
        )


@dataclass(frozen=True)
class PdkCapacitor(DevicePart):
    cell: str
    capacitor_class: str
    width_nm: int
    length_nm: int
    multiplier: int = 1

    @property
    def connections(self) -> tuple[str, ...]:
        return ("a", "b")

    def device(self, name: str, nets: Mapping[str, str]) -> circuit_pb2.Device:
        return circuit_pb2.Device(
            name=name,
            pdk_capacitor=circuit_pb2.PdkCapacitor(
                a=nets["a"],
                b=nets["b"],
                cell=self.cell,
                device_class=self.capacitor_class,
                width_nm=self.width_nm,
                length_nm=self.length_nm,
                multiplier=self.multiplier,
            ),
        )


@dataclass(frozen=True)
class PdkDiode(DevicePart):
    cell: str
    diode_class: str
    width_nm: int
    length_nm: int

    @property
    def connections(self) -> tuple[str, ...]:
        return ("a", "c")

    def device(self, name: str, nets: Mapping[str, str]) -> circuit_pb2.Device:
        return circuit_pb2.Device(
            name=name,
            pdk_diode=circuit_pb2.PdkDiode(
                a=nets["a"],
                c=nets["c"],
                cell=self.cell,
                device_class=self.diode_class,
                width_nm=self.width_nm,
                length_nm=self.length_nm,
            ),
        )


@dataclass(frozen=True)
class IdealPart(DevicePart):
    """An ideal element, built from a template device of the right kind."""

    template: circuit_pb2.Device
    terminals: tuple[str, ...]

    @property
    def connections(self) -> tuple[str, ...]:
        return self.terminals

    @property
    def ideal(self) -> bool:
        return True

    def device(self, name: str, nets: Mapping[str, str]) -> circuit_pb2.Device:
        result = circuit_pb2.Device()
        result.CopyFrom(self.template)
        result.name = name
        kind = result.WhichOneof("kind")
        assert kind is not None
        message = getattr(result, kind)
        for terminal in self.terminals:
            setattr(message, terminal, nets[terminal])
        return result


def resistor(ohms: float) -> IdealPart:
    """An ideal resistor with terminals a and b."""
    return IdealPart(
        circuit_pb2.Device(ideal_resistor=circuit_pb2.IdealResistor(ohms=ohms)),
        ("a", "b"),
    )


def capacitor(farads: float) -> IdealPart:
    """An ideal capacitor with terminals a and b."""
    return IdealPart(
        circuit_pb2.Device(ideal_capacitor=circuit_pb2.IdealCapacitor(farads=farads)),
        ("a", "b"),
    )


def inductor(henries: float) -> IdealPart:
    """An ideal inductor with terminals a and b."""
    return IdealPart(
        circuit_pb2.Device(ideal_inductor=circuit_pb2.IdealInductor(henries=henries)),
        ("a", "b"),
    )


def pulse(
    initial: float,
    pulsed: float,
    *,
    delay_s: float = 0,
    rise_s: float = 0,
    fall_s: float = 0,
    width_s: float = 0,
    period_s: float = 0,
) -> circuit_pb2.Pulse:
    return circuit_pb2.Pulse(
        initial=initial,
        pulsed=pulsed,
        delay_s=delay_s,
        rise_s=rise_s,
        fall_s=fall_s,
        width_s=width_s,
        period_s=period_s,
    )


def sine(
    offset: float,
    amplitude: float,
    frequency_hz: float,
    *,
    delay_s: float = 0,
    damping_per_s: float = 0,
) -> circuit_pb2.Sine:
    return circuit_pb2.Sine(
        offset=offset,
        amplitude=amplitude,
        frequency_hz=frequency_hz,
        delay_s=delay_s,
        damping_per_s=damping_per_s,
    )


def _source_value(
    dc: float,
    ac: float,
    ac_phase_degrees: float,
    transient: circuit_pb2.Pulse
    | circuit_pb2.Sine
    | Sequence[tuple[float, float]]
    | None,
) -> circuit_pb2.SourceValue:
    value = circuit_pb2.SourceValue(
        dc=dc, ac_magnitude=ac, ac_phase_degrees=ac_phase_degrees
    )
    if isinstance(transient, circuit_pb2.Pulse):
        value.pulse.CopyFrom(transient)
    elif isinstance(transient, circuit_pb2.Sine):
        value.sine.CopyFrom(transient)
    elif transient is not None:
        for time_s, level in transient:
            value.pwl.points.add(time_s=time_s, value=level)
    return value


def vsource(
    dc: float = 0,
    *,
    ac: float = 0,
    ac_phase_degrees: float = 0,
    transient: circuit_pb2.Pulse
    | circuit_pb2.Sine
    | Sequence[tuple[float, float]]
    | None = None,
) -> IdealPart:
    """An ideal voltage source with terminals p and n.

    `transient` is a pulse(), a sine(), or piecewise linear (time, volts)
    points.
    """
    value = _source_value(dc, ac, ac_phase_degrees, transient)
    return IdealPart(
        circuit_pb2.Device(voltage_source=circuit_pb2.VoltageSource(value=value)),
        ("p", "n"),
    )


def isource(
    dc: float = 0,
    *,
    ac: float = 0,
    ac_phase_degrees: float = 0,
    transient: circuit_pb2.Pulse
    | circuit_pb2.Sine
    | Sequence[tuple[float, float]]
    | None = None,
) -> IdealPart:
    """An ideal current source with terminals p and n. As in SPICE, the current
    flows from p through the source to n."""
    value = _source_value(dc, ac, ac_phase_degrees, transient)
    return IdealPart(
        circuit_pb2.Device(current_source=circuit_pb2.CurrentSource(value=value)),
        ("p", "n"),
    )


def vcvs(gain: float) -> IdealPart:
    """v(p, n) = gain * v(cp, cn)."""
    return IdealPart(
        circuit_pb2.Device(vcvs=circuit_pb2.Vcvs(gain=gain)), ("p", "n", "cp", "cn")
    )


def vccs(siemens: float) -> IdealPart:
    """A current of siemens * v(cp, cn) flows from p through the source to n."""
    return IdealPart(
        circuit_pb2.Device(vccs=circuit_pb2.Vccs(siemens=siemens)),
        ("p", "n", "cp", "cn"),
    )
