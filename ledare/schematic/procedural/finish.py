"""The finish of a schematic script: the circuit from its declarations.

The host, `script_declarations`, evaluates a script in one variant of its
block and writes what the script stated, `Declarations`
(declarations.proto); the finish makes the circuit from them, the PDK's
descriptor and the children's circuits, by replaying them on today's `Pdk`,
`Netlist` and intents, so that nothing is written twice: each device from
its class, with the class's checks of its size and the grid; each preset
expanded into its intents; the module, named by its content's hash; the
package, canonical and validated (proposals/procedural_schematics.md, "The
finish's replay").

An error of a part or an intent is a `ScriptError` at the place of the
declaration that made it, rendered as the host renders its own:
`path:line:column:`, the message, the line with carets under the call, and
then each caller with `called here`. Validation's, which reads the module
whole, stands at no place: `path:` and its problems.
"""

from __future__ import annotations

import re
from collections.abc import Mapping
from fractions import Fraction

from ledare.circuit import circuit_pb2
from ledare.circuit.validate import CircuitError
from ledare.pdk.pdk import Pdk, PdkError
from ledare.schematic import intents
from ledare.schematic.intents import (
    Aggressor,
    AgingCritical,
    DummySwitch,
    EqualCouplingPerUnit,
    ForwardBiased,
    GroupIntent,
    Intent,
    Mirrored,
    ParasiticSymmetry,
    ResistanceCritical,
    Sensitive,
    SpeedCritical,
    Symmetric,
    WiringDropMatch,
)
from ledare.schematic.parts import Part
from ledare.schematic.procedural import declarations_pb2
from ledare.schematic.schematic import (
    Block,
    Edge,
    Netlist,
    NoConnect,
    PortSpec,
    SchematicError,
    no_connect,
)


class ScriptError(SchematicError):
    """An error of a schematic script, rendered at its place in the script
    as the host renders its own: what its host found, or what the finish
    found of a declaration or of the module."""


def _snake_case(name: str) -> str:
    """A class's name in snake case: "EndDummies" is "end_dummies"."""
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


# The geometric intents that a preset's `without` names, and that a group
# property's word states alone, by their names in snake case.
_GEOMETRIC: Mapping[str, type[GroupIntent]] = {
    _snake_case(kind.__name__): kind for kind in intents.GEOMETRIC
}

# The electrical intents that a preset's `electrical` names, in place of
# the preset's own, and that a group property's word states alone.
_ELECTRICAL_KINDS: tuple[type[WiringDropMatch | EqualCouplingPerUnit], ...] = (
    WiringDropMatch,
    EqualCouplingPerUnit,
)
_ELECTRICAL: Mapping[str, WiringDropMatch | EqualCouplingPerUnit] = {
    _snake_case(kind.__name__): kind() for kind in _ELECTRICAL_KINDS
}

# Every group property by its word: the one table of the names that a
# preset's `without` and `electrical` give and the group words' kinds.
_GROUPS: Mapping[str, type[GroupIntent]] = {
    **_GEOMETRIC,
    **{_snake_case(kind.__name__): kind for kind in _ELECTRICAL_KINDS},
}

_EDGES: Mapping[int, Edge] = {
    circuit_pb2.Port.TOP: "top",
    circuit_pb2.Port.BOTTOM: "bottom",
    circuit_pb2.Port.LEFT: "left",
    circuit_pb2.Port.RIGHT: "right",
}


def _span(path: str, text: str, span: declarations_pb2.Span, message: str) -> str:
    """`message` at `span` of `text`, as the host's `frontend::render`
    renders one: `path:line:column:`, the message, the span's first line
    and carets under the span on it, at least one."""
    lines = text.split("\n")
    line = lines[span.line - 1] if 0 < span.line <= len(lines) else ""
    end = span.end_column if span.end_line == span.line else len(line) + 1
    width = max(end - span.column, 1)
    return (
        f"{path}:{span.line}:{span.column}: {message}\n"
        f"{line}\n{' ' * (span.column - 1)}{'^' * width}\n"
    )


def render(path: str, text: str, place: declarations_pb2.Place, message: str) -> str:
    """`message` at `place` in the script `text`, which `path` names, as the
    host renders an error: at its call, and then each caller with `called
    here`, the innermost first; or `path:` and the message where `place`
    has no call."""
    if not place.HasField("call"):
        return f"{path}: {message}\n"
    return _span(path, text, place.call, message) + "".join(
        _span(path, text, caller, "called here") for caller in place.callers
    )


def _error(
    declarations: declarations_pb2.Declarations,
    text: str,
    place: declarations_pb2.Place | None,
    message: str,
) -> ScriptError:
    """A ScriptError of `message` at `place`, or at no place for None."""
    rendered = (
        f"{declarations.script}: {message}\n"
        if place is None
        else render(declarations.script, text, place, message)
    )
    return ScriptError(rendered.removesuffix("\n"))


def _device(pdk: Pdk, device: declarations_pb2.Device) -> Part:
    """The part that `device` states, made by its class on `pdk`, which
    checks its size and the grid."""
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
            raise ValueError(
                f"a device of no kind that the finish knows ({device.kind}); the "
                "declarations aren't the host's"
            )


def _pins(part: str, pins: list[declarations_pb2.Pin]) -> dict[str, str | NoConnect]:
    """Each pin's net, or `no_connect()` for one left open: unnamed where
    its net is the one that the host names by its part and pin."""
    return {
        pin.pin: (
            (no_connect() if pin.net == f"{part}.{pin.pin}" else no_connect(pin.net))
            if pin.open
            else pin.net
        )
        for pin in pins
    }


def _preset(word: str, preset: declarations_pb2.Preset) -> tuple[Intent, ...]:
    """The intents of the matching preset `word` that `preset` states, by
    intents.py's helper of its name. Raises ValueError, in the helper's
    words or for a name of `without` or `electrical` that is no geometric
    or electrical intent."""
    without: list[type[GroupIntent]] = []
    for name in preset.without:
        kind = _GEOMETRIC.get(name)
        if kind is None:
            raise ValueError(
                f"{word}: `without` names `{name}`, which is no geometric intent: "
                f"they are {', '.join(_GEOMETRIC)}"
            )
        without.append(kind)
    helper = {
        "precise_match": intents.precise_match,
        "moderate_match": intents.moderate_match,
        "minimal_match": intents.minimal_match,
    }[word]
    if not preset.HasField("electrical"):
        return helper(tuple(preset.members), without=tuple(without))
    electrical: list[WiringDropMatch | EqualCouplingPerUnit] = []
    for name in preset.electrical.names:
        item = _ELECTRICAL.get(name)
        if item is None:
            raise ValueError(
                f"{word}: `electrical` names `{name}`, which is no electrical "
                f"intent: they are {' and '.join(_ELECTRICAL)}"
            )
        electrical.append(item)
    return helper(
        tuple(preset.members), electrical=tuple(electrical), without=tuple(without)
    )


# The net classifications by their words.
_NETS: Mapping[
    str, type[Sensitive | Aggressor | SpeedCritical | ResistanceCritical]
] = {
    "sensitive": Sensitive,
    "aggressor": Aggressor,
    "speed_critical": SpeedCritical,
    "resistance_critical": ResistanceCritical,
}


def _intents(intent: declarations_pb2.DeclaredIntent) -> tuple[Intent, ...]:
    """The intents that `intent` states. Raises ValueError as `_preset`
    does, as a declaration of intents.py refuses its values, and for a
    group of no property that the finish knows; and ZeroDivisionError for
    a dummy switch's ratio over 0, which the host refuses."""
    word = intent.WhichOneof("intent")
    match word:
        case "precise_match" | "moderate_match" | "minimal_match":
            return _preset(word, getattr(intent, word))
        case "symmetric":
            return (Symmetric((intent.symmetric.a, intent.symmetric.b)),)
        case "mirrored":
            return (Mirrored((intent.mirrored.a, intent.mirrored.b)),)
        case "sensitive" | "aggressor" | "speed_critical" | "resistance_critical":
            return (_NETS[word](getattr(intent, word).net),)
        case "forward_biased":
            biased = intent.forward_biased
            return (ForwardBiased(biased.device, biased.terminal, biased.why),)
        case "dummy_switch":
            dummy = intent.dummy_switch
            return (
                DummySwitch(
                    dummy.dummy,
                    switch=dummy.switch,
                    node=dummy.node,
                    ratio=Fraction(dummy.numerator, dummy.denominator),
                ),
            )
        case "group":
            kind = _GROUPS.get(intent.group.kind)
            if kind is None:
                raise ValueError(
                    f"a group of no property that the finish knows "
                    f"({intent.group.kind}); the declarations aren't the host's"
                )
            return (kind(tuple(intent.group.members)),)
        case "parasitic_symmetry":
            value = intent.parasitic_symmetry
            return (
                ParasiticSymmetry(
                    nets=tuple(value.nets),
                    capacitance=value.capacitance,
                    resistance=value.resistance,
                    exclude_capacitances=tuple(
                        (pair.a, pair.b) for pair in value.exclude_capacitances
                    ),
                ),
            )
        case "aging_critical":
            return (AgingCritical(intent.aging_critical.device),)
        case _:
            raise ValueError(
                f"an intent of no word that the finish knows ({word}); the "
                "declarations aren't the host's"
            )


def _part(
    pdk: Pdk, part: declarations_pb2.Part, children: Mapping[str, Block]
) -> tuple[Part, list[declarations_pb2.Pin]]:
    """The part that `part` places, a device made on `pdk` or the child's
    block of `children`, and its pins. Raises PdkError for a class or a
    size that `pdk` refuses, and ValueError for a child that `children`
    lacks."""
    which = part.WhichOneof("part")
    if which == "device":
        return _device(pdk, part.device), list(part.device.pins)
    if which == "instance":
        block = children.get(part.instance.child)
        if block is None:
            raise ValueError(
                f"{part.name} places the child `{part.instance.child}`, which the "
                f"finish isn't given: it is given {', '.join(sorted(children))}"
            )
        return block, list(part.instance.pins)
    raise ValueError(
        f"{part.name} is no device or instance; the declarations aren't the host's"
    )


def _port(declared: declarations_pb2.DeclaredPort) -> PortSpec:
    """The port that `declared` states, as its word's helper makes it."""
    port = declared.port
    return PortSpec(
        port.name,
        port.direction,
        port.role,
        _EDGES.get(port.edge),
        port.complement,
        declared.no_connect,
    )


def finish(
    declarations: declarations_pb2.Declarations,
    text: str,
    pdk: Pdk,
    children: Mapping[str, Block],
) -> Block:
    """The block that `declarations` state, the host's of the script
    `text`, on `pdk`, each instance of a child placing the block of its
    field of `children`.

    Raises ScriptError at the declaration's place for a part whose class
    or size `pdk` refuses (`PdkError`), or that can't be placed
    (`SchematicError`), and for an intent that its helper refuses
    (`ValueError`); and at no place for the module that validation refuses
    (`CircuitError`), or whose nets `Netlist.build` refuses, which the host
    checked already. Raises ValueError for an instance of a child that
    `children` lacks, which the caller gave other children than the
    host."""
    netlist = Netlist()
    for part in declarations.parts:
        try:
            made, pins = _part(pdk, part, children)
            netlist.place(part.name, made, _pins(part.name, pins))
        except (PdkError, SchematicError) as error:
            raise _error(declarations, text, part.place, str(error)) from error
    for intent in declarations.intents:
        try:
            netlist.add_intents(*_intents(intent))
        except ValueError as error:
            raise _error(declarations, text, intent.place, str(error)) from error
    try:
        return netlist.build(
            declarations.module, [_port(port) for port in declarations.ports]
        )
    except (CircuitError, SchematicError) as error:
        raise _error(declarations, text, None, str(error)) from error
