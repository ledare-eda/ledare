# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The SPICE text of a module of external SPICE (`ExternalSpice.spice`), as
Ledare reads it and writes it into the decks that ngspice simulates.

Ledare doesn't pass the text through. It parses it by a strict grammar of
what its producers write: Magic's extracted netlists, as the layout's
extraction names their nets and gives their transistors their diffusion
(ledare/layout/extraction.py), and what tools derive from them by
dropping, rewiring or rescaling cards (`extracted.diagnostic`). Its
vocabulary is theirs, as an allowlist of cards, of each cell's parameters,
which the PDK's descriptor states (`vocabulary`), and of each value's
forms, and it refuses anything else, naming the module and the line. The
extraction parses Magic's text by it before anything reads it, every reader
of an extracted netlist reads the cards that it parsed, and the netlister
writes them (`Spice.lines`), so that ngspice reads only text that Ledare
wrote, in a form whose meaning to ngspice Ledare's readers take alike
(decisions/netlists_and_simulation.md).

The grammar:

- The text is printable ASCII and newlines: no carriage return, tab, byte
  order mark, other control character or non-ASCII byte.
- A line that is empty, or begins with "*", is a comment line, which is
  never written into a deck. Ledare's marks are its own comment lines
  (ledare/layout/extracted_marks.py).
- The text holds one subcircuit: `.subckt <name> <pin>...`, continued only
  by `+ <pin>...` lines right after it, then element cards, then `.ends` or
  `.ends <name>`, with nothing but comment lines before and after it. Its
  name is letters, digits and "_", beginning with a letter, and none that
  ngspice reads otherwise (`reserved_subcircuit`), which the netlister
  refuses too for every subcircuit that it writes.
- An element card's words are separated by one blank, with none before the
  first or after the last, and its first is its name: R, C, X or D, then
  letters, digits and "_". After the last word, a blank, a ";" and anything
  else are an end comment, which isn't written.
  - An R or a C card is its name, its two nodes and its value, without a
    parameter: ngspice takes a resistor's `r=`, `m=` or `scale=`, or a
    capacitor's `m=`, as changing it, which Ledare's readers of its value
    wouldn't.
  - An X card is its name, its nodes and its cell, the subcircuit that it
    instantiates, then its parameters, `<name>=<value>`: the cell is one of
    the PDK's (`Vocabulary.subcircuits`), and each parameter one that the
    cell's card may carry. ngspice takes an instance's parameter in place
    of any of the subcircuit's own of that name, which it may compute for
    itself, as a `.param` of its body: `ledare_stress_on` would turn
    Ledare's estimate of the stress off. No parameter begins with
    `ledare_stress`, which only the netlister writes (stress.PARAMETER).
  - A D card is its name, its anode, its cathode and its model, a diode of
    the PDK's that is a model rather than a subcircuit
    (`Vocabulary.models`), then its parameters, as an X card's.
- A node or a pin is names of letters, digits and "_", the first beginning
  with a letter or "_", joined by "." (`XX1.mid`, `out.t3`), as the
  schematic's nets and Magic's resistor networks name them; in Magic's own
  text, before the extraction names its nets, a name that Magic made up
  ends in "#" (`parse`'s `generated`). Not:
  - `gnd`, in any case, which ngspice takes as the global ground, as it
    does `0`;
  - `temper`, in any case, on which ngspice 47 crashes: it takes it for
    an expression's temperature and looks before it for the expression's
    "{" (inpcom.c, `inp_temper_compat`);
  - one whose first name is an X card's, in any case: ngspice names a node
    inside an instance by the instance's name and its own, `x0.d` for `d`
    in X0, and would join the two.
- A value, of an R or a C card or of a parameter, is a number: at most 21
  digits, with one "." between two of them or none, then perhaps an
  exponent, "e", a sign and one or two digits, then perhaps a scale's suffix:
  none on an R card, whose value ngspice reads otherwise (`4k7`, and
  neither `f` nor `a`), and "f", "p", "n", "u" or "m" on a C card and a
  parameter, all in lower case. Magic's ext2spice chooses those values'
  suffixes by their magnitude (`esSIvalue`), so an area under about
  0.1 um^2 is in femto, `93.59999f`, one over about 100 um^2 in nano, a
  length over about 100 um in milli and a capacitance over about 100 pF
  in nano. An R card's is at least 1 milliohm,
  Magic's least, as ngspice raises a resistance below 1e-12 ohm to it. Its producers write no more (Magic's `%g`,
  Python's `.9g`, `.6g`, `repr` and `.17g`, which writes 21 digits at most),
  and an exponent of two digits at most keeps every value well inside a
  double's normal range wherever ngspice reads it, as a third wouldn't
  (`0e309` is a NaN in a C card's value and 0 in a parameter).
- ngspice reads names regardless of case, so no two cards' names, no two
  nodes or pins, and no two parameters of a card differ in case alone, and
  no pin is twice.

Ledare reads a number (`number`) as Python reads its digits and exponent,
times its suffix's scale. That is ngspice's reading of an X card's
parameter (numparam's `fetchnumber`), to the bit; it reads a card's value
and a D card's parameter as the integer of the digits times pow(10, n)
(`INPevaluate`), which differs from it in the last bits of a double, by at
most 6.5e-16 relative over a million spellings within the bounds, and the
test holds each to 2e-15 (ledare/sim/external_spice_ngspice_test.py).
Nothing that the grammar or the stress decides rests on those bits
(decisions/netlists_and_simulation.md).
"""

from __future__ import annotations

import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass

from ledare.pdk import pdk as pdk_lib

_NAME = re.compile(r"[RCXD][A-Za-z0-9_]*")
_CELL = re.compile(r"[A-Za-z][A-Za-z0-9_]*")
_NODE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z0-9_]+)*")
# A name that Magic made up, which the extraction renames (`parse`).
_GENERATED = re.compile(r"[A-Za-z_][A-Za-z0-9_]*#")
_NUMBER = re.compile(r"(\d+)(?:\.(\d+))?(?:e[+-]\d\d?)?(f|p|n|u|m)?", re.ASCII)
# The most digits of a number.
_DIGITS = 21
# A number's scale's suffix, which a C card's value and a parameter may
# have and an R card's value may not: those of Magic's `esSIvalue` from
# femto to milli, which choose it by the value's magnitude. Its `k` and
# `G`, which values of 1000 and more take, are refused: no size, area or
# capacitance of a layout reaches them, and ngspice reads an R card's `k`
# otherwise (`4k7`).
# Each suffix's power of ten.
_POWERS = {"": 0, "m": -3, "u": -6, "n": -9, "p": -12, "f": -15}
# The least resistance of an R card, in ohms: Magic's least as the
# extraction sets it (`extresist minres 1`, in milliohms), far above
# ngspice's, 1e-12, to which it raises a resistor's below it (resparam.c,
# RESMIN).
_LEAST_OHMS = 1e-3
# The nodes that ngspice takes as the global ground, and the identifiers
# that it reads otherwise, in lower case.
_GROUND = ("0", "gnd")
_RESERVED = ("temper",)
# The names of a subcircuit that ngspice reads otherwise, in lower case,
# each with the reason (`reserved_subcircuit`).
_SUBCIRCUITS = {
    "temper": (
        "on which ngspice 47 crashes, as it reads it in an X card as an "
        "expression's temperature (inpcom.c, `inp_temper_compat`)"
    ),
    "gnd": (
        "which ngspice reads as the global ground's, 0, in an X card but not "
        "in the .subckt card, so that the instance finds no subcircuit"
    ),
    "0": "the global ground's",
}
# What the names of the parameters that only the netlister writes begin
# with, which Ledare's copies of the models take (stress.PARAMETER).
NETLISTER = "ledare_stress"


class SpiceError(ValueError):
    """A module's text outside the grammar."""


@dataclass(frozen=True)
class Vocabulary:
    """The cells that an X or a D card may instantiate, the PDK's, each
    with the parameters that the card may give it, by the cell's name: the
    subcircuits, of X cards, and the models, of D cards."""

    subcircuits: Mapping[str, frozenset[str]]
    models: Mapping[str, frozenset[str]]


def vocabulary(pdk: pdk_lib.Pdk | None) -> Vocabulary:
    """The cells and the parameters of `pdk`'s descriptor's classes, as an
    extracted netlist writes them: each MOSFET class's cells with the
    simulator's configuration's `mosfet_parameters` (`pdk.simulation_of`,
    ledare/pdk/simulation.proto), each resistor's cell and each
    capacitor's, and its extracted cell, with their `SpiceGeometry`'s
    width and length, and each diode's cell with its `DiodeSpice`'s area
    and perimeter, a subcircuit's or a model's. None without a PDK."""
    if pdk is None:
        return Vocabulary({}, {})
    mosfets = frozenset(pdk_lib.simulation_of(pdk).mosfet_parameters)
    descriptor = pdk.descriptor
    subcircuits: dict[str, frozenset[str]] = {}
    models: dict[str, frozenset[str]] = {}
    for device_class in descriptor.device_classes:
        for mosfet in (device_class.nmos, device_class.pmos):
            subcircuits[mosfet.cell] = mosfets
    for resistor in descriptor.resistor_classes:
        subcircuits[resistor.cell] = _named(resistor.spice.width, resistor.spice.length)
    for capacitor in descriptor.capacitor_classes:
        for cell in (capacitor.cell, capacitor.extracted_cell):
            if cell:
                subcircuits[cell] = _named(
                    capacitor.spice.width, capacitor.spice.length
                )
    for diode in descriptor.diode_classes:
        cells = subcircuits if diode.spice.subcircuit else models
        cells[diode.cell] = _named(diode.spice.area, diode.spice.perimeter)
    for cell, parameters in [*subcircuits.items(), *models.items()]:
        for parameter in parameters:
            if parameter.lower().startswith(NETLISTER):
                raise ValueError(
                    f"{pdk.name}: {cell} may be given {parameter}, but only the "
                    f"netlister writes a parameter whose name begins with {NETLISTER}"
                )
    return Vocabulary(subcircuits, models)


def _named(*names: str) -> frozenset[str]:
    return frozenset(name for name in names if name)


def number(value: str, power: int = 0) -> float:
    """`value`, a number of the grammar, as Ledare reads it, in units of
    10**`power`: its digits and its exponent as Python reads them, times
    the power of ten that its suffix leaves (see the module's docstring)."""
    found = _NUMBER.fullmatch(value)
    if found is None or _digits(found) > _DIGITS:
        raise SpiceError(f"{value!r} isn't a number")
    suffix = found.group(3) or ""
    mantissa = value[: len(value) - len(suffix)]
    return float(mantissa) * float(f"1e{_POWERS[suffix] - power}")


def _digits(found: re.Match[str]) -> int:
    return len(found.group(1)) + len(found.group(2) or "")


@dataclass(frozen=True)
class Card:
    """An element card: its words, as read, without its end comment; the
    number of its line in the text; and its end comment, with the blank
    before its ";", or none."""

    words: tuple[str, ...]
    line: int
    comment: str = ""

    @property
    def name(self) -> str:
        return self.words[0]

    @property
    def kind(self) -> str:
        """Its kind: R, C, X or D."""
        return self.words[0][0]

    @property
    def positional(self) -> tuple[str, ...]:
        """Its words before its parameters: its name, its nodes, and its
        value, its cell or its model."""
        return tuple(word for word in self.words if "=" not in word)

    @property
    def nodes(self) -> tuple[str, ...]:
        return self.positional[1:-1]

    @property
    def cell(self) -> str:
        """An X card's cell, or a D card's model."""
        return self.positional[-1]

    @property
    def value(self) -> str:
        """An R or a C card's value."""
        return self.positional[-1]

    @property
    def parameters(self) -> dict[str, str]:
        """Its parameters' values, by their names."""
        return {
            name: value
            for name, _, value in (
                word.partition("=") for word in self.words if "=" in word
            )
        }

    def text(self) -> str:
        """The card as the text writes it."""
        return " ".join(self.words) + self.comment


@dataclass(frozen=True)
class Spice:
    """A module's text, parsed: its comment lines before its subcircuit;
    its subcircuit's name and pins, and how many of them each line of its
    `.subckt` card has, the first's and each `+` line's; its element cards,
    with any comment lines between them; its `.ends` card's words; and its
    comment lines after that, the last empty where the text ends in a
    newline."""

    head: tuple[str, ...]
    subckt: str
    pins: tuple[str, ...]
    widths: tuple[int, ...]
    body: tuple[Card | str, ...]
    ends: tuple[str, ...]
    tail: tuple[str, ...]

    @property
    def cards(self) -> tuple[Card, ...]:
        return tuple(item for item in self.body if isinstance(item, Card))

    @property
    def comments(self) -> str:
        """Its comment lines, each with its newline, in order."""
        body = [item for item in self.body if isinstance(item, str)]
        return "".join(f"{line}\n" for line in [*self.head, *body, *self.tail])

    def lines(self, cards: Sequence[Sequence[str]] | None = None) -> list[str]:
        """The lines that ngspice reads: the `.subckt` card on one line,
        each element card's words, or those of `cards` in their place,
        separated by one blank, and the `.ends` card."""
        written = [card.words for card in self.cards] if cards is None else cards
        return [
            " ".join([".subckt", self.subckt, *self.pins]),
            *(" ".join(words) for words in written),
            " ".join(self.ends),
        ]

    def text(self) -> str:
        """The whole text, its comment lines and its cards' end comments
        too, as it was read where nothing changed."""
        header: list[str] = []
        start = 0
        for index, width in enumerate(self.widths):
            first = [".subckt", self.subckt] if index == 0 else ["+"]
            header.append(" ".join([*first, *self.pins[start : start + width]]))
            start += width
        return "\n".join(
            [
                *self.head,
                *header,
                *(item if isinstance(item, str) else item.text() for item in self.body),
                " ".join(self.ends),
                *self.tail,
            ]
        )


def reserved_subcircuit(name: str) -> str | None:
    """Why a subcircuit named `name`, as a `.subckt` card and the X cards of
    its instances name it, isn't what ngspice reads, or None where it is:
    `temper`, `gnd` and `0`, in any case. The grammar refuses a text's, and
    the netlister every subcircuit's that it writes (spice_writer.rs), as a
    probe of every identifier that ngspice 47's parsers give a meaning to
    found these alone in that place."""
    return _SUBCIRCUITS.get(name.lower())


def _words(module: str, number_: int, line: str) -> list[str]:
    """The words of line `number_`, `line`, of a card."""
    words = line.split(" ")
    if "" in words:
        raise SpiceError(
            f"{module}: line {number_} has a blank where the grammar has none: {line!r}"
        )
    return words


def _element(
    module: str, number_: int, line: str, vocabulary: Vocabulary, generated: bool
) -> Card:
    """Line `number_`, `line`, read as an element card."""
    body, blank, comment = line.partition(" ;")
    if not blank and ";" in line:
        raise SpiceError(
            f"{module}: line {number_} has a ';' that doesn't begin an end "
            f"comment: {line!r}"
        )
    words = _words(module, number_, body)

    def refuse(what: str) -> SpiceError:
        return SpiceError(f"{module}: line {number_} {what}: {line!r}")

    if not _NAME.fullmatch(words[0]):
        raise refuse(
            "isn't an element card of the grammar, whose name begins with R, C, "
            "X or D and is letters, digits and _"
        )
    positional = [word for word in words if "=" not in word]
    if positional != words[: len(positional)]:
        raise refuse("has a positional word after a parameter")
    kind = words[0][0]
    allowed: frozenset[str] = frozenset()
    if kind in "RC":
        if len(positional) != 4:
            raise refuse(f"is an {kind} card without two nodes and a value")
        _check_value(kind, positional[3], refuse)
        if kind == "R" and number(positional[3]) < _LEAST_OHMS:
            raise refuse(
                f"has a resistance below {_LEAST_OHMS:g} ohm, the least that the "
                "grammar has"
            )
        if len(words) > 4:
            raise refuse(
                f"gives an {kind} card a parameter, which the grammar has none of"
            )
    elif kind == "X":
        if len(positional) < 3:
            raise refuse("is an X card without its nodes and its cell")
        cell = positional[-1]
        if cell not in vocabulary.subcircuits:
            raise refuse(f"instantiates {cell}, which isn't one of the PDK's cells")
        allowed = vocabulary.subcircuits[cell]
    else:
        if len(positional) != 4:
            raise refuse("is a D card without its anode, its cathode and its model")
        model = positional[-1]
        if model not in vocabulary.models:
            raise refuse(f"is of {model}, which isn't one of the PDK's diodes' models")
        allowed = vocabulary.models[model]
    for node in positional[1 : 3 if kind in "RCD" else -1]:
        _check_node(module, number_, line, node, generated)
    seen: set[str] = set()
    for word in words[len(positional) :]:
        name, _, value = word.partition("=")
        if name.lower().startswith(NETLISTER):
            raise refuse(
                f"gives {name}, a parameter of the netlister's own, which only it "
                "writes"
            )
        if name not in allowed:
            raise refuse(
                f"gives {name}, which isn't one of the parameters that the grammar "
                f"gives {positional[-1]} ({', '.join(sorted(allowed)) or 'none'})"
            )
        if name in seen:
            raise refuse(f"gives {name} twice")
        seen.add(name)
        _check_value(kind, value, refuse)
    return Card(tuple(words), number_, blank + comment)


def _check_value(kind: str, value: str, refuse: Callable[[str], SpiceError]) -> None:
    """That `value` is a number of the grammar, of a card of `kind`'s value
    or parameter; else `refuse`'s error."""
    found = _NUMBER.fullmatch(value)
    if found is None or _digits(found) > _DIGITS:
        raise refuse(f"has a value that isn't a number of the grammar: {value}")
    if kind == "R" and found.group(3):
        raise refuse(
            "has a value whose scale's suffix the grammar doesn't have on an R card "
            f"(none): {value}"
        )


def _check_node(
    module: str, number_: int, line: str, node: str, generated: bool
) -> None:
    if not _NODE.fullmatch(node) and not (generated and _GENERATED.fullmatch(node)):
        raise SpiceError(
            f"{module}: line {number_} has a node outside the grammar: {node}: {line!r}"
        )
    if node.lower() in _GROUND:
        raise SpiceError(
            f"{module}: line {number_} has the node {node}, which ngspice takes "
            f"as the global ground: {line!r}"
        )
    if node.lower() in _RESERVED:
        raise SpiceError(
            f"{module}: line {number_} has the node {node}, which ngspice reads as "
            f"an expression's temperature: {line!r}"
        )


def parse(
    module: str, text: str, vocabulary: Vocabulary, generated: bool = False
) -> Spice:
    """`text`, the SPICE text of module `module`, parsed by the grammar (see
    the module's docstring), with the cells of `vocabulary`; with
    `generated`, Magic's own text, whose nodes may have the names that it
    made up. Raises SpiceError, naming the module and the line, where the
    text is outside the grammar."""
    bad = re.search(r"[^\n\x20-\x7e]", text)
    if bad is not None:
        number_ = text.count("\n", 0, bad.start()) + 1
        raise SpiceError(
            f"{module}: line {number_} has the character {bad.group()!r}, which "
            "the grammar doesn't have"
        )
    head: list[str] = []
    header: list[str] | None = None
    pins: list[str] = []
    widths: list[int] = []
    body: list[Card | str] = []
    ends: list[str] | None = None
    tail: list[str] = []
    continuing = False
    for number_, line in enumerate(text.split("\n"), start=1):
        if not line or line.startswith("*"):
            continuing = False
            (head if header is None else body if ends is None else tail).append(line)
            continue
        if ends is not None:
            raise SpiceError(
                f"{module}: line {number_} follows the subcircuit's .ends: {line!r}"
            )
        words = _words(module, number_, line)
        if words[0] == "+":
            if not continuing:
                raise SpiceError(
                    f"{module}: line {number_} continues no .subckt card right "
                    f"before it: {line!r}"
                )
            for pin in words[1:]:
                _check_node(module, number_, line, pin, generated)
            pins += words[1:]
            widths.append(len(words) - 1)
            continue
        continuing = False
        if header is None:
            if words[0] != ".subckt" or len(words) < 2:
                raise SpiceError(
                    f"{module}: line {number_} isn't the .subckt card that begins "
                    f"the text: {line!r}"
                )
            if not _CELL.fullmatch(words[1]):
                raise SpiceError(
                    f"{module}: line {number_} names a subcircuit outside the "
                    f"grammar: {words[1]}"
                )
            reserved = reserved_subcircuit(words[1])
            if reserved is not None:
                raise SpiceError(
                    f"{module}: line {number_} names the subcircuit {words[1]}, "
                    f"{reserved}"
                )
            for pin in words[2:]:
                _check_node(module, number_, line, pin, generated)
            header, pins, widths, continuing = words, words[2:], [len(words) - 2], True
            continue
        if words[0] == ".ends":
            if len(words) > 2 or words[1:] not in ([], [header[1]]):
                raise SpiceError(
                    f"{module}: line {number_} isn't the .ends of {header[1]}: {line!r}"
                )
            ends = words
            continue
        body.append(_element(module, number_, line, vocabulary, generated))
    if header is None or ends is None:
        raise SpiceError(
            f"{module}: the text holds no subcircuit from .subckt to .ends"
        )
    cards = [item for item in body if isinstance(item, Card)]
    if len(set(pins)) != len(pins):
        twice = sorted({pin for pin in pins if pins.count(pin) > 1})
        raise SpiceError(
            f"{module}: the subcircuit has the pin {', '.join(twice)} twice"
        )
    nodes = [*pins, *(n for c in cards for n in c.nodes)]
    _check_cases(module, "pins and nodes", nodes)
    _check_cases(module, "cards' names", [card.name for card in cards])
    instances = {card.name.lower(): card for card in cards if card.kind == "X"}
    for node in dict.fromkeys(nodes):
        instance = instances.get(node.split(".", 1)[0].lower())
        if instance is not None:
            raise SpiceError(
                f"{module}: the node {node} is named as a node inside {instance.name}, "
                f"line {instance.line}, which ngspice would join it to"
            )
    return Spice(
        tuple(head),
        header[1],
        tuple(pins),
        tuple(widths),
        tuple(body),
        tuple(ends),
        tuple(tail),
    )


def _check_cases(module: str, what: str, names: Sequence[str]) -> None:
    """That no two of `names` differ in case alone, and that no card's name
    is twice."""
    by_lower: dict[str, str] = {}
    for name in names:
        other = by_lower.setdefault(name.lower(), name)
        if other != name:
            raise SpiceError(
                f"{module}: {what} {other} and {name} differ in case alone, which "
                "ngspice doesn't tell apart"
            )
    if what == "cards' names" and len(set(names)) != len(names):
        twice = sorted({name for name in names if names.count(name) > 1})
        raise SpiceError(f"{module}: two cards are named {', '.join(twice)}")
