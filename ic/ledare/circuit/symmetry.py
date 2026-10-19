"""The mirror image of a symmetric circuit, and of the nets that have one in
a circuit with mirrored pairs.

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

A circuit that isn't symmetric can't declare symmetric pairs, but its layout
may still draw parts as mirror images, to match them: a five-transistor
OTA's input pair and current-mirror load, whose diode is on one side. It
declares them as mirrored pairs (`MirroredPair` constraints, from
`Netlist.mirrored`), and `partial` maps each net that has a mirror image when
the symmetric and the mirrored pairs are pairs: in the OTA, M1 and M2 map
`inp` to `inn`, and the tail and the supplies are their own; but the load's
gates map `x`, the diode's drain, to itself, while the pair's drains map it
to `out`, so `x` has no mirror image, and neither has `out`. A mirrored pair
that is in a symmetry of the circuit, as a differential pair is with its
loads, must be declared symmetric instead.

Both search for the symmetry (`_search`): `mirror` for which way round the
parts' ends are, and `complete`, which finds a symmetry from some of its
pairs, such as those that a rows picture mirrors or a schematic declares mirrored,
also for which parts are pairs, for a layout or the schematic's validation
to check that they are declared symmetric. `partial` searches for which way
round the parts' ends leave the most nets a mirror image (`_most_mirrored`).
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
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
    """A module's symmetric pairs are not a symmetry of its circuit, or its
    mirrored pairs are no pairs that a layout can mirror."""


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


def mirrored(module: circuit_pb2.Module) -> dict[str, str]:
    """Each device or instance of `module` that is in a mirrored pair, and
    the other. Raises SymmetryError if a part is mirrored with itself, is in
    two mirrored pairs, or is in a symmetric pair too."""
    symmetric = pairs(module)
    found: dict[str, str] = {}
    for constraint in module.netlist.constraints:
        if constraint.WhichOneof("kind") != "mirrored":
            continue
        a, b = constraint.mirrored.a, constraint.mirrored.b
        if a == b:
            raise SymmetryError(f"{module.name}: {a} is mirrored with itself")
        for part in (a, b):
            if part in symmetric:
                raise SymmetryError(
                    f"{module.name}: {part} is in a symmetric pair and a mirrored pair"
                )
            if part in found:
                raise SymmetryError(f"{module.name}: {part} is in two mirrored pairs")
        found[a], found[b] = b, a
    return found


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


def partial(modules: Mapping[str, circuit_pb2.Module], name: str) -> dict[str, str]:
    """The mirror image of each net of module `name` (one of `modules`, with
    the modules it instantiates) that has one when its symmetric and its
    mirrored pairs are pairs, and every other part is its own mirror image.
    A net that the parts' terminals map to more than one net has none, and
    neither have the nets it would map to. Without mirrored pairs, it is
    `mirror`'s map, in which every net has one.

    The ends of a part (a MOSFET's source and drain) may be either way round
    in its mirror image, and are taken the way round that leaves the most
    nets a mirror image (see `_most_mirrored`), so that neither the parts'
    names nor which way round their ends are written decide which nets are
    compared. The terminals on a net that has a mirror image are mirrored to
    terminals on its mirror image.

    Raises SymmetryError if the symmetric pairs are not a symmetry (as
    `mirror` does), if the mirrored pairs are no pairs (see `mirrored`), if
    mirrored parts differ but for their nets, if a mirrored pair is in a
    symmetry of the circuit (see `_mirrored_symmetry`), or if a port's mirror
    image is not a port.
    """
    images = mirror(modules, name)
    module = modules[name]
    mirroring = mirrored(module)
    if not mirroring:
        return images
    parts = _parts(module)
    for a, b in sorted((a, b) for a, b in mirroring.items() if a < b):
        if parts[a].what != parts[b].what:
            raise SymmetryError(
                f"{name}: {a} and {b} are mirrored, but differ, so are no mirror images"
            )
    problem = _mirrored_symmetry(modules, name, mirroring)
    if problem is not None:
        raise SymmetryError(f"{name}: {problem}")
    images = _most_mirrored(modules, name, pairs(module) | mirroring)
    problems = _port_problems(module, images)
    if problems:
        raise SymmetryError(
            f"{name}: with the mirrored pairs, " + "; ".join(sorted(problems))
        )
    return images


def complete(
    modules: Mapping[str, circuit_pb2.Module],
    name: str,
    choices: Mapping[str, Sequence[str]],
) -> dict[str, str] | None:
    """A symmetry of the circuit of module `name` in which the mirror image
    of each part in `choices` is one of its choices, preferring the first:
    its pairs, both ways round, or None if there is none (or the search gives
    up, after `_MAX_TRIES`). Any other part may be its own mirror image,
    which it is if it can be, or that of another of its kind and size.

    So the pairs that a picture mirrors find the resistors, capacitors or
    blocks drawn elsewhere that their mirror images need.
    """
    found = _search(modules, name, choices, free=True)
    if found is None:
        return None
    pairing, _ = found
    return {part: other for part, other in pairing.items() if part != other}


# How many partial pairings `_search` tries before it gives up. Each of a
# module's parts can be the mirror image of only a few others, and most are
# forced by the rest, so this is far more than circuits need.
_MAX_TRIES = 1000

# A way that a part can be another's mirror image: the mirror image that it
# makes of each of its nets.
_Way = list[tuple[str, str]]


def _search(
    modules: Mapping[str, circuit_pb2.Module],
    name: str,
    choices: Mapping[str, Sequence[str]],
    free: bool,
) -> tuple[dict[str, str], dict[str, str]] | None:
    """A symmetry of the circuit of module `name`: each part's mirror image
    and each net's, or None if there is none. The mirror image of a part in
    `choices` is one of its choices (tried in order); that of any other part
    is itself or, if `free`, another part of its kind and size.

    Each step gives a mirror image to the part that has the fewest left, by
    the nets' mirror images so far, and tries each in turn: which part, and
    which way round its ends are (a MOSFET's source and drain, a resistor's
    or capacitor's ends). A part with one left gets it without a guess.
    """
    module = modules[name]
    parts = _parts(module)
    ports = {port.name for port in module.ports}
    instances = {instance.name for instance in module.netlist.instances}
    ways: dict[tuple[str, str], list[_Way]] = {}

    def possible(part: str) -> list[str]:
        if part in choices:
            return list(choices[part])
        if not free:
            return [part]
        alike = (o for o in sorted(parts) if o != part)
        return [part, *(o for o in alike if parts[o].what == parts[part].what)]

    options = {part: possible(part) for part in parts}

    def ways_to(part: str, other: str) -> list[_Way]:
        """The ways that `other` can be the mirror image of `part`."""
        if (part, other) not in ways:
            ways[part, other] = _ways(modules, parts, instances, part, other)
        return ways[part, other]

    def fits(images: Mapping[str, str], way: _Way) -> bool:
        added: dict[str, str] = {}
        for net, other in way:
            for a, b in ((net, other), (other, net)):
                if (a in ports) != (b in ports):
                    return False
                known = added.get(a, images.get(a))
                if known is None:
                    added[a] = b
                elif known != b:
                    return False
        return True

    def left(
        part: str, pairing: Mapping[str, str], images: Mapping[str, str]
    ) -> list[tuple[str, _Way]]:
        """The mirror images that `part` can still have, and how."""
        found = []
        for other in options[part]:
            if other != part and (
                other in pairing or part not in options.get(other, ())
            ):
                continue
            found += [(other, w) for w in ways_to(part, other) if fits(images, w)]
        return found

    tries = _MAX_TRIES

    def search(
        pairing: dict[str, str], images: dict[str, str]
    ) -> tuple[dict[str, str], dict[str, str]] | None:
        nonlocal tries
        tries -= 1
        if tries < 0:
            return None
        while True:
            best: tuple[str, list[tuple[str, _Way]]] | None = None
            for part in sorted(parts):
                if part in pairing:
                    continue
                possible = left(part, pairing, images)
                if best is None or len(possible) < len(best[1]):
                    best = (part, possible)
                if len(possible) <= 1:
                    break
            if best is None:
                return pairing, images
            part, possible = best
            if len(possible) != 1:
                break
            ((other, way),) = possible
            pairing = pairing | {part: other, other: part}
            images = _with(images, way)
        for other, way in possible:
            found = search(pairing | {part: other, other: part}, _with(images, way))
            if found is not None:
                return found
        return None

    found = search({}, {})
    if found is None:
        return None
    pairing, images = found
    for net in module.netlist.nets:
        images.setdefault(net, net)
    return pairing, images


def _ways(
    modules: Mapping[str, circuit_pb2.Module],
    parts: Mapping[str, _Part],
    instances: Collection[str],
    part: str,
    other: str,
) -> list[_Way]:
    """The ways that part `other` can be the mirror image of `part`: none if
    they differ but for their nets, two if the ends can be either way round,
    and one otherwise."""
    if other not in parts or parts[part].what != parts[other].what:
        return []
    here = parts[part]
    nets = dict(parts[other].terminals)
    if part == other and part in instances:
        # A block that is its own mirror image maps its ports by its own
        # symmetry.
        inner = mirror(modules, str(here.what))
        return [[(net, nets[inner.get(t, t)]) for t, net in here.terminals]]
    rigid = [
        (net, nets[t])
        for t, net in here.terminals
        if here.ends is None or t not in here.ends
    ]
    if here.ends is None:
        return [rigid]
    own = dict(here.terminals)
    first, second = here.ends
    a, b, ma, mb = own[first], own[second], nets[first], nets[second]
    if a == b or ma == mb:
        return [rigid + [(a, ma), (b, mb)]]
    return [rigid + [(a, ma), (b, mb)], rigid + [(a, mb), (b, ma)]]


def _with(images: Mapping[str, str], way: _Way) -> dict[str, str]:
    """`images` with the mirror images that `way` makes, both ways round."""
    result = dict(images)
    for net, other in way:
        result[net], result[other] = other, net
    return result


def _mirrored_symmetry(
    modules: Mapping[str, circuit_pb2.Module], name: str, mirroring: Mapping[str, str]
) -> str | None:
    """Why some of the mirrored pairs of module `name` (`mirroring`) must be
    declared symmetric, for people, or None: a mirrored pair that is in a
    symmetry of the circuit (see `complete`) with the symmetric pairs, the
    other mirrored pairs as pairs or their own mirror images, and the pairs
    of resistors, capacitors or blocks that it needs, as a differential pair
    is with its loads. Its nets would otherwise lose the mirror images that
    the symmetry gives them (the mirrored pair alone, with the loads their
    own mirror images, maps each output to itself and to the other), and a
    symmetric circuit's parasitics would go unchecked.

    Every other transistor is its own mirror image: a rows picture says
    which transistors it mirrors, and the schematic must declare those (see
    `Layout._check_pairs`), but it may draw others symmetric another way,
    such as a differential pair's cascodes in a common centroid row, which
    leave the pair a mirrored one."""
    module = modules[name]
    symmetric = pairs(module)
    choices = {
        device.name: [device.name]
        for device in module.netlist.devices
        if devices.kind(device) == "mosfet"
    }
    choices |= {part: [other] for part, other in symmetric.items()}
    choices |= {part: [other, part] for part, other in mirroring.items()}
    for a, b in sorted((a, b) for a, b in mirroring.items() if a < b):
        found = complete(modules, name, choices | {a: [b], b: [a]})
        if found is None:
            continue
        listed = sorted(
            (part, other)
            for part, other in found.items()
            if part < other and part not in symmetric
        )
        names = ", ".join(f"({p}, {o})" for p, o in listed if p in mirroring)
        rest = ", ".join(f"({p}, {o})" for p, o in listed if p not in mirroring)
        return (
            f"the mirrored pairs {names}"
            + (f", with {rest}," if rest else "")
            + " are a symmetry of the circuit: declare them as symmetric pairs, "
            "which validation checks"
        )
    return None


def _most_mirrored(
    modules: Mapping[str, circuit_pb2.Module], name: str, mirrored: Mapping[str, str]
) -> dict[str, str]:
    """The mirror image of each net of module `name` that has one when each
    part of `mirrored` is paired with its value, and every other part with
    itself, with the parts' ends the way round that leaves the most nets
    one (see `_unmirrored`).

    A search: each step decides which way round the ends of one part (or
    pair) go, by the nets' mirror images so far: first a part whose ends go
    only one way round without giving a net a second mirror image, that way,
    without a guess; then one whose ends can go either way, or neither,
    trying each way in turn, one that gives no net a second image first, and
    then as written. It stops where it can't leave more nets a mirror image
    than the best map found so far, which is the first found of those that
    leave the most, and gives up after `_MAX_TRIES` steps with the best.
    """
    module = modules[name]
    parts = _parts(module)
    instances = {instance.name for instance in module.netlist.instances}
    known: dict[str, frozenset[str]] = {}
    either: list[list[_Way]] = []
    for part in sorted(parts):
        other = mirrored.get(part, part)
        if other < part:
            # Its pair maps the same nets.
            continue
        ways = _ways(modules, parts, instances, part, other)
        if len(ways) == 1:
            known = _adding(known, ways[0])
        else:
            either.append(ways)
    tries = _MAX_TRIES

    def search(
        images: dict[str, frozenset[str]], left: list[list[_Way]], bound: int | None
    ) -> tuple[int, dict[str, frozenset[str]]] | None:
        """The way round of the ends of the parts `left` that leaves the
        fewest nets without a mirror image, fewer than `bound`: how many,
        and the nets' mirror images; None if there is none."""
        nonlocal tries
        tries -= 1
        lost = len(_unmirrored(images))
        if bound is not None and (lost >= bound or tries < 0):
            return None
        if not left:
            return lost, images
        fitting = [sum(_fits(images, way) for way in ways) for ways in left]
        step = min(
            range(len(left)), key=lambda i: (fitting[i] != 1, fitting[i] == 0, i)
        )
        rest = left[:step] + left[step + 1 :]
        best: tuple[int, dict[str, frozenset[str]]] | None = None
        for way in sorted(left[step], key=lambda way: not _fits(images, way)):
            found = search(_adding(images, way), rest, bound)
            if found is not None:
                best, bound = found, found[0]
        return best

    # Without a bound, the first way tried at each step is searched.
    best = search(known, either, None)
    assert best is not None
    _, images = best
    lost = _unmirrored(images)
    found = {
        net: next(iter(others)) for net, others in images.items() if net not in lost
    }
    for net in module.netlist.nets:
        if net not in images:
            found[net] = net
    return found


def _fits(images: Mapping[str, frozenset[str]], way: _Way) -> bool:
    """Whether `way` gives no net that has mirror images in `images`
    another, nor any other net two."""
    added: dict[str, set[str]] = {}
    for net, other in way:
        added.setdefault(net, set()).add(other)
        added.setdefault(other, set()).add(net)
    return all(
        others <= images[net] if net in images else len(others) == 1
        for net, others in added.items()
    )


def _adding(
    images: Mapping[str, frozenset[str]], way: _Way
) -> dict[str, frozenset[str]]:
    """`images` with the mirror images that `way` makes, both ways round,
    beside those already known."""
    result = dict(images)
    for net, other in way:
        result[net] = result.get(net, frozenset()) | {other}
        result[other] = result.get(other, frozenset()) | {net}
    return result


def _unmirrored(images: Mapping[str, frozenset[str]]) -> set[str]:
    """The nets that `images` gives no mirror image: those it maps to more
    than one net, and the nets that those map to. No other net loses its
    image: mirror images are mutual, so a net that those map to, if it has
    one image, is mapped to by that net alone."""
    lost = {net for net, others in images.items() if len(others) > 1}
    return lost | {other for net in lost for other in images[net]}


def _images(
    modules: Mapping[str, circuit_pb2.Module], name: str, mirrored: Mapping[str, str]
) -> dict[str, str]:
    """The mirror image of each net of module `name` when each part of
    `mirrored` is paired with its value, and every other part is its own
    mirror image. Raises SymmetryError if that is not a symmetry of its
    circuit."""
    found = _search(
        modules, name, {part: [other] for part, other in mirrored.items()}, free=False
    )
    if found is not None:
        _, images = found
        return images
    problems = _problems(modules, name, mirrored) or [
        "no way round of the parts' ends is"
    ]
    raise SymmetryError(
        f"{name}: the symmetric pairs are not a symmetry of the circuit: "
        + "; ".join(sorted(set(problems)))
    )


def _problems(
    modules: Mapping[str, circuit_pb2.Module], name: str, mirrored: Mapping[str, str]
) -> list[str]:
    """Why pairing the parts of module `name` in `mirrored` with their
    values, and every other part with itself, is no symmetry of its circuit,
    for people: the nets each pair maps, where they disagree, taking the
    ends of parts as written where nothing else says which way round."""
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
    return problems + _port_problems(module, images)


def _port_problems(module: circuit_pb2.Module, images: Mapping[str, str]) -> list[str]:
    """The nets of `module` that are ports while their mirror images by
    `images` aren't, or the other way round, for people."""
    ports = {port.name for port in module.ports}
    return [
        f"{net} is {other}'s mirror image, but only one is a port"
        for net, other in images.items()
        if (net in ports) != (other in ports)
    ]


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
