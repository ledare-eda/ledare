# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuit parity test: what the circuit's library answers of an input
in Python, which this program answers, is what it answers in Rust, which
`circuit_answers` answers (proposals/done/procedural_schematics.md, "The
parity"). It fails on a difference, printing both sides.

Each input is a package, a binary `ledare.Package`, answered on the PDKs
given, and the declarations of a script, a binary
`ledare.procedural.Declarations`, whose devices are made on them and whose
intents are expanded; a request is answered with a package of no module.
The answers are `ledare.parity.Answers`: the package decoded and encoded
again, the kinds of device, each PDK device of the package made again by
its class, each device of the declarations made by its class as the finish
makes it, what validation reads of each netlist module's intents, each
intent of the declarations expanded as the finish expands it, each
netlist module's symmetry: its pairs, the mirror images of its nets, its
mirror parasitics' exclusions and what they cover, and its nets' images;
the package canonical and each module's hash; and validation's problems, in its order, each in
its words. Each operation ends on its own, with its
value or its error, and the others are answered all the same; an exception
of a class that no ending stands for fails the test, naming the input and
the operation.

A package that the Python's validation finds no problem in is answered
again scrambled: the repeated fields whose order the canonical form
discards reversed, the pairs' two sides swapped and each matched group
split into a group of each of its properties. Its canonical form and its
modules' hashes are to be the package's, in each language.

Usage (see `name_circuit_parity_test` in ledare/ledare.bzl, and
`cases_test` in ledare/circuit/parity/BUILD.bazel):

    parity --circuit_answers=<the program's path in the runfiles>
        [--circuit=<package>:<its PDK's descriptor> ...]
        [--pdk=<descriptor> ...] [--package=<package> ...]
        [--request=<declarations> ...]

Each path is in the runfiles. A `--circuit` is answered on its own PDK, a
`--package` and a `--request` on every `--pdk`.
"""

from __future__ import annotations

import argparse
import functools
import itertools
import re
import subprocess
import sys
import tempfile
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from fractions import Fraction
from pathlib import Path
from typing import assert_never

from google.protobuf import descriptor as descriptor_lib
from google.protobuf import message, text_format
from python.runfiles import runfiles

from ledare.circuit import (
    canonical,
    circuit_pb2,
    devices,
    electrical,
    net_images,
    net_images_pb2,
    symmetry,
    validate,
)
from ledare.circuit import intents as circuit_intents
from ledare.circuit.parity import parity_pb2
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk, PdkError
from ledare.schematic import intents as declared
from ledare.schematic.parts import DevicePart, Part
from ledare.schematic.procedural import declarations_pb2

# The bytes on either side of a difference in an encoding that a failure
# prints.
_CONTEXT = 16


class _Raised(Exception):
    """An exception of a class that no ending stands for, raised by an
    operation, which fails the test."""

    def __init__(self, operation: str, error: Exception) -> None:
        super().__init__(f"{operation} raised {type(error).__name__}: {error}")


@dataclass(frozen=True)
class _Ended[T]:
    """How an operation ended: its value, or its error's ending and words."""

    ending: parity_pb2.Ending
    error: str
    value: T | None


def _ended[T](operation: str, call: Callable[[], T]) -> _Ended[T]:
    """`call`'s value, or the ending of the error that it raises: the
    library's own (`PdkError`, `SymmetryError`, `ExclusionError`) with its
    class's name and its words, `KeyError` as MISSING, and another
    `ValueError` as UNSUPPORTED. Raises `_Raised` for any other."""
    try:
        return _Ended(parity_pb2.VALUE, "", call())
    except PdkError as error:
        return _Ended(parity_pb2.ERROR, f"PdkError: {error}", None)
    except symmetry.SymmetryError as error:
        return _Ended(parity_pb2.ERROR, f"SymmetryError: {error}", None)
    except electrical.ExclusionError as error:
        return _Ended(parity_pb2.ERROR, f"ExclusionError: {error}", None)
    except KeyError:
        return _Ended(parity_pb2.MISSING, "", None)
    except ValueError:
        return _Ended(parity_pb2.UNSUPPORTED, "", None)
    except Exception as error:
        raise _Raised(operation, error) from error


def _kinds() -> list[parity_pb2.KindFacts]:
    """Each kind of device and the facts of it that the Rust reads, in
    `KINDS`' order, the oneof's."""
    return [
        parity_pb2.KindFacts(
            kind=kind,
            terminals=facts.terminals,
            ends=facts.ends or (),
            ideal=facts.ideal,
            extracted_prefixes=facts.extracted_prefixes,
        )
        for kind, facts in devices.KINDS.items()
    ]


def _remake(pdk: Pdk, device: circuit_pb2.Device) -> DevicePart | None:
    """The part of `device`'s kind and size, made again by its class on
    `pdk`: a MOSFET by `nmos` or `pmos` of its polarity, its width its
    finger width times its fingers, and a resistor with its width; None for
    an ideal element, a device of no kind and a MOSFET of neither
    polarity."""
    kind = devices.which(device)
    match kind:
        case "mosfet":
            m = device.mosfet
            if m.polarity == circuit_pb2.NMOS:
                make = pdk.device_class(m.device_class).nmos
            elif m.polarity == circuit_pb2.PMOS:
                make = pdk.device_class(m.device_class).pmos
            else:
                return None
            return make(
                w=m.finger_width_nm * m.fingers,
                l=m.length_nm,
                fingers=m.fingers,
                multiplier=m.multiplier,
            )
        case "pdk_resistor":
            r = device.pdk_resistor
            return pdk.resistor_class(r.device_class).resistor(
                l=r.length_nm, w=r.width_nm, multiplier=r.multiplier
            )
        case "pdk_capacitor":
            c = device.pdk_capacitor
            return pdk.capacitor_class(c.device_class).capacitor(
                w=c.width_nm, l=c.length_nm, multiplier=c.multiplier
            )
        case "pdk_diode":
            d = device.pdk_diode
            return pdk.diode_class(d.device_class).diode(w=d.width_nm, l=d.length_nm)
        case (
            "ideal_resistor"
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


def _made(
    pdk: Pdk,
    module: str,
    name: str,
    ending: parity_pb2.Ending,
    error: str,
    device: circuit_pb2.Device | None,
) -> parity_pb2.Made:
    """The answer of the device `name`, as it ended."""
    return parity_pb2.Made(
        pdk=pdk.name,
        module=module,
        name=name,
        ending=ending,
        error=error,
        device=device,
    )


def _remade_device(pdk: Pdk, device: circuit_pb2.Device) -> circuit_pb2.Device | None:
    """`device` made again by its class on `pdk`, with its terminals on its
    nets, or None where it is no PDK device of a polarity."""
    part = _remake(pdk, device)
    if part is None:
        return None
    return part.device(device.name, dict(devices.terminals(device)))


def _remade(package: circuit_pb2.Package, pdks: Sequence[Pdk]) -> list[parity_pb2.Made]:
    """Each PDK device of each netlist module of `package`, made again by
    its class on each of `pdks`, with its terminals on its nets."""
    answers = []
    for pdk in pdks:
        for module in package.modules:
            if module.WhichOneof("body") != "netlist":
                continue
            for device in module.netlist.devices:
                ended = _ended(
                    f"remade of {module.name}'s {device.name} on {pdk.name}",
                    functools.partial(_remade_device, pdk, device),
                )
                if ended.ending == parity_pb2.VALUE and ended.value is None:
                    continue
                answers.append(
                    _made(
                        pdk,
                        module.name,
                        device.name,
                        ended.ending,
                        ended.error,
                        ended.value,
                    )
                )
    return answers


# The replay of the declarations' devices and intents that finish.py, the
# Python finish, made, which the Rust's `parts::make` and `intents::expand`
# copy: this test's own copy of its few lines, since the finish is Rust's
# alone (proposals/done/procedural_schematics.md, "The parity"). It builds the
# devices and the intents through Python's library, the PDK's classes and
# intents.py's declarations, which the parity holds the Rust to.


def _device(pdk: Pdk, device: declarations_pb2.Device) -> Part:
    """The part that `device` states, made by its class on `pdk`, which
    checks its size and the grid: `fingers` and `multiplier` 1 where they
    are unset, and a resistor's width its class's where `width_nm` is.
    Raises ValueError for a device of no kind."""
    multiplier = device.multiplier if device.HasField("multiplier") else 1
    match device.kind:
        case declarations_pb2.Device.NMOS | declarations_pb2.Device.PMOS:
            mosfets = pdk.device_class(device.device_class)
            make = (
                mosfets.nmos
                if device.kind == declarations_pb2.Device.NMOS
                else mosfets.pmos
            )
            return make(
                w=device.width_nm,
                l=device.length_nm,
                fingers=device.fingers if device.HasField("fingers") else 1,
                multiplier=multiplier,
            )
        case declarations_pb2.Device.RESISTOR:
            return pdk.resistor_class(device.device_class).resistor(
                l=device.length_nm,
                w=device.width_nm if device.HasField("width_nm") else None,
                multiplier=multiplier,
            )
        case declarations_pb2.Device.CAPACITOR:
            return pdk.capacitor_class(device.device_class).capacitor(
                w=device.width_nm, l=device.length_nm, multiplier=multiplier
            )
        case declarations_pb2.Device.DIODE:
            return pdk.diode_class(device.device_class).diode(
                w=device.width_nm, l=device.length_nm
            )
        case _:
            raise ValueError(f"a device of no kind ({device.kind})")


def _snake_case(name: str) -> str:
    """A class's name in snake case: "EndDummies" is "end_dummies"."""
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


# The geometric intents that a preset's `without` names, by their words.
_GEOMETRIC: Mapping[str, type[declared.GroupIntent]] = {
    _snake_case(kind.__name__): kind for kind in declared.GEOMETRIC
}

# The electrical intents that a preset's `electrical` names, by their words.
_ELECTRICAL: Mapping[str, declared.WiringDropMatch | declared.EqualCouplingPerUnit] = {
    "wiring_drop_match": declared.WiringDropMatch(),
    "equal_coupling_per_unit": declared.EqualCouplingPerUnit(),
}

# Every group property by its word, which a group's `kind` names.
_GROUPS: Mapping[str, type[declared.GroupIntent]] = {
    **_GEOMETRIC,
    "wiring_drop_match": declared.WiringDropMatch,
    "equal_coupling_per_unit": declared.EqualCouplingPerUnit,
}

_PRESETS: Mapping[str, Callable[..., tuple[declared.Intent, ...]]] = {
    "precise_match": declared.precise_match,
    "moderate_match": declared.moderate_match,
    "minimal_match": declared.minimal_match,
}

# The net classifications by their words.
_NETS: Mapping[
    str,
    type[
        declared.Sensitive
        | declared.Aggressor
        | declared.SpeedCritical
        | declared.ResistanceCritical
    ],
] = {
    "sensitive": declared.Sensitive,
    "aggressor": declared.Aggressor,
    "speed_critical": declared.SpeedCritical,
    "resistance_critical": declared.ResistanceCritical,
}


def _preset(word: str, preset: declarations_pb2.Preset) -> tuple[declared.Intent, ...]:
    """The intents of the matching preset `word` that `preset` states, by
    intents.py's helper of its name. Raises ValueError, in the helper's
    words or for a name of `without` or `electrical` that is no geometric
    or electrical intent."""
    without: list[type[declared.GroupIntent]] = []
    for name in preset.without:
        kind = _GEOMETRIC.get(name)
        if kind is None:
            raise ValueError(f"{word}: `without` names `{name}`")
        without.append(kind)
    if not preset.HasField("electrical"):
        return _PRESETS[word](tuple(preset.members), without=tuple(without))
    electrical: list[declared.WiringDropMatch | declared.EqualCouplingPerUnit] = []
    for name in preset.electrical.names:
        item = _ELECTRICAL.get(name)
        if item is None:
            raise ValueError(f"{word}: `electrical` names `{name}`")
        electrical.append(item)
    return _PRESETS[word](
        tuple(preset.members), electrical=tuple(electrical), without=tuple(without)
    )


def _declared_intents(
    intent: declarations_pb2.DeclaredIntent,
) -> tuple[declared.Intent, ...]:
    """The intents that `intent` states, as intents.py declares them.
    Raises ValueError as `_preset` does, as a declaration refuses its
    values, for a group of no property, and for an intent of no word; and
    ZeroDivisionError for a dummy switch's ratio over 0."""
    word = intent.WhichOneof("intent")
    match word:
        case "precise_match" | "moderate_match" | "minimal_match":
            return _preset(word, getattr(intent, word))
        case "symmetric":
            return (declared.Symmetric((intent.symmetric.a, intent.symmetric.b)),)
        case "mirrored":
            return (declared.Mirrored((intent.mirrored.a, intent.mirrored.b)),)
        case "differential_pair":
            return (
                declared.DifferentialPair(
                    (intent.differential_pair.a, intent.differential_pair.b)
                ),
            )
        case "sensitive" | "aggressor" | "speed_critical" | "resistance_critical":
            return (_NETS[word](getattr(intent, word).net),)
        case "forward_biased":
            biased = intent.forward_biased
            return (declared.ForwardBiased(biased.device, biased.terminal, biased.why),)
        case "dummy_switch":
            dummy = intent.dummy_switch
            return (
                declared.DummySwitch(
                    dummy.dummy,
                    switch=dummy.switch,
                    node=dummy.node,
                    ratio=Fraction(dummy.numerator, dummy.denominator),
                ),
            )
        case "group":
            kind = _GROUPS.get(intent.group.kind)
            if kind is None:
                raise ValueError(f"a group of no property ({intent.group.kind})")
            return (kind(tuple(intent.group.members)),)
        case "parasitic_symmetry":
            value = intent.parasitic_symmetry
            return (
                declared.ParasiticSymmetry(
                    nets=tuple(value.nets),
                    capacitance=value.capacitance,
                    resistance=value.resistance,
                    exclude_capacitances=tuple(
                        (pair.a, pair.b) for pair in value.exclude_capacitances
                    ),
                ),
            )
        case "aging_critical":
            return (declared.AgingCritical(intent.aging_critical.device),)
        case _:
            raise ValueError(f"an intent of no word ({word})")


def _declared(pdk: Pdk, part: declarations_pb2.Part) -> circuit_pb2.Device:
    """The device of `part`, made on `pdk` as the finish makes it, with its
    connections on their nets."""
    made = _device(pdk, part.device)
    assert isinstance(made, DevicePart)
    return made.device(part.name, {c.name: c.net for c in part.device.connections})


def _made_of(
    declarations: declarations_pb2.Declarations, pdks: Sequence[Pdk]
) -> list[parity_pb2.Made]:
    """Each device of `declarations`, made by its class on each of `pdks`
    as the finish makes it, with its connections on their nets."""
    answers = []
    for pdk in pdks:
        for part in declarations.parts:
            if part.WhichOneof("part") != "device":
                continue
            ended = _ended(
                f"made of {part.name} on {pdk.name}",
                functools.partial(_declared, pdk, part),
            )
            answers.append(
                _made(pdk, "", part.name, ended.ending, ended.error, ended.value)
            )
    return answers


def _module_intents(module: circuit_pb2.Module) -> parity_pb2.ModuleIntents:
    """What validation reads of `module`'s intents (circuit/intents.py): its
    sensitive and aggressor nets, sorted; its clock ports' complements,
    sorted by the port; each of its nets, in their order, with the devices
    that carry its current; and each dummy switch's ratio, in the intents'
    order. And what the rows' placement reads (rows/inputs.rs): its matched
    members, its resistance-critical nets and the devices enclosed as
    matched, sorted."""
    netlist = module.netlist
    return parity_pb2.ModuleIntents(
        module=module.name,
        sensitive=sorted(circuit_intents.classified_nets(module, "sensitive")),
        aggressor=sorted(circuit_intents.classified_nets(module, "aggressor")),
        complements=[
            circuit_pb2.NetPair(a=port, b=complement)
            for port, complement in sorted(circuit_intents.complements(module).items())
        ],
        carrying=[
            parity_pb2.Carried(
                net=net,
                devices=[
                    d.name
                    for d in netlist.devices
                    if circuit_intents.carrying(d, (net,))
                ],
            )
            for net in netlist.nets
        ],
        ratios=[
            circuit_intents.ratio(intent.dummy_switch)
            for intent in netlist.intents
            if intent.HasField("dummy_switch")
        ],
        matched_members=sorted(circuit_intents.matched_members(module)),
        resistance_critical=sorted(circuit_intents.resistance_critical(module)),
        enclosed_as_matched=sorted(circuit_intents.enclosed_as_matched(module)),
        differential_pairs=[
            circuit_pb2.DifferentialPair(a=a, b=b)
            for a, b in sorted(circuit_intents.differential_pairs(module))
        ],
    )


def _intents(package: circuit_pb2.Package) -> list[parity_pb2.ModuleIntents]:
    """What validation reads of each netlist module's intents. Raises
    `_Raised` for any exception, as the answer has no ending."""
    answers = []
    for module in package.modules:
        if module.WhichOneof("body") != "netlist":
            continue
        try:
            answers.append(_module_intents(module))
        except Exception as error:
            raise _Raised(f"intents of {module.name}", error) from error
    return answers


def _sourced(intent: declarations_pb2.DeclaredIntent) -> list[parity_pb2.Sourced]:
    """The intents that `intent` states, expanded as the finish expands
    them, through `_declared_intents` and each declaration's `expand`, each
    with the source that `Netlist.add_intents` gives it: the declaration's
    own, a preset's word, or else its class's name."""
    return [
        parity_pb2.Sourced(
            source=value.source or type(value).__name__,
            intent=expanded.SerializeToString(deterministic=True),
        )
        for value in _declared_intents(intent)
        for expanded in value.expand()
    ]


def _expanded(
    operation: str, intent: declarations_pb2.DeclaredIntent
) -> parity_pb2.Expanded:
    """`intent` expanded, or how it was refused. A `ValueError`, which the
    finish renders at the intent's place, is ERROR, in words of the
    finish's own, which aren't compared. A ratio over 0, on which
    `Fraction` raises a `ZeroDivisionError`, and an intent of no word, on
    which `_declared_intents` raises a `ValueError`, are UNSUPPORTED: declarations
    that the host never writes, which the Rust's finish refuses as its
    caller's (proposals/done/procedural_schematics.md, "What moves"). Raises
    `_Raised` for any other exception."""
    try:
        return parity_pb2.Expanded(ending=parity_pb2.VALUE, intents=_sourced(intent))
    except ZeroDivisionError:
        return parity_pb2.Expanded(ending=parity_pb2.UNSUPPORTED)
    except ValueError:
        if intent.WhichOneof("intent") is None:
            return parity_pb2.Expanded(ending=parity_pb2.UNSUPPORTED)
        return parity_pb2.Expanded(ending=parity_pb2.ERROR)
    except Exception as error:
        raise _Raised(operation, error) from error


def _images(ended: _Ended[dict[str, str]]) -> parity_pb2.Images:
    """A map of the symmetry's, sorted, or how it ended."""
    return parity_pb2.Images(
        ending=ended.ending,
        error=ended.error,
        map=[
            circuit_pb2.NetPair(a=a, b=b)
            for a, b in sorted((ended.value or {}).items())
        ],
    )


def _exclusions(
    ended: _Ended[dict[electrical.NetPair, frozenset[str]]],
) -> parity_pb2.Exclusions:
    """A declaration's exclusions, sorted by their pairs, or how they
    ended."""
    return parity_pb2.Exclusions(
        ending=ended.ending,
        error=ended.error,
        excluded=[
            parity_pb2.Excluded(pair=circuit_pb2.NetPair(a=a, b=b), nets=sorted(nets))
            for (a, b), nets in sorted((ended.value or {}).items())
        ],
    )


def _encoded(ended: _Ended[net_images_pb2.NetImages]) -> parity_pb2.Encoded:
    """The nets' images, encoded, or how they ended."""
    return parity_pb2.Encoded(
        ending=ended.ending,
        bytes=(
            ended.value.SerializeToString(deterministic=True)
            if ended.value is not None
            else b""
        ),
    )


def _covers(
    module: circuit_pb2.Module, value: circuit_pb2.MirrorParasitics
) -> parity_pb2.Covers:
    """What `value`, a mirror parasitics declaration of `module`, covers
    (parity.proto's `Covers`): of the 2-subsets of the nets that it names
    and the netlist's first, each and each from it on, of each kind."""
    named = {*value.nets, *(n for e in value.exclude_capacitances for n in (e.a, e.b))}
    named.update(module.netlist.nets[:1])
    pairs = list(itertools.combinations(sorted(named), 2))
    return parity_pb2.Covers(
        **{
            kind: [
                electrical.covers(value, kind, pairs[i], pairs[j])
                for i in range(len(pairs))
                for j in range(i, len(pairs))
            ]
            for kind in ("capacitance", "resistance")
        }
    )


def _module_symmetry(
    package: circuit_pb2.Package,
    modules: dict[str, circuit_pb2.Module],
    module: circuit_pb2.Module,
) -> parity_pb2.ModuleSymmetry:
    """`module`'s symmetry: its symmetric and mirrored pairs, of the module
    itself; the mirror images of its nets, `mirror` and `partial`, of the
    package's module of its name; each mirror parasitics declaration's
    exclusions, in the intents' order; and its nets' images."""
    name = module.name
    return parity_pb2.ModuleSymmetry(
        module=name,
        pairs=_images(
            _ended(f"pairs of {name}", functools.partial(symmetry.pairs, module))
        ),
        mirrored=_images(
            _ended(f"mirrored of {name}", functools.partial(symmetry.mirrored, module))
        ),
        mirror=_images(
            _ended(
                f"mirror of {name}", functools.partial(symmetry.mirror, modules, name)
            )
        ),
        partial=_images(
            _ended(
                f"partial of {name}", functools.partial(symmetry.partial, modules, name)
            )
        ),
        exclusions=[
            _exclusions(
                _ended(
                    f"exclusions of {name}'s intent {index}",
                    functools.partial(
                        electrical.exclusions, intent.mirror_parasitics, modules, name
                    ),
                )
            )
            for index, intent in enumerate(module.netlist.intents)
            if intent.HasField("mirror_parasitics")
        ],
        images=_encoded(
            _ended(
                f"images of {name}",
                functools.partial(net_images.images, package, name),
            )
        ),
        covers=[
            _covers(module, intent.mirror_parasitics)
            for intent in module.netlist.intents
            if intent.HasField("mirror_parasitics")
        ],
    )


def _symmetry(package: circuit_pb2.Package) -> list[parity_pb2.ModuleSymmetry]:
    """Each netlist module's symmetry."""
    modules = {m.name: m for m in package.modules}
    return [
        _module_symmetry(package, modules, module)
        for module in package.modules
        if module.WhichOneof("body") == "netlist"
    ]


def _canonical(package: circuit_pb2.Package) -> parity_pb2.Canonical:
    """`package` canonical, encoded, or how it ended."""
    ended = _ended(
        "canonical",
        lambda: canonical.canonicalize(package).SerializeToString(deterministic=True),
    )
    return parity_pb2.Canonical(ending=ended.ending, package=ended.value or b"")


def _hashes(package: circuit_pb2.Package) -> list[parity_pb2.ModuleHash]:
    """Each module's hash, in the package's order, or how it ended."""
    answers = []
    for module in package.modules:
        ended = _ended(
            f"hash of {module.name}",
            functools.partial(canonical.module_hash, package, module.name),
        )
        answers.append(
            parity_pb2.ModuleHash(
                module=module.name, ending=ended.ending, hash=ended.value or ""
            )
        )
    return answers


def _problems(package: circuit_pb2.Package) -> parity_pb2.Problems:
    """Every rule that `package` breaks, in validation's words and order,
    or how it ended."""
    ended = _ended("problems", lambda: validate.problems(package))
    return parity_pb2.Problems(ending=ended.ending, problems=ended.value or [])


def python_answers(
    package: bytes,
    pdks: Sequence[Pdk],
    declarations: declarations_pb2.Declarations | None,
) -> parity_pb2.Answers:
    """What the Python answers of `package` on `pdks`, and of
    `declarations`."""
    decoded = circuit_pb2.Package.FromString(package)
    answers = parity_pb2.Answers(
        encoded=decoded.SerializeToString(deterministic=True),
        kinds=_kinds(),
        remade=_remade(decoded, pdks),
        intents=_intents(decoded),
        symmetry=_symmetry(decoded),
        canonical=_canonical(decoded),
        hashes=_hashes(decoded),
        problems=_problems(decoded),
    )
    if declarations is not None:
        answers.made.extend(_made_of(declarations, pdks))
        answers.expanded.extend(
            _expanded(f"expanded of intent {index}", intent)
            for index, intent in enumerate(declarations.intents)
        )
    return answers


def _split(intent: circuit_pb2.Intent) -> list[circuit_pb2.Intent]:
    """`intent`, or a matched group of each of its properties where it is
    a matched group of more than one."""
    if intent.WhichOneof("kind") != "match":
        return [intent]
    group = intent.match
    properties = [("geometry", value) for value in group.geometry] + [
        ("electrical", value) for value in group.electrical
    ]
    if not properties:
        return [intent]
    pieces = []
    for field, value in properties:
        piece = circuit_pb2.Intent()
        piece.CopyFrom(intent)
        del piece.match.geometry[:]
        del piece.match.electrical[:]
        getattr(piece.match, field).append(value)
        pieces.append(piece)
    return pieces


def _swap(
    pair: (
        circuit_pb2.SymmetryPair
        | circuit_pb2.MirroredPair
        | circuit_pb2.DifferentialPair
        | circuit_pb2.NetPair
    ),
) -> None:
    pair.a, pair.b = pair.b, pair.a


def scrambled(package: circuit_pb2.Package) -> circuit_pb2.Package:
    """`package` in another order that the canonical form discards: its
    modules, each netlist's nets, instances, devices and intents, each
    instance's connections, each matched group's members and each mirror
    parasitics' nets and excluded pairs reversed; each pair's two sides
    swapped; and each matched group split into a group of each of its
    properties. Ports, a waveform's points and every other field keep their
    order, and a matched group of no property stays as it is, as the
    canonical form keeps it as stated."""
    result = circuit_pb2.Package()
    result.CopyFrom(package)
    result.modules.reverse()
    for module in result.modules:
        if module.WhichOneof("body") != "netlist":
            continue
        netlist = module.netlist
        netlist.nets.reverse()
        netlist.instances.reverse()
        netlist.devices.reverse()
        for instance in netlist.instances:
            instance.connections.reverse()
        intents = [piece for intent in netlist.intents for piece in _split(intent)]
        del netlist.intents[:]
        netlist.intents.extend(reversed(intents))
        for intent in netlist.intents:
            kind = intent.WhichOneof("kind")
            if kind == "match":
                if intent.match.geometry or intent.match.electrical:
                    intent.match.members.reverse()
            elif kind == "symmetry":
                _swap(intent.symmetry)
            elif kind == "mirrored":
                _swap(intent.mirrored)
            elif kind == "differential_pair":
                _swap(intent.differential_pair)
            elif kind == "mirror_parasitics":
                parasitics = intent.mirror_parasitics
                parasitics.nets.reverse()
                parasitics.exclude_capacitances.reverse()
                for pair in parasitics.exclude_capacitances:
                    _swap(pair)
    return result


def _valid(package: bytes) -> bool:
    """Whether the Python's validation finds no problem in `package`."""
    try:
        return not validate.problems(circuit_pb2.Package.FromString(package))
    except (KeyError, ValueError):
        return False


def _fields(data: bytes) -> list[tuple[int, int, bytes, bytes]] | None:
    """Each field of an encoding: its number, its wire type, its value's
    bytes and the field's own; or None where `data` isn't one."""
    fields = []
    at = 0

    def varint() -> int:
        nonlocal at
        value = shift = 0
        while True:
            if at >= len(data):
                raise IndexError
            byte = data[at]
            at += 1
            value |= (byte & 0x7F) << shift
            shift += 7
            if not byte & 0x80:
                return value

    try:
        while at < len(data):
            start = at
            tag = varint()
            number, wire = tag >> 3, tag & 7
            if wire == 0:
                value_start = at
                varint()
            elif wire == 1:
                value_start = at
                at += 8
            elif wire == 2:
                length = varint()
                value_start = at
                at += length
            elif wire == 5:
                value_start = at
                at += 4
            else:
                return None
            if at > len(data):
                return None
            fields.append((number, wire, data[value_start:at], data[start:at]))
    except IndexError:
        return None
    return fields


# The two sides of a difference of the languages' answers.
_LANGUAGES = ("python", "rust")


def _wire_difference(
    descriptor: descriptor_lib.Descriptor,
    left: bytes,
    right: bytes,
    path: str,
    sides: tuple[str, str] = _LANGUAGES,
) -> str:
    """Where the encodings `left` and `right` of a message of `descriptor`
    first differ: the path of fields to it and both sides' bytes there, each
    side named by `sides`."""
    first, second = sides
    left_fields, right_fields = _fields(left), _fields(right)
    if left_fields is None or right_fields is None:
        return f"{path}: {first} {left.hex()} {second} {right.hex()}"
    for index, (p, r) in enumerate(zip(left_fields, right_fields, strict=False)):
        if p == r:
            continue
        field = descriptor.fields_by_number.get(p[0])
        name = field.name if field is not None else f"unknown field {p[0]}"
        where = f"{path}.{name} (field {p[0]}, at index {index} on the wire)"
        if (
            p[:2] == r[:2]
            and field is not None
            and field.message_type is not None
            and p[1] == 2
        ):
            return _wire_difference(field.message_type, p[2], r[2], where, sides)
        return f"{where}: {first} {p[3].hex()} {second} {r[3].hex()}"
    shorter, longer, side = (
        (right_fields, left_fields, first)
        if len(left_fields) > len(right_fields)
        else (left_fields, right_fields, second)
    )
    extra = longer[len(shorter)]
    return f"{path}: {side} has field {extra[0]} more: {extra[3].hex()}"


def _encoded_difference(
    left: bytes, right: bytes, sides: tuple[str, str] = _LANGUAGES
) -> str:
    """Where two encodings of a package first differ, each side named by
    `sides`."""
    package = circuit_pb2.Package.DESCRIPTOR
    assert package is not None
    first, second = sides
    width = max(len(first), len(second)) + 1
    at = next(
        (i for i, (p, r) in enumerate(zip(left, right, strict=False)) if p != r),
        min(len(left), len(right)),
    )
    return (
        f"the encodings differ at byte {at} of {len(left)} ({first}) and "
        f"{len(right)} ({second})\n"
        f"  {first + ':':<{width}} "
        f"{left[max(0, at - _CONTEXT) : at + _CONTEXT].hex()}\n"
        f"  {second + ':':<{width}} "
        f"{right[max(0, at - _CONTEXT) : at + _CONTEXT].hex()}\n"
        f"  first at "
        f"{_wire_difference(package, left, right, 'Package', sides)}"
    )


def _canonical_difference(
    left: parity_pb2.Canonical,
    right: parity_pb2.Canonical,
    sides: tuple[str, str] = _LANGUAGES,
) -> str:
    """How two canonical forms differ: in their endings, or where their
    encodings first differ."""
    if left.ending != right.ending:
        first, second = sides
        return (
            f"{first} ends {parity_pb2.Ending.Name(left.ending)}, "
            f"{second} {parity_pb2.Ending.Name(right.ending)}"
        )
    return _encoded_difference(left.package, right.package, sides)


def _problems_difference(
    left: parity_pb2.Problems,
    right: parity_pb2.Problems,
    sides: tuple[str, str] = _LANGUAGES,
) -> str:
    """How two answers of validation's problems differ: in their endings,
    or at the first problem that differs, each side's words as `repr`
    writes them, so that a space or a character that prints nothing
    shows."""
    first, second = sides
    if left.ending != right.ending:
        return (
            f"{first} ends {parity_pb2.Ending.Name(left.ending)}, "
            f"{second} {parity_pb2.Ending.Name(right.ending)}"
        )
    at = next(
        (
            i
            for i, (p, r) in enumerate(zip(left.problems, right.problems, strict=False))
            if p != r
        ),
        min(len(left.problems), len(right.problems)),
    )
    width = max(len(first), len(second)) + 1

    def word(problems: Sequence[str]) -> str:
        return repr(problems[at]) if at < len(problems) else "(none)"

    return (
        f"{len(left.problems)} ({first}) and {len(right.problems)} ({second}), "
        f"first differing at [{at}]:\n"
        f"  {first + ':':<{width}} {word(left.problems)}\n"
        f"  {second + ':':<{width}} {word(right.problems)}"
    )


def _text(value: message.Message) -> str:
    """`value` on one line; of an expanded intent, each intent decoded,
    with its bytes; of a module's symmetry, its images decoded."""
    if isinstance(value, parity_pb2.ModuleSymmetry):
        shown = parity_pb2.ModuleSymmetry()
        shown.CopyFrom(value)
        shown.ClearField("images")
        return (
            f"{text_format.MessageToString(shown, as_one_line=True)} images: "
            f"{parity_pb2.Ending.Name(value.images.ending)} "
            f"{{ {_decoded_images(value.images.bytes)} }}"
        )
    if not isinstance(value, parity_pb2.Expanded):
        return text_format.MessageToString(value, as_one_line=True)
    intents = "".join(
        f" intents {{ source: {sourced.source!r} intent: "
        f"{{ {_decoded(sourced.intent)} }} ({sourced.intent.hex()}) }}"
        for sourced in value.intents
    )
    return f"ending: {parity_pb2.Ending.Name(value.ending)}{intents}"


def _decoded_images(images: bytes) -> str:
    """Encoded images on one line, or that they don't decode."""
    try:
        return _text(net_images_pb2.NetImages.FromString(images))
    except message.DecodeError:
        return "(not images)"


def _decoded(intent: bytes) -> str:
    """An encoded intent on one line, or that it doesn't decode."""
    try:
        return _text(circuit_pb2.Intent.FromString(intent))
    except message.DecodeError:
        return "(not an intent)"


def differences(python: parity_pb2.Answers, rust: parity_pb2.Answers) -> list[str]:
    """Each answer that the two languages give differently, with both
    sides."""
    found = []
    if python.encoded != rust.encoded:
        found.append(f"encoded: {_encoded_difference(python.encoded, rust.encoded)}")
    if python.canonical != rust.canonical:
        found.append(
            f"canonical: {_canonical_difference(python.canonical, rust.canonical)}"
        )
    if python.problems != rust.problems:
        found.append(
            f"problems: {_problems_difference(python.problems, rust.problems)}"
        )
    for field in (
        "kinds",
        "remade",
        "made",
        "intents",
        "expanded",
        "symmetry",
        "hashes",
    ):
        python_items = getattr(python, field)
        rust_items = getattr(rust, field)
        for index in range(max(len(python_items), len(rust_items))):
            p = python_items[index] if index < len(python_items) else None
            r = rust_items[index] if index < len(rust_items) else None
            if p != r:
                found.append(
                    f"{field}[{index}]:\n"
                    f"  python: {_text(p) if p is not None else '(none)'}\n"
                    f"  rust:   {_text(r) if r is not None else '(none)'}"
                )
    return found


def unscrambled(
    original: parity_pb2.Answers, scrambled: parity_pb2.Answers
) -> list[str]:
    """Each answer of a valid package scrambled that differs from the
    package's in one language, where the canonical form is to undo the
    scrambling: the canonical form, and each module's hash, by the module,
    as the scrambling reverses the modules."""
    sides = ("as it is", "scrambled")
    found = []
    if original.canonical != scrambled.canonical:
        found.append(
            "canonical: "
            + _canonical_difference(original.canonical, scrambled.canonical, sides)
        )
    original_hashes = sorted(original.hashes, key=lambda each: each.module)
    scrambled_hashes = sorted(scrambled.hashes, key=lambda each: each.module)
    for index in range(max(len(original_hashes), len(scrambled_hashes))):
        o = original_hashes[index] if index < len(original_hashes) else None
        s = scrambled_hashes[index] if index < len(scrambled_hashes) else None
        if o != s:
            found.append(
                f"hashes, by module, [{index}]:\n"
                f"  as it is:  {_text(o) if o is not None else '(none)'}\n"
                f"  scrambled: {_text(s) if s is not None else '(none)'}"
            )
    return found


@dataclass(frozen=True)
class _Input:
    """An input of the test: a package, the PDKs that it is answered on and
    the declarations, if any."""

    name: str
    package: bytes
    descriptors: tuple[Path, ...]
    declarations: Path | None


def _located(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"cannot find {path} in the runfiles")
    return Path(located)


def _pdk(path: Path) -> Pdk:
    return Pdk(pdk_pb2.Pdk.FromString(path.read_bytes()))


def _rust_answers(
    program: Path, input_: _Input, directory: Path
) -> parity_pb2.Answers | str:
    """What `circuit_answers` answers of `input_`, or why it failed."""
    package = directory / "package.binpb"
    package.write_bytes(input_.package)
    output = directory / "answers.binpb"
    command = [
        str(program),
        f"--package={package}",
        *(f"--pdk={path}" for path in input_.descriptors),
        f"--output={output}",
    ]
    if input_.declarations is not None:
        command.append(f"--declarations={input_.declarations}")
    run = subprocess.run(command, capture_output=True, text=True, check=False)
    if run.returncode != 0:
        return f"circuit_answers exited {run.returncode}: {run.stderr.strip()}"
    return parity_pb2.Answers.FromString(output.read_bytes())


def _check(program: Path, input_: _Input) -> list[str]:
    """Each difference of the two languages' answers of `input_`, and of
    it scrambled where it is valid, or why it couldn't be answered; and, of
    it scrambled, each answer that the canonical form is to make its own
    but doesn't, in either language."""
    inputs = [input_]
    if _valid(input_.package):
        inputs.append(
            _Input(
                f"{input_.name}, scrambled",
                scrambled(
                    circuit_pb2.Package.FromString(input_.package)
                ).SerializeToString(deterministic=True),
                input_.descriptors,
                input_.declarations,
            )
        )
    failures = []
    answered: list[tuple[parity_pb2.Answers, parity_pb2.Answers]] = []
    for each in inputs:
        pdks = [_pdk(path) for path in each.descriptors]
        declarations = (
            declarations_pb2.Declarations.FromString(each.declarations.read_bytes())
            if each.declarations is not None
            else None
        )
        try:
            python = python_answers(each.package, pdks, declarations)
        except _Raised as raised:
            failures.append(f"{each.name}: {raised}")
            continue
        with tempfile.TemporaryDirectory() as directory:
            rust = _rust_answers(program, each, Path(directory))
        if isinstance(rust, str):
            failures.append(f"{each.name}: {rust}")
            continue
        failures += [f"{each.name}: {found}" for found in differences(python, rust)]
        answered.append((python, rust))
    if len(answered) == len(inputs) == 2:
        (python, rust), (python_scrambled, rust_scrambled) = answered
        for language, original, scrambled_ in (
            ("python", python, python_scrambled),
            ("rust", rust, rust_scrambled),
        ):
            failures += [
                f"{input_.name}, scrambled, in {language}: {found}"
                for found in unscrambled(original, scrambled_)
            ]
    return failures


def _circuit(argument: str) -> tuple[str, str]:
    package, separator, descriptor = argument.partition(":")
    if not separator or not package or not descriptor:
        raise argparse.ArgumentTypeError(
            f"a circuit is <package>:<its PDK's descriptor>, not {argument!r}"
        )
    return package, descriptor


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--circuit_answers", required=True)
    parser.add_argument("--circuit", action="append", default=[], type=_circuit)
    parser.add_argument("--pdk", action="append", default=[])
    parser.add_argument("--package", action="append", default=[])
    parser.add_argument("--request", action="append", default=[])
    args = parser.parse_args(argv)
    program = _located(args.circuit_answers)
    descriptors = tuple(_located(path) for path in args.pdk)
    inputs = [
        _Input(package, _located(package).read_bytes(), (_located(descriptor),), None)
        for package, descriptor in args.circuit
    ]
    inputs += [
        _Input(package, _located(package).read_bytes(), descriptors, None)
        for package in args.package
    ]
    inputs += [
        _Input(request, b"", descriptors, _located(request)) for request in args.request
    ]
    if not inputs:
        parser.error("no input: give a --circuit, a --package or a --request")
    failures = []
    for input_ in inputs:
        failures += _check(program, input_)
    for failure in failures:
        print(failure, file=sys.stderr)
    answered = len(inputs)
    if failures:
        print(
            f"{len(failures)} differences in the answers of {answered} inputs",
            file=sys.stderr,
        )
        return 1
    print(f"the two languages answer {answered} inputs alike")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
