"""The mirror image of a symmetric circuit.

A module declares pairs of devices or instances that are each other's mirror
image (`SymmetryPair` constraints, from `Netlist.symmetric`): the two
transistors of a differential pair, the two halves of a latch. A device or
instance in no pair is its own mirror image. The pairs map each net to its
mirror image: in the StrongARM, M1 and M2 map `inp` to `inn` and the drain of
one to that of the other, and leave `tail`, which both their sources are on,
where it is.

`mirror` computes that map and checks that it is a symmetry of the circuit:
that each net has one mirror image, that paired parts are the same (but for
their nets), and that ports' mirror images are ports. The two ends of a part
(a MOSFET's source and drain, a resistor's or capacitor's ends) may be either
way round in its mirror image, so a switch between the two sides is its own
mirror image. A block of which an instance is its own mirror image maps its
ports by its own symmetry, so a symmetric block can sit on the axis of its
parent.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2, devices

# The terminals of each kind of device that are the same either way round.
_ENDS: dict[str, tuple[str, str]] = {
    "mosfet": ("d", "s"),
    "pdk_resistor": ("a", "b"),
    "pdk_capacitor": ("a", "b"),
    "ideal_resistor": ("a", "b"),
    "ideal_capacitor": ("a", "b"),
    "ideal_inductor": ("a", "b"),
}


class SymmetryError(ValueError):
    """A module's symmetric pairs are not a symmetry of its circuit."""


def pairs(module: circuit_pb2.Module) -> dict[str, str]:
    """Each device or instance of `module` that is in a symmetric pair, and
    its mirror image."""
    mirrored: dict[str, str] = {}
    for constraint in module.netlist.constraints:
        if constraint.WhichOneof("kind") != "symmetry":
            continue
        a, b = constraint.symmetry.a, constraint.symmetry.b
        if a == b:
            raise SymmetryError(f"{module.name}: {a} is paired with itself")
        for part in (a, b):
            if part in mirrored:
                raise SymmetryError(f"{module.name}: {part} is in two symmetric pairs")
        mirrored[a], mirrored[b] = b, a
    return mirrored


@dataclass(frozen=True)
class _Part:
    """A device or instance: what it is but for its nets (a device without
    them, serialized, or an instance's module), its terminals' nets, and the
    two of its terminals that are the same either way round, if any."""

    what: bytes | str
    terminals: list[tuple[str, str]]
    ends: tuple[str, str] | None = None


def _parts(module: circuit_pb2.Module) -> dict[str, _Part]:
    """Each device and instance of `module`."""
    parts: dict[str, _Part] = {}
    for device in module.netlist.devices:
        bare = circuit_pb2.Device()
        bare.CopyFrom(device)
        bare.name = ""
        kind = devices.kind(bare)
        body = getattr(bare, kind)
        terminals = devices.terminals(device)
        for terminal, _ in terminals:
            setattr(body, terminal, "")
        parts[device.name] = _Part(
            bare.SerializeToString(deterministic=True), terminals, _ENDS.get(kind)
        )
    for instance in module.netlist.instances:
        parts[instance.name] = _Part(
            instance.module, [(c.port, c.net) for c in instance.connections]
        )
    return parts


def mirror(modules: Mapping[str, circuit_pb2.Module], name: str) -> dict[str, str]:
    """The mirror image of each net of module `name` (one of `modules`, with
    the modules it instantiates). Raises SymmetryError if its symmetric pairs
    are not a symmetry of its circuit."""
    module = modules[name]
    mirrored = pairs(module)
    if not mirrored:
        # A module without pairs claims no symmetry, also for the blocks in it.
        return {net: net for net in module.netlist.nets}
    return _images(modules, name, mirrored)


def is_symmetry(
    modules: Mapping[str, circuit_pb2.Module], name: str, mirrored: Mapping[str, str]
) -> bool:
    """Whether pairing each part of module `name` in `mirrored` with its
    value (both ways round), as its symmetric pairs would, is a symmetry of
    its circuit."""
    try:
        _images(modules, name, mirrored)
    except SymmetryError:
        return False
    return True


def _images(
    modules: Mapping[str, circuit_pb2.Module], name: str, mirrored: Mapping[str, str]
) -> dict[str, str]:
    module = modules[name]
    parts = _parts(module)
    images: dict[str, str] = {}
    problems: list[str] = []

    def image(net: str, other: str, why: str) -> None:
        # Mirror images are mutual, so each is the other's.
        for a, b in ((net, other), (other, net)):
            known = images.setdefault(a, b)
            if known != b:
                problems.append(
                    f"{why} makes {b} the mirror image of {a}, whose mirror "
                    f"image is already {known}"
                )

    # The nets of the ends of each part, and of its mirror image's, which
    # may be either way round: which way is known once one of the nets'
    # mirror images is.
    ends: list[tuple[str, tuple[str, str], tuple[str, str]]] = []
    for part, here in parts.items():
        other = mirrored.get(part, part)
        if other not in parts:
            problems.append(f"{part} is paired with {other}, which is not in {name}")
            continue
        there = parts[other]
        if here.what != there.what:
            problems.append(f"{part} and {other} differ, so are no mirror images")
            continue
        nets = dict(there.terminals)
        if part == other and part in {i.name for i in module.netlist.instances}:
            # A block that is its own mirror image maps its ports by its own
            # symmetry.
            inner = mirror(modules, str(here.what))
            for terminal, net in here.terminals:
                image(net, nets[inner.get(terminal, terminal)], part)
            continue
        why = part if part == other else f"{part} and {other}"
        for terminal, net in here.terminals:
            if here.ends is None or terminal not in here.ends:
                image(net, nets[terminal], f"{why} ({terminal})")
        if here.ends is not None:
            own = dict(here.terminals)
            first, second = here.ends
            ends.append((why, (own[first], own[second]), (nets[first], nets[second])))
    while ends:
        undecided = []
        for why, (a, b), (ma, mb) in ends:
            straight = _straight(images, (a, b), (ma, mb))
            if straight is None:
                undecided.append((why, (a, b), (ma, mb)))
            elif straight:
                image(a, ma, why)
                image(b, mb, why)
            else:
                image(a, mb, why)
                image(b, ma, why)
        if len(undecided) == len(ends):
            # Nothing else says which way round the first is: as written,
            # unless that would make a net the mirror image of two.
            why, (a, b), (ma, mb) = undecided.pop(0)
            if (ma == b) != (mb == a):
                ma, mb = mb, ma
            image(a, ma, why)
            image(b, mb, why)
        ends = undecided
    for net in module.netlist.nets:
        images.setdefault(net, net)
    ports = {port.name for port in module.ports}
    for net, other in images.items():
        if (net in ports) != (other in ports):
            problems.append(f"{net} is {other}'s mirror image, but only one is a port")
    if problems:
        raise SymmetryError(
            f"{name}: the symmetric pairs are not a symmetry of the circuit: "
            + "; ".join(sorted(set(problems)))
        )
    return images


def _straight(
    images: Mapping[str, str], ends: tuple[str, str], mirror_ends: tuple[str, str]
) -> bool | None:
    """Whether a part's ends, on nets `ends`, are on `mirror_ends` in its
    mirror image in the same order (or the order doesn't matter), by the
    mirror images known so far; None if they don't say."""
    a, b = ends
    ma, mb = mirror_ends
    if a == b or ma == mb:
        return True
    for net, crossed in ((a, mb), (b, ma)):
        if net in images:
            # A known image that is neither is a problem either way round.
            return images[net] != crossed
    return None
