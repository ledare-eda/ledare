"""Uniform access to the terminals of devices of every kind."""

from __future__ import annotations

from ic.ledare.circuit import circuit_pb2

# Terminal field names per device kind, in SPICE pin order.
_TERMINALS: dict[str, tuple[str, ...]] = {
    "mosfet": ("d", "g", "s", "b"),
    "pdk_resistor": ("a", "b", "body"),
    "pdk_capacitor": ("a", "b"),
    "pdk_diode": ("a", "c"),
    "ideal_resistor": ("a", "b"),
    "ideal_capacitor": ("a", "b"),
    "ideal_inductor": ("a", "b"),
    "voltage_source": ("p", "n"),
    "current_source": ("p", "n"),
    "vcvs": ("p", "n", "cp", "cn"),
    "vccs": ("p", "n", "cp", "cn"),
}

IDEAL_KINDS = frozenset(
    {
        "ideal_resistor",
        "ideal_capacitor",
        "ideal_inductor",
        "voltage_source",
        "current_source",
        "vcvs",
        "vccs",
    }
)


def kind(device: circuit_pb2.Device) -> str:
    """Returns the name of the device's kind, e.g. "mosfet"."""
    which = device.WhichOneof("kind")
    if which is None:
        raise ValueError(f"device {device.name!r} has no kind")
    return which


def is_ideal(device: circuit_pb2.Device) -> bool:
    """Whether the device is an ideal element, allowed only in testbenches."""
    return kind(device) in IDEAL_KINDS


def terminals(device: circuit_pb2.Device) -> list[tuple[str, str]]:
    """Returns (terminal name, net) pairs, in SPICE pin order."""
    device_kind = kind(device)
    message = getattr(device, device_kind)
    return [(name, getattr(message, name)) for name in _TERMINALS[device_kind]]
